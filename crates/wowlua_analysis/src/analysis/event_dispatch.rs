//! Inferred `FrameEvent` dispatchers: detects `SetScript("OnEvent", function(self, event, ...) target[event](...) end)`
//! (and `HookScript`) in function bodies and at file level, carries the resulting
//! [`EventDispatch`] facts across files (including through lifted [`FunctionShape`]s),
//! and projects `FrameEvent` payloads onto untyped event-named methods defined on
//! dispatcher tables and `AceEvent` subclasses.

use crate::ast::*;
use crate::collections::{HashMap, HashSet};
use crate::syntax::{NodeOrToken, SyntaxKind, SyntaxNode};
use crate::types::*;
use super::Analysis;

/// A same-file `SetScript("OnEvent", ...)` / `HookScript("OnEvent", ...)` dispatch
/// site recorded during lowering for resolution once receiver types are known.
#[derive(Debug, Clone, Copy)]
pub(super) struct SameFileEventDispatch {
    pub target: ExprId,
    pub shape: EventDispatchShape,
}

/// The target of an `OnEvent` dispatch detected from syntax.
pub(super) enum OnEventTarget<'a> {
    /// Dispatches on the receiver of `:SetScript("OnEvent", ...)` itself
    /// (`self[event](self, ...)`).
    SetScriptReceiver,
    /// Dispatches on another expression inside the `OnEvent` handler
    /// (`parent[event](parent, ...)`, `handlers[event](...)`).
    Expr(SyntaxNode<'a>),
}

/// Result of inspecting a `SetScript("OnEvent", ...)` / `HookScript("OnEvent", ...)` call.
pub(super) struct OnEventDispatch<'a> {
    pub target: OnEventTarget<'a>,
    pub shape: EventDispatchShape,
}

/// Infer which parameters or return value of `func` become `FrameEvent` dispatchers
/// via a `SetScript("OnEvent", ...)` / `HookScript("OnEvent", ...)` call in its body.
/// Syntax-only so the workspace scan and lifted [`FunctionShape`]s carry it across files.
pub fn infer_event_dispatches(func: &FunctionDefinition<'_>, is_colon: bool) -> Vec<EventDispatch> {
    let Some(block) = func.block() else { return Vec::new() };
    let mut params = func.params().map(|p| p.parameters()).unwrap_or_default();
    if is_colon {
        params.insert(0, "self".to_string());
    }
    let returned_locals = collect_returned_locals(block);
    let block_node = block.syntax();
    let mut out = Vec::new();
    for call in direct_descendant_calls(block_node) {
        let Some(dispatch) = detect_on_event_dispatch(&call, Some(block_node)) else { continue };
        let target_node = match dispatch.target {
            OnEventTarget::SetScriptReceiver => {
                let Some(recv) = call.syntax().children().next() else { continue };
                recv
            }
            OnEventTarget::Expr(node) => node,
        };
        let Some(name) = bare_name_ref(target_node) else { continue };
        if params.iter().filter(|p| p.as_str() == name).count() == 1
            && let Some(idx) = params.iter().position(|p| p == name)
        {
            let entry = EventDispatch { target: EventDispatchTarget::Param(idx), shape: dispatch.shape };
            if !out.contains(&entry) {
                out.push(entry);
            }
        }
        if returned_locals.contains(name) {
            let entry = EventDispatch { target: EventDispatchTarget::Return, shape: dispatch.shape };
            if !out.contains(&entry) {
                out.push(entry);
            }
        }
    }
    out
}

/// Detect whether `call` is `recv:SetScript("OnEvent", handler)` (or `HookScript`)
/// whose handler dynamically dispatches `target[event](..., ...)`.
pub(super) fn detect_on_event_dispatch<'a>(
    call: &FunctionCall<'a>,
    enclosing_block: Option<SyntaxNode<'a>>,
) -> Option<OnEventDispatch<'a>> {
    if call.syntax().kind() != SyntaxKind::MethodCall {
        return None;
    }
    let method_name = method_call_name(call.syntax())?;
    if method_name != "SetScript" && method_name != "HookScript" {
        return None;
    }
    let args = call.arguments()?.expressions();
    let [event_arg, handler_arg, ..] = args.as_slice() else { return None };
    let Expression::Literal(lit) = event_arg else { return None };
    let raw = lit.get_string()?;
    let script_name = raw.trim_matches(|c| c == '"' || c == '\'');
    if script_name != "OnEvent" {
        return None;
    }
    let handler = match handler_arg {
        Expression::Function(fn_def) => *fn_def,
        Expression::Identifier(ident) => {
            let block = enclosing_block?;
            let name = bare_name_ref(ident.syntax())?;
            find_local_function_in_block(block, name, call.syntax().text_range().start())?
        }
        _ => return None,
    };
    analyze_on_event_handler(handler)
}

