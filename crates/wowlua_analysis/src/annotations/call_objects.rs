//! The object a call creating a class returns (`LibStub:NewLibrary("Lib-1.0", 1)`,
//! `NewAddon("Addon")`), and where its file keeps it. The class has what the scans see
//! written on the object, so they have to follow it by the names that hold it:
//!
//! - a local the call initializes, or that is given it once after its declaration
//!   ([`forward_call_locals`]), is the class to the global scan
//!   (`ExternalGlobal::through_local`);
//! - a global or a field ([`Kept::Slot`]) is the build's to follow, which sees every
//!   file's writes of it ([`settle_call_slots`]);
//! - the addon's namespace, handed to the call to become the object
//!   ([`CallObject::is_namespace`]), is the class as one a `---@class` declares.
//!
//! What the file hands the object to may define members no scan sees
//! ([`objects_given_members`]). A class whose object isn't followed all the way is
//! `open_mixin`: `undefined-field` can't say what it lacks.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use crate::ast::{Assign, AstNode, Expression, FunctionCall, Identifier, LocalAssign, Operator, Statement};
use crate::collections::{HashMap, HashSet};
use crate::syntax::stack::ensure_sufficient_stack;
use crate::syntax::{SyntaxKind, SyntaxNode};
use super::annotation_scanning::{ExternalGlobal, ExternalGlobalKind, FieldValueKind};
use super::scan_globals::{local_bindings, name_bindings};
use super::{AnnotationType, ClassDecl};

/// The object of a call creating a class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallObject {
    pub kept: Kept,
    /// It is the addon's namespace, handed to the call (`NewAddon(ns, "Addon")`): the
    /// class has what the addon's files define on the namespace
    /// ([`namespace_objects`]).
    pub is_namespace: bool,
    /// A `---@class` declares the class too, which has what its declarations say
    /// wherever the object is ([`settle_call_objects`]).
    pub annotated: bool,
}

/// How far the scans follow a [`CallObject`], the least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kept {
    /// Its file keeps it in a local that is the class to the global scan, or files get
    /// it by the class's name alone (`NewAddon("Addon")`, then `GetAddon("Addon")`).
    Followed,
    /// Its file assigns it to a global or a field (`ns.lib = LibStub:NewLibrary("X",
    /// 1)`): what is written on it there is the class's where [`settle_call_slots`]
    /// follows it.
    Slot,
    /// The scans lose it.
    Lost,
}

/// A local the file declares without a value and gives one by a call, once, at file
/// level (`local lib`, then `lib = LibStub:NewLibrary("Name", 1)`).
pub(super) struct ForwardCallLocal<'a> {
    pub declaration: LocalAssign<'a>,
    pub assign: Assign<'a>,
    pub call: FunctionCall<'a>,
}

impl ForwardCallLocal<'_> {
    /// The class a `---@class` on its declaration or on the assignment makes it.
    pub fn declared_class(&self) -> Option<String> {
        [self.declaration.syntax(), self.assign.syntax()].into_iter()
            .find_map(|node| super::extract_annotations(node).class.or_else(|| super::extract_inline_class(node)))
    }
}