/// Analyze an `OnEvent` handler `function(frame, event, ...) ... end` for a
/// dynamic dispatch call `target[event](...)`.
fn analyze_on_event_handler<'a>(handler: FunctionDefinition<'a>) -> Option<OnEventDispatch<'a>> {
    let params_node = handler.params()?;
    params_node.vararg_token()?;
    let params = params_node.parameters();
    if params.len() < 2 {
        return None;
    }
    let frame_param = params[0].as_str();
    let event_param = params[1].as_str();
    if event_param == "_" {
        return None;
    }
    let block = handler.block()?;
    let block_node = block.syntax();

    // Collect `local h = target[event]` aliases in the handler body so
    // `local fn = self[event]; if fn then fn(self, ...) end` is recognized too.
    let mut local_handlers: HashMap<String, SyntaxNode<'a>> = HashMap::default();
    for node in direct_descendants(block_node) {
        if let Some(la) = LocalAssign::cast(node)
            && let (Some(names), Some(exprs)) = (la.name_list(), la.expression_list())
        {
            for (name, expr) in names.names().into_iter().zip(exprs.expressions()) {
                if let Some(base) = bracket_indexed_by_name(expr.syntax(), event_param) {
                    local_handlers.insert(name, base);
                }
            }
        }
    }

    for call in direct_descendant_calls(block_node) {
        if call.syntax().kind() != SyntaxKind::FunctionCall {
            continue;
        }
        let Some(callee) = call.syntax().children().next() else { continue };
        let dispatch_target = if let Some(base) = bracket_indexed_by_name(callee, event_param) {
            base
        } else if let Some(alias) = bare_name_ref(callee)
            && let Some(&base) = local_handlers.get(alias)
        {
            base
        } else {
            continue;
        };
        let Some(args) = call.arguments().map(|a| a.expressions()) else { continue };
        let Some((last, prefix)) = args.split_last() else { continue };
        if !matches!(last, Expression::VarArgs(_)) {
            continue;
        }
        let shape = match prefix {
            [] => EventDispatchShape { passes_self: false, passes_event: false },
            [a] if expr_is_name(a, event_param) => EventDispatchShape { passes_self: false, passes_event: true },
            [_] => EventDispatchShape { passes_self: true, passes_event: false },
            [_, b] if expr_is_name(b, event_param) => EventDispatchShape { passes_self: true, passes_event: true },
            _ => continue,
        };
        let target = if frame_param != "_" && bare_name_ref(dispatch_target) == Some(frame_param) {
            OnEventTarget::SetScriptReceiver
        } else {
            OnEventTarget::Expr(dispatch_target)
        };
        return Some(OnEventDispatch { target, shape });
    }
    None
}

/// If `node` is `base[name]` (`BracketAccess` whose key is a `NameRef` matching
/// `name`), returns `base`.
fn bracket_indexed_by_name<'a>(node: SyntaxNode<'a>, name: &str) -> Option<SyntaxNode<'a>> {
    if node.kind() != SyntaxKind::BracketAccess {
        return None;
    }
    let mut children = node.children();
    let base = children.next()?;
    let key = children.next()?;
    (bare_name_ref(key) == Some(name)).then_some(base)
}

fn bare_name_ref<'a>(node: SyntaxNode<'a>) -> Option<&'a str> {
    if node.kind() != SyntaxKind::NameRef {
        return None;
    }
    node.children_with_tokens().find_map(|c| match c {
        NodeOrToken::Token(t) if t.kind() == SyntaxKind::Name => Some(t.text()),
        _ => None,
    })
}

fn expr_is_name(expr: &Expression<'_>, name: &str) -> bool {
    matches!(expr, Expression::Identifier(ident) if bare_name_ref(ident.syntax()) == Some(name))
}

fn method_call_name<'a>(node: SyntaxNode<'a>) -> Option<&'a str> {
    let mut seen_colon = false;
    node.children_with_tokens().find_map(|c| match c {
        NodeOrToken::Token(t) if t.kind() == SyntaxKind::Colon => {
            seen_colon = true;
            None
        }
        NodeOrToken::Token(t) if seen_colon && t.kind() == SyntaxKind::Name => Some(t.text()),
        _ => None,
    })
}

/// Walk descendants of `root`, skipping inside nested `FunctionDefinition` bodies.
fn direct_descendants<'a>(root: SyntaxNode<'a>) -> Vec<SyntaxNode<'a>> {
    let mut out = Vec::new();
    let mut stack: Vec<SyntaxNode<'a>> = root.children().collect();
    stack.reverse();
    while let Some(node) = stack.pop() {
        if node.kind() == SyntaxKind::FunctionDefinition {
            continue;
        }
        out.push(node);
        let children: Vec<SyntaxNode<'a>> = node.children().collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

fn direct_descendant_calls<'a>(root: SyntaxNode<'a>) -> Vec<FunctionCall<'a>> {
    direct_descendants(root).into_iter().filter_map(FunctionCall::cast).collect()
}

/// Collect bare variable names returned as the first value of `return x` in `block`
/// (excluding nested functions).
fn collect_returned_locals<'a>(block: Block<'a>) -> HashSet<&'a str> {
    let mut out = HashSet::default();
    for node in direct_descendants(block.syntax()) {
        if let Some(ret) = Return::cast(node)
            && let Some(exprs) = ret.expression_list().map(|e| e.expressions())
            && let Some(Expression::Identifier(ident)) = exprs.first()
            && let Some(name) = bare_name_ref(ident.syntax())
        {
            out.insert(name);
        }
    }
    out
}

/// Find a preceding `local function <name>(...)` or `local <name> = function(...)`
/// directly in `block` before `before_offset`.
fn find_local_function_in_block<'a>(
    block: SyntaxNode<'a>,
    name: &str,
    before_offset: crate::syntax::TextSize,
) -> Option<FunctionDefinition<'a>> {
    let mut found = None;
    for child in block.children() {
        if child.text_range().start() >= before_offset {
            break;
        }
        if let Some(func) = FunctionDefinition::cast(child)
            && func.is_local()
            && func.name().as_deref() == Some(name)
        {
            found = Some(func);
        } else if let Some(la) = LocalAssign::cast(child)
            && let (Some(names), Some(exprs)) = (la.name_list(), la.expression_list())
        {
            for (n, expr) in names.names().into_iter().zip(exprs.expressions()) {
                if n == name
                    && let Expression::Function(fn_def) = expr
                {
                    found = Some(fn_def);
                }
            }
        }
    }
    found
}

const ACE_EVENT_SHAPE: EventDispatchShape = EventDispatchShape { passes_self: true, passes_event: true };