/// The file's [`ForwardCallLocal`]s by name: declared once in the whole file, and given
/// nothing else but no value or an empty table, where the call can't be made (`if
/// LibStub then lib = LibStub:NewLibrary("Name", 1) else lib = {} end`). The call may
/// fill further targets (`lib, oldMinor = …`).
pub(super) fn forward_call_locals<'a>(stmts: &[Statement<'a>], root: &SyntaxNode<'a>) -> HashMap<String, ForwardCallLocal<'a>> {
    let mut declared: HashMap<String, LocalAssign<'a>> = HashMap::default();
    let mut found: HashMap<String, ForwardCallLocal<'a>> = HashMap::default();
    // The assignments giving a name no object, by where they start.
    let mut placeholders: HashSet<u32> = HashSet::default();
    for stmt in stmts {
        match stmt {
            Statement::LocalAssign(declaration) => {
                let names = declaration.name_list().map(|list| list.names()).unwrap_or_default();
                let values = declaration.expression_list().map(|list| list.expressions()).unwrap_or_default();
                let empty = match (names.as_slice(), values.as_slice()) {
                    (_, []) => true,
                    ([name], [value]) => holds_no_object(value, name),
                    _ => false,
                };
                if empty {
                    for name in names {
                        declared.entry(name).or_insert(*declaration);
                    }
                }
            }
            Statement::Assign(assign) => {
                let targets = assign.variable_list().map(|list| list.identifiers()).unwrap_or_default();
                let values = assign.expression_list().map(|list| list.expressions()).unwrap_or_default();
                let (Some(name), [value]) = (targets.first().and_then(bare_name), values.as_slice()) else { continue };
                let Some(declaration) = declared.get(&name) else { continue };
                if targets.len() == 1 && holds_no_object(value, &name) {
                    placeholders.insert(assign.syntax().text_range().start().into());
                } else if let Expression::FunctionCall(call) = value
                    && in_scope(declaration.syntax(), assign.syntax())
                {
                    found.entry(name).or_insert(ForwardCallLocal { declaration: *declaration, assign: *assign, call: *call });
                }
            }
            _ => {}
        }
    }
    if found.is_empty() {
        return found;
    }
    let bindings = name_bindings(root);
    found.retain(|name, local| {
        let call_at = u32::from(local.assign.syntax().text_range().start());
        bindings.get(name).is_some_and(|b| b.declarations == 1 && b.assignments.iter().all(|at| *at == call_at || placeholders.contains(at)))
    });
    found
}

/// Whether a local declared by the statement `declaration` is in scope at `at`, further
/// down the file: the block declaring it is one around `at`.
fn in_scope(declaration: SyntaxNode<'_>, at: SyntaxNode<'_>) -> bool {
    declaration.parent().is_none_or(|block| at.ancestors().any(|around| around.id == block.id))
}

/// Whether assigning `value` to `name` gives it no object: `nil`, an empty table, or
/// itself where it has one (`lib = lib or {}`).
fn holds_no_object(value: &Expression<'_>, name: &str) -> bool {
    match value {
        Expression::Literal(lit) => lit.is_nil(),
        Expression::TableConstructor(table) => table.fields().is_empty(),
        Expression::Identifier(ident) => bare_name(ident).as_deref() == Some(name),
        Expression::BinaryExpression(bin) => bin.kind() == Operator::Or
            && bin.get_terms().iter().all(|term| ensure_sufficient_stack(|| holds_no_object(term, name))),
        _ => false,
    }
}

/// The variable `ident` is, when it is one by itself (`lib`, not `lib.x` or `lib[k]`).
fn bare_name(ident: &Identifier<'_>) -> Option<String> {
    match name_path(ident)?.as_slice() {
        [name] => Some(name.clone()),
        _ => None,
    }
}

/// The names of the chain `ident` is (`ns.lib`), when nothing else is in it: no key only
/// run time knows, no call.
pub(super) fn name_path(ident: &Identifier<'_>) -> Option<Vec<String>> {
    (ident.is_name_chain() && !ident.has_non_string_bracket_in_chain()).then(|| ident.names())
}

/// The objects a file's `@defclass` calls create, as indices into the scan's results, by
/// what holds each: a local or global (`lib`), or a path of fields (`ns.lib`).
#[derive(Default)]
pub(super) struct ObjectNames {
    by_path: HashMap<String, usize>,
}

impl ObjectNames {
    /// Record that `path` holds `object`: the one it held before, if any.
    pub fn hold(&mut self, path: String, object: usize) -> Option<usize> {
        self.by_path.insert(path, object)
    }

    pub fn get(&self, path: &str) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// The object the value `expr` is, by the name or path it reads.
    pub fn of_value(&self, expr: &Expression<'_>) -> Option<usize> {
        let Expression::Identifier(ident) = expr else { return None };
        self.get(&name_path(ident)?.join("."))
    }

    /// The object a chain of names goes through (`lib.sub.field`, `ns.lib.field`), and
    /// how many of `names` name it.
    pub fn along(&self, names: &[String]) -> Option<(usize, usize)> {
        if self.by_path.is_empty() {
            return None;
        }
        (1..names.len()).find_map(|end| Some((self.get(&names[..end].join("."))?, end)))
    }
}