impl Analysis<'_> {
    /// Extract `event_dispatches` from the callee of `call_expr` (`Function`,
    /// `FunctionShape`, or callable table) and apply them to its argument / return
    /// tables.
    pub(super) fn apply_call_event_dispatches(
        &mut self,
        call_expr: ExprId,
        func_expr_id: ExprId,
        args: &[ExprId],
        is_method_call: bool,
        ret_ty: Option<&ValueType>,
    ) {
        let Some(func_type) = self.resolve_expr(func_expr_id).map(ValueType::into_strip_opaque) else { return };
        let (dispatches, self_offset) = match func_type {
            ValueType::Function(Some(idx)) => {
                let idx = self.ir.own_definition(idx).unwrap_or(idx);
                let dispatches = self.func(idx).event_dispatches.clone();
                (dispatches, usize::from(is_method_call))
            }
            ValueType::FunctionSig(shape) => {
                (shape.event_dispatches.clone(), usize::from(is_method_call))
            }
            ValueType::TableShape(ts) => match &ts.call {
                Some(call) => (call.event_dispatches.clone(), 0),
                None => return,
            },
            ValueType::Table(Some(table_idx)) => match self.table(table_idx).call_func {
                Some(idx) => {
                    let idx = self.ir.own_definition(idx).unwrap_or(idx);
                    let is_meta = self.table(table_idx).call_func_is_metamethod;
                    (self.func(idx).event_dispatches.clone(), usize::from(is_meta))
                }
                None => return,
            },
            _ => return,
        };
        if dispatches.is_empty() {
            return;
        }
        for EventDispatch { target, shape } in dispatches {
            match target {
                EventDispatchTarget::Param(param_idx) => {
                    let arg_expr = if param_idx == 0 && is_method_call {
                        match self.expr(func_expr_id) {
                            Expr::FieldAccess { table, .. } => Some(*table),
                            _ => None,
                        }
                    } else if param_idx >= self_offset {
                        args.get(param_idx - self_offset).copied()
                    } else {
                        None
                    };
                    if let Some(arg_expr) = arg_expr
                        && let Some(ty) = self.resolve_expr(arg_expr)
                    {
                        self.record_event_dispatcher_type(&ty, shape);
                    }
                }
                EventDispatchTarget::Return => {
                    if let Some(&obj_table) = self.ir.call_objects.get(&call_expr) {
                        self.record_event_dispatcher_table(obj_table, shape);
                    }
                    if let Some(ty) = ret_ty {
                        self.record_event_dispatcher_type(ty, shape);
                    }
                }
            }
        }
    }

    /// Record every non-stub table in `ty` as a `FrameEvent` dispatcher with `shape`.
    /// Built-in stub class tables (such as `Frame`) are skipped so registering `OnEvent`
    /// on one frame never turns unrelated frames into dispatchers.
    pub(super) fn record_event_dispatcher_type(&mut self, ty: &ValueType, shape: EventDispatchShape) {
        match ty.strip_opaque() {
            ValueType::Table(Some(table_idx)) => self.record_event_dispatcher_table(*table_idx, shape),
            ValueType::Union(members) | ValueType::Intersection(members) => {
                for m in members {
                    self.record_event_dispatcher_type(m, shape);
                }
            }
            _ => {}
        }
    }

    fn record_event_dispatcher_table(&mut self, table_idx: TableIndex, shape: EventDispatchShape) {
        let is_stub_class = table_idx.is_external()
            && self.table(table_idx).class_name.as_deref()
                .is_some_and(|n| self.ir.ext.stub_class_names.contains(n));
        if is_stub_class {
            return;
        }
        self.insert_dispatcher_entry(table_idx, shape);
        // Mirror onto the class table for workspace `@class`es (never built-in stub classes)
        // so both local overlays and the external class index match.
        if let Some(class_name) = self.table(table_idx).class_name.clone()
            && !self.ir.ext.stub_class_names.contains(&class_name)
        {
            if let Some(&local_cls) = self.ir.classes.get(&class_name) {
                self.insert_dispatcher_entry(local_cls, shape);
            }
            if let Some(&ext_cls) = self.ir.ext.classes.get(&class_name) {
                self.insert_dispatcher_entry(ext_cls, shape);
            }
        }
    }

    fn insert_dispatcher_entry(&mut self, table_idx: TableIndex, shape: EventDispatchShape) {
        match self.event_dispatcher_tables.entry(table_idx) {
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(Some(shape));
            }
            std::collections::hash_map::Entry::Occupied(mut e) => {
                if *e.get() != Some(shape) {
                    e.insert(None);
                }
            }
        }
    }

    /// Look up the `FrameEvent` dispatch shape for `table_idx`, walking its class
    /// mirror and parent classes (including `AceEvent` subclasses).
    fn lookup_event_dispatcher(&self, table_idx: TableIndex) -> Option<EventDispatchShape> {
        if let Some(&entry) = self.event_dispatcher_tables.get(&table_idx) {
            return entry;
        }
        let table = self.table(table_idx);
        if let Some(class_name) = table.class_name.as_deref() {
            if class_name == "AceEvent" {
                return Some(ACE_EVENT_SHAPE);
            }
            if !self.ir.ext.stub_class_names.contains(class_name) {
                if let Some(&local_cls) = self.ir.classes.get(class_name)
                    && let Some(&entry) = self.event_dispatcher_tables.get(&local_cls)
                {
                    return entry;
                }
                if let Some(&ext_cls) = self.ir.ext.classes.get(class_name)
                    && let Some(&entry) = self.event_dispatcher_tables.get(&ext_cls)
                {
                    return entry;
                }
            }
        }
        for &parent in &table.parent_classes {
            if parent == table_idx { continue; }
            if let Some(&entry) = self.event_dispatcher_tables.get(&parent) {
                return entry;
            }
            if self.table(parent).class_name.as_deref() == Some("AceEvent") {
                return Some(ACE_EVENT_SHAPE);
            }
        }
        None
    }

    fn lookup_event_dispatcher_in_type(&self, ty: &ValueType) -> Option<EventDispatchShape> {
        match ty.strip_opaque() {
            ValueType::Table(Some(table_idx)) => self.lookup_event_dispatcher(*table_idx),
            ValueType::Intersection(members) => members.iter().find_map(|m| self.lookup_event_dispatcher_in_type(m)),
            _ => None,
        }
    }

    /// Resolve same-file `SetScript("OnEvent", ...)` dispatchers and project
    /// `FrameEvent` payloads onto untyped event-named methods on dispatcher tables
    /// and `AceEvent` subclasses. Returns `true` if any parameter was newly typed.
    pub(super) fn type_event_dispatcher_methods(&mut self) -> bool {
        // Resolve targets of same-file SetScript("OnEvent", ...) calls.
        let same_file = self.same_file_event_dispatchers.clone();
        for site in same_file {
            if let Some(ty) = self.resolve_expr(site.target) {
                self.record_event_dispatcher_type(&ty, site.shape);
            }
        }

        if self.ir.ext.event_types.get("FrameEvent").is_none_or(HashMap::is_empty) {
            return false;
        }

        // Collect candidate `(shape, event_name, func_idx)` methods written onto tables.
        let mut candidates: Vec<(EventDispatchShape, String, FunctionIndex)> = Vec::new();
        let mut seen: HashSet<FunctionIndex> = HashSet::default();

        // 1. Direct table field writes (`function obj:PLAYER_ENTERING_WORLD(...)` and
        //    `obj.PLAYER_ENTERING_WORLD = function(...) end`).
        for fa in &self.ir.field_assignments {
            if fa.actual_expr.is_external() { continue; }
            let Expr::FunctionDef(func_idx) = *self.ir.expr(self.ir.ungrouped(fa.actual_expr)) else { continue };
            if func_idx.is_external() || seen.contains(&func_idx) { continue; }
            if !self.ir.ext.event_types.get("FrameEvent").is_some_and(|events| events.contains_key(&fa.field_name)) {
                continue;
            }
            if let Some(shape) = self.lookup_event_dispatcher(fa.table_idx) {
                seen.insert(func_idx);
                candidates.push((shape, fa.field_name.clone(), func_idx));
            }
        }

        // 2. Function writes whose receiver table only resolved during the fixpoint.
        let writes: Vec<(ExprId, String, FunctionIndex)> = self.function_writes.iter()
            .filter_map(|w| {
                let field = w.field.as_ref()?;
                if w.value.is_external() { return None; }
                let Expr::FunctionDef(func_idx) = *self.ir.expr(self.ir.ungrouped(w.value)) else { return None };
                if func_idx.is_external() || seen.contains(&func_idx) { return None; }
                if !self.ir.ext.event_types.get("FrameEvent").is_some_and(|events| events.contains_key(field)) {
                    return None;
                }
                Some((w.table, field.clone(), func_idx))
            })
            .collect();
        for (table_expr, field, func_idx) in writes {
            if seen.contains(&func_idx) { continue; }
            let Some(ty) = self.resolve_expr(table_expr) else { continue };
            if let Some(shape) = self.lookup_event_dispatcher_in_type(&ty) {
                seen.insert(func_idx);
                candidates.push((shape, field, func_idx));
            }
        }

        let mut progress = false;
        for (shape, event_name, func_idx) in candidates {
            progress |= self.project_event_dispatcher_method(func_idx, &event_name, shape);
        }
        progress
    }

    fn project_event_dispatcher_method(
        &mut self,
        func_idx: FunctionIndex,
        event_name: &str,
        shape: EventDispatchShape,
    ) -> bool {
        let Some(payload_params) = self.ir.ext.event_types.get("FrameEvent")
            .and_then(|events| events.get(event_name))
            .map(|payload| payload.params.clone())
        else { return false };

        let mut payload_types = self.resolve_event_payload_types("FrameEvent", event_name, &payload_params);
        let implicit_self = self.ir.param_decl_version(self.ir.func(func_idx), 0)
            .is_some_and(|ver| ver.type_source.is_some());
        if implicit_self && !shape.passes_self {
            return false;
        }
        let self_off = usize::from(shape.passes_self);
        let payload_start = self_off + usize::from(shape.passes_event);
        let arg_count = self.ir.func(func_idx).args.len();
        let mut progress = false;

        if shape.passes_event && self_off < arg_count && self.param_undeclared(func_idx, self_off) {
            self.ir.set_param_decl_type(func_idx, self_off, ValueType::String(None));
            self.event_handler_typed_params.entry(func_idx).or_default().insert(self_off);
            progress = true;
        }

        for (j, vt) in payload_types.iter().enumerate() {
            let pos = payload_start + j;
            if pos >= arg_count { break; }
            if self.param_undeclared(func_idx, pos) {
                self.ir.set_param_decl_type(func_idx, pos, vt.clone());
                self.event_handler_typed_params.entry(func_idx).or_default().insert(pos);
                progress = true;
            }
        }

        let func = self.ir.func(func_idx);
        let scope = func.scope;
        let is_vararg = func.is_vararg;
        if is_vararg && !self.event_vararg_types.contains_key(&scope) {
            let named = arg_count.saturating_sub(payload_start).min(payload_types.len());
            payload_types.drain(..named);
            if !payload_types.is_empty() {
                self.event_vararg_types.insert(scope, payload_types);
                progress = true;
            }
        }
        progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn infer(src: &str, is_colon: bool) -> Vec<EventDispatch> {
        let tree = crate::syntax::parser::parse(src);
        let root = SyntaxNode::new_root(&tree);
        let func = root.descendants().find_map(FunctionDefinition::cast).expect("function");
        infer_event_dispatches(&func, is_colon)
    }

    #[test]
    fn infers_param_and_return_dispatchers() {
        let init = "\
function addon:Initialize(parent, name)
    parent.frame = CreateFrame('Frame')
    parent.frame:SetScript('OnEvent', function(self, event, ...)
        if parent[event] and type(parent[event]) == 'function' then
            parent[event](parent, ...)
        end
    end)
end";
        assert_eq!(infer(init, true), vec![EventDispatch {
            target: EventDispatchTarget::Param(1),
            shape: EventDispatchShape { passes_self: true, passes_event: false },
        }]);

        let new_mod = "\
function addon:NewModule(name)
    local module = { frame = CreateFrame('Frame') }
    module.frame:SetScript('OnEvent', function(self, event, ...)
        if module[event] then
            module[event](self, ...)
        end
    end)
    return module
end";
        assert_eq!(infer(new_mod, true), vec![EventDispatch {
            target: EventDispatchTarget::Return,
            shape: EventDispatchShape { passes_self: true, passes_event: false },
        }]);

        let with_event = "\
function InitWithEvent(obj)
    obj:SetScript('OnEvent', function(self, event, ...)
        local fn = self[event]
        if fn then fn(self, event, ...) end
    end)
end";
        assert_eq!(infer(with_event, false), vec![EventDispatch {
            target: EventDispatchTarget::Param(0),
            shape: EventDispatchShape { passes_self: true, passes_event: true },
        }]);

        let no_self = "\
function InitHandlers(frame, handlers)
    frame:SetScript('OnEvent', function(_, event, ...)
        if handlers[event] then handlers[event](...) end
    end)
end";
        assert_eq!(infer(no_self, false), vec![EventDispatch {
            target: EventDispatchTarget::Param(1),
            shape: EventDispatchShape { passes_self: false, passes_event: false },
        }]);
    }
}