/// The objects the file, at file level, has members defined on that no scan sees: hands
/// to code that may define them ([`may_define_members`]), or writes by a key only run
/// time knows (`for k, v in pairs(mixin) do lib[k] = v end`). `narrows_args` holds the
/// argument each `@narrows-arg` function mixes its others into (`Mixin(lib, M)`).
pub(super) fn objects_given_members(stmts: &[Statement<'_>], objects: &ObjectNames, narrows_args: &HashMap<String, usize>) -> Vec<usize> {
    if objects.by_path.is_empty() {
        return Vec::new();
    }
    let locals = local_values(stmts);
    let mut given = Vec::new();
    for stmt in stmts {
        if let Statement::Assign(assign) = stmt {
            for target in assign.variable_list().map(|list| list.identifiers()).unwrap_or_default() {
                if has_run_time_key(&target) && let Some(object) = objects.get(&target.names().join(".")) {
                    given.push(object);
                }
            }
        }
        // The statements of a nested block are among `stmts` themselves, and a
        // function's body runs when it is called.
        let mut pending = vec![stmt.syntax()];
        while let Some(node) = pending.pop() {
            pending.extend(node.children().filter(|child| child.kind() != SyntaxKind::Block));
            let Some(call) = FunctionCall::cast(node) else { continue };
            for (position, arg) in call.arguments().map(|args| args.expressions()).unwrap_or_default().iter().enumerate() {
                if let Some(object) = objects.of_value(arg)
                    && may_define_members(&call, position, objects, object, &locals, narrows_args)
                {
                    given.push(object);
                }
            }
        }
    }
    given
}

/// What the file's locals hold at file level: the global one is another name for
/// (`local Mixin = Mixin`), `None` for any other value.
fn local_values(stmts: &[Statement<'_>]) -> HashMap<String, Option<Vec<String>>> {
    let mut locals: HashMap<String, Option<Vec<String>>> = HashMap::default();
    for stmt in stmts {
        match stmt {
            Statement::LocalAssign(assign) => {
                let names = assign.name_list().map(|list| list.names()).unwrap_or_default();
                let values = assign.expression_list().map(|list| list.expressions()).unwrap_or_default();
                let globals: Vec<Option<Vec<String>>> = (0..names.len()).map(|i| {
                    let Some(Expression::Identifier(ident)) = values.get(i) else { return None };
                    name_path(ident).filter(|path| path.first().is_some_and(|root| !locals.contains_key(root)))
                }).collect();
                locals.extend(names.into_iter().zip(globals));
            }
            Statement::FunctionDefinition(func) if func.is_local() => {
                locals.extend(func.name().map(|name| (name, None)));
            }
            _ => {}
        }
    }
    locals
}

/// Whether `target` writes an element by a key only run time knows (`lib[k]`), which may
/// name any member. A number names none.
fn has_run_time_key(target: &Identifier<'_>) -> bool {
    target.has_non_string_bracket_tail()
        && !target.syntax().children().filter_map(Expression::cast).last()
            .is_some_and(|key| matches!(key, Expression::Literal(lit) if lit.get_number().is_some()))
}

/// Whether the function `call` hands `object`, its argument at `position`, may define
/// members on it: the workspace's own code (a function of the file or its addon, another
/// library's method: `LibStub("CallbackHandler-1.0"):New(lib)`), one only run time knows
/// (`for _, init in ipairs(inits) do init(lib) end`), or one of the game's that does
/// (`Mixin(lib, M)`, `setmetatable(lib, …)`).
fn may_define_members(
    call: &FunctionCall<'_>,
    position: usize,
    objects: &ObjectNames,
    object: usize,
    locals: &HashMap<String, Option<Vec<String>>>,
    narrows_args: &HashMap<String, usize>,
) -> bool {
    let Some(callee) = call.identifier() else { return true };
    if callee.is_call_to_self() {
        // Not the object's own method, which the file defines on it.
        let mut receiver = callee.names();
        receiver.pop();
        return objects.get(&receiver.join(".")) != Some(object);
    }
    let Some(mut path) = name_path(&callee) else { return true };
    let Some(root) = path.first() else { return true };
    let is_loop_variable = call.syntax().ancestors()
        .any(|node| matches!(node.kind(), SyntaxKind::ForInLoop | SyntaxKind::ForCountLoop) && local_bindings(node).contains(root));
    match locals.get(root) {
        _ if is_loop_variable => return true,
        Some(None) => return true,
        Some(Some(global)) => {
            path.splice(0..1, global.iter().cloned());
        }
        None => {}
    }
    let function = path.join(".");
    (position == 0 && function == "setmetatable") || narrows_args.get(&function) == Some(&(position + 1))
}

/// Settle the call objects of a workspace's classes once all are assembled, of which a
/// `---@class` declares the `annotated` ones. The object of a class only a call names
/// (`NewAddon("Addon")`) is lost where a global of that name holds the addon's
/// namespace (`Addon = ns`): the two are different objects, but the global's name reads
/// as the class, which doesn't have what the addon's files define on the namespace.
pub fn settle_call_objects(classes: &mut [ClassDecl], annotated: &HashSet<String>, globals: &[ExternalGlobal]) {
    let namespaces: HashSet<&str> = globals.iter()
        .filter(|g| g.holds_addon_namespace())
        .map(|g| g.name.as_str())
        .collect();
    for class in classes.iter_mut() {
        let Some(object) = &mut class.call_object else { continue };
        object.annotated = annotated.contains(&class.name);
        if namespaces.contains(class.name.as_str()) && !object.is_namespace {
            object.kept = Kept::Lost;
        }
    }
}

/// The files whose addon namespace a call makes a class's object (`NewAddon(ns,
/// "Addon")`), with that class: the namespace is it there, as where a `---@class`
/// declares one.
pub fn namespace_objects<'a>(classes: impl IntoIterator<Item = &'a ClassDecl>) -> impl Iterator<Item = (PathBuf, String)> {
    classes.into_iter()
        .filter(|class| class.call_object.is_some_and(|object| object.is_namespace))
        .filter_map(|class| Some((class.def_path.clone()?, class.name.clone())))
}

/// A place other files reach by name: a global, or a field under one, the addon's
/// namespace or a class, as its root and the path from there.
type Slot<'g> = (&'g str, Vec<&'g str>);

/// The slot `g` writes.
fn slot(g: &ExternalGlobal) -> Slot<'_> {
    let path = match &g.kind {
        ExternalGlobalKind::Method(path, field, _) | ExternalGlobalKind::TableField(path, field, _) | ExternalGlobalKind::ForeignField(path, field) => {
            path.iter().chain(std::iter::once(field)).map(String::as_str).collect()
        }
        ExternalGlobalKind::Function | ExternalGlobalKind::Variable(_) | ExternalGlobalKind::Table | ExternalGlobalKind::FieldRef(..)
        | ExternalGlobalKind::ElementStore { .. } => Vec::new(),
    };
    (g.name.as_str(), path)
}

/// Whether the write `g` gives its slot nothing (`nil`).
fn writes_nil(g: &ExternalGlobal) -> bool {
    g.returns.is_empty()
        && matches!(&g.kind, ExternalGlobalKind::Variable(FieldValueKind::Nil) | ExternalGlobalKind::TableField(_, _, FieldValueKind::Nil))
}

/// Whether the write `g` gives its slot an empty table (`X = {}`).
fn writes_empty_table(g: &ExternalGlobal) -> bool {
    g.returns.is_empty() && match &g.kind {
        ExternalGlobalKind::Table => g.ctor_fields.is_empty(),
        ExternalGlobalKind::TableField(_, _, FieldValueKind::Table(entries)) => entries.is_empty(),
        _ => false,
    }
}

/// What the writes of a slot say it holds.
struct SlotObject<'g> {
    /// The class of the object every one assigns, `None` where another assigns
    /// something else.
    class: Option<&'g str>,
    /// The files assigning the object.
    files: Vec<Option<&'g Path>>,
}

/// Follow the objects of calls naming a class into the globals and fields the files keep
/// them in (`ExternalGlobal::call_class`, where `names_class(class, callee)` says the
/// call names it): `X = LibStub:NewLibrary("Name", 1)` makes the global that class, and
/// what the files define and write on it by its name is the class's, as if written
/// through a local the call initializes, so the object has it however a file gets at it
/// (`LibStub("Name"):Open()`). A field written one (`ns.lib = …`) is declared that class,
/// which has what is defined through the field.
///
/// Not a slot some file assigns something else, but for no value, or an empty table where
/// the call can't be made; nor a global that is a type of its own (`is_own_type(name)`:
/// a class's name, one of the game's). Returns the classes whose every such object is
/// followed.
pub fn settle_call_slots<'g>(
    globals: Cow<'g, [ExternalGlobal]>,
    names_class: impl Fn(&str, Option<&str>) -> bool,
    is_own_type: impl Fn(&str) -> bool,
) -> (Cow<'g, [ExternalGlobal]>, HashSet<String>) {
    fn object<'a>(g: &'a ExternalGlobal, names_class: &impl Fn(&str, Option<&str>) -> bool) -> Option<&'a str> {
        g.call_class.as_deref().filter(|class| names_class(class, g.through_callee.as_deref()))
    }
    let mut slots: HashMap<Slot<'_>, SlotObject<'_>> = HashMap::default();
    for g in globals.iter() {
        let Some(class) = object(g, &names_class) else { continue };
        let slot = slot(g);
        let own = slot.1.is_empty() && slot.0 != class && is_own_type(slot.0);
        let held = slots.entry(slot).or_insert_with(|| SlotObject { class: Some(class), files: Vec::new() });
        if own || held.class != Some(class) {
            held.class = None;
        }
        held.files.push(g.source_path.as_deref());
    }
    if slots.is_empty() {
        return (globals, HashSet::default());
    }
    let roots: HashSet<&str> = slots.keys().map(|(root, _)| *root).collect();
    let is_fallback = |g: &ExternalGlobal, files: &[Option<&Path>]| writes_empty_table(g) && files.contains(&g.source_path.as_deref());
    for g in globals.iter() {
        if !roots.contains(g.name.as_str()) || object(g, &names_class).is_some() || writes_nil(g) {
            continue;
        }
        if let Some(held) = slots.get_mut(&slot(g)) && !is_fallback(g, &held.files) {
            held.class = None;
        }
    }

    let mut followed: HashSet<String> = slots.values().filter_map(|held| held.class).map(str::to_string).collect();
    let mut declared_fields: Vec<(usize, String)> = Vec::new();
    for (i, g) in globals.iter().enumerate() {
        if !roots.contains(g.name.as_str()) { continue; }
        let Some(held) = slots.get(&slot(g)) else { continue };
        let own_class = object(g, &names_class);
        match held.class {
            Some(class) if matches!(g.kind, ExternalGlobalKind::TableField(..)) && !writes_nil(g) => {
                declared_fields.push((i, class.to_string()));
            }
            Some(_) => {}
            None => {
                followed.retain(|class| own_class != Some(class.as_str()));
            }
        }
    }
    let global_classes: HashMap<String, String> = slots.iter()
        .filter(|((root, path), held)| path.is_empty() && held.class.is_some_and(|class| class != *root))
        .filter_map(|((root, _), held)| Some((root.to_string(), held.class?.to_string())))
        .collect();
    if declared_fields.is_empty() && global_classes.is_empty() {
        return (globals, followed);
    }

    let mut out = globals.into_owned();
    for (i, class) in declared_fields {
        out[i].returns = vec![AnnotationType::Simple(class)];
        out[i].assigned_call_offset = None;
        out[i].assigned_call_local = None;
    }
    for g in &mut out {
        let Some(class) = global_classes.get(&g.name).cloned() else { continue };
        match &g.kind {
            ExternalGlobalKind::Method(..) | ExternalGlobalKind::TableField(..) => g.name = class,
            // A field of the global itself exists on the class; a deeper one says
            // nothing of a class's, as for any global that is one.
            ExternalGlobalKind::ForeignField(path, field) => {
                if path.is_empty() {
                    g.kind = ExternalGlobalKind::TableField(Vec::new(), field.clone(), FieldValueKind::Unknown);
                }
                g.name = class;
            }
            // Has no name.
            ExternalGlobalKind::ElementStore { .. } => {}
            ExternalGlobalKind::Table | ExternalGlobalKind::Function | ExternalGlobalKind::Variable(_) | ExternalGlobalKind::FieldRef(..) => {
                g.returns = vec![AnnotationType::Simple(class)];
                g.declares_class = true;
                g.assigned_call_offset = None;
                g.assigned_call_local = None;
            }
        }
    }
    (Cow::Owned(out), followed)
}
