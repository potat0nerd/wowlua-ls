//! `secret-*` diagnostics: operations that error when tainted (addon) code
//! applies them to a WoW secret value (retail 12.x). Which operations error is
//! decided by `crate::secrets`; narrowing by `issecretvalue`/`canaccessvalue`
//! guards is already reflected in the resolved operand types.
//!
//! `secret-any` (opt-in) runs the same checks over values typed `any` and
//! parameters without a declared type, which can hold a secret no type mentions
//! ([`holds_unproven`]).

use std::cell::RefCell;

use crate::analysis::{AccessKind, AnalysisResult};
use crate::analysis::secret_context::SecretArgKey;
use crate::ast::Operator;
use crate::secrets::{SecretArgsPolicy, SecretRule};
use crate::collections::{HashMap, HashSet};
use crate::syntax::stack::ensure_sufficient_stack;
use crate::syntax::tree::SyntaxTree;
use crate::syntax::{SyntaxKind, SyntaxNode, TextSize};
use crate::types::{Expr, ExprId, ScopeIndex, SymbolIdentifier, SymbolIndex, ValueType};
use super::{unwrap_to_inner_expr, DiagnosticDef, DiagnosticPass, WowDiagnostic};

pub struct SecretValues;

impl DiagnosticPass for SecretValues {
    fn run(&self, analysis: &AnalysisResult, tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        for report in secret_reports(analysis, tree) {
            report.def.emit(diags, report.message, report.range.0 as usize, report.range.1 as usize);
        }
    }
}

/// One `secret-*` report: what to emit, and the operand it blames — which a
/// quick fix needs in order to name it in a guard.
pub struct SecretReport {
    pub def: &'static DiagnosticDef,
    pub range: (u32, u32),
    pub message: String,
    pub culprit: ExprId,
}

/// Every `secret-*` report for this file, in the order the checks produce them,
/// with the later uses of a value folded into its first ([`one_report_per_value`]).
pub fn secret_reports(analysis: &AnalysisResult, tree: &SyntaxTree) -> Vec<SecretReport> {
    one_report_per_value(analysis, tree, every_secret_report(analysis, tree))
}

/// Every `secret-*` report for this file, none folded.
fn every_secret_report(analysis: &AnalysisResult, tree: &SyntaxTree) -> Vec<SecretReport> {
    let mut reports = Vec::new();
    if !analysis.secrets_enabled() {
        return reports;
    }
    let reasons = UntypedReasons::default();
    for suspects in [Suspects::Secret, Suspects::Any] {
        let check = Check { analysis, suspects, reasons: &reasons };
        check_operators(check, &mut reports);
        check_for_bounds(check, &mut reports);
        check_conditions(check, tree, &mut reports);
        check_table_keys(check, &mut reports);
        check_access(check, &mut reports);
        check_arguments(check, &mut reports);
    }
    reports
}

/// Which values a run of the checks holds to the rules for secrets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Suspects {
    /// Those whose type says they may be secret.
    Secret,
    /// Those typed `any`, or without a declared type, that no guard has proven
    /// readable (`secret-any`).
    Any,
}

#[derive(Clone, Copy)]
struct Check<'a> {
    analysis: &'a AnalysisResult,
    suspects: Suspects,
    reasons: &'a UntypedReasons,
}

impl Check<'_> {
    fn suspects(self, expr: ExprId) -> bool {
        match self.suspects {
            Suspects::Secret => is_secret(self.analysis, expr),
            Suspects::Any => holds_unproven(self.analysis, expr, Proof::Readable, self.reasons),
        }
    }

    /// The code to report under, where `secret` is the operation's own.
    fn def(self, secret: &'static DiagnosticDef) -> &'static DiagnosticDef {
        match self.suspects {
            Suspects::Secret => secret,
            Suspects::Any => &super::SECRET_ANY,
        }
    }

    /// "value from `UnitHealth` may be secret", "`value` is typed `any` and may be secret".
    fn describe(self, expr: ExprId, noun: &str) -> String {
        if self.suspects == Suspects::Secret {
            return describe(self.analysis, expr, noun);
        }
        let name = operand_name(self.analysis, expr)
            .map_or_else(|| "this value".to_string(), |(_, name)| format!("`{name}`"));
        let why = untyped_reason(self.analysis, expr, self.reasons).unwrap_or("is typed `any`");
        format!("{name} {why} and may be secret")
    }

    /// Record `def` over `range` as "<describe>; <action>".
    fn report(self, reports: &mut Vec<SecretReport>, def: &'static DiagnosticDef, culprit: ExprId, noun: &str, action: &str, range: (u32, u32)) {
        reports.push(SecretReport {
            def: self.def(def),
            range,
            message: format!("{}; {action}", self.describe(culprit, noun)),
            culprit,
        });
    }
}

/// What a guard has to show of a value whose type nothing declares.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Proof {
    /// That it isn't secret: `canaccessvalue(v)`, `not issecretvalue(v)`.
    Readable,
    /// What it is: `type(v) == "table"`.
    Type,
}

/// Whether `expr` is an `any` value, or one of no declared type that a parameter
/// brought in, for which no guard gives the `proof`.
///
/// A guard leaves `any` the type it was, so the proof is read off the narrowing
/// the guard recorded: the secrecy stripped from the value, or from the one it was
/// copied from. A `type()` check proves nothing (`type(secret)` is the real type),
/// so it isn't the [`Proof::Readable`] one. One read through an unproven
/// `any` doesn't: that read is what gets reported.
pub(super) fn holds_unproven(analysis: &AnalysisResult, expr: ExprId, proof: Proof, reasons: &UntypedReasons) -> bool {
    /// Follows a value to where its type was decided. `seen` ends the cycles a
    /// loop's reassignments make.
    fn trace(analysis: &AnalysisResult, expr: ExprId, proof: Proof, seen: &mut HashSet<ExprId>, reasons: &UntypedReasons) -> bool {
        if !seen.insert(expr) {
            return false;
        }
        let is_untyped = untyped_reason(analysis, expr, reasons).is_some();
        let mut follow = |inner: ExprId| ensure_sufficient_stack(|| trace(analysis, inner, proof, seen, reasons));
        match analysis.expr(expr) {
            Expr::CastRemove(_, stripped) if proof == Proof::Readable && stripped.contains_secret_guard() => false,
            Expr::TypeFilter(..) if proof == Proof::Type => false,
            Expr::CastRemove(inner, _) | Expr::TypeFilter(inner, _) | Expr::CastAdd(inner, _) | Expr::Grouped(inner)
            | Expr::StripNil(inner) | Expr::StripFalsy(inner) | Expr::AssignNarrow { inner, .. } => follow(*inner),
            // What a failed truth test leaves: `nil` or an ordinary `false`.
            Expr::StripTruthy(_) => false,
            Expr::BranchMerge(branches) => branches.clone().into_iter().any(follow),
            Expr::BinaryOp { op: Operator::Or, lhs, rhs } => follow(*lhs) || follow(*rhs),
            Expr::BinaryOp { op: Operator::And, rhs, .. } => follow(*rhs),
            // The operation itself is what would error.
            Expr::BinaryOp { .. } | Expr::UnaryOp { .. } => false,
            Expr::FieldAccess { table, .. } | Expr::BracketIndex { table, .. } => is_untyped && !follow(*table),
            Expr::FunctionCall { func, .. } => {
                is_untyped
                    && !matches!(analysis.expr(unwrap_to_inner_expr(&analysis.ir, *func)),
                        Expr::FieldAccess { table, .. } if follow(*table))
            }
            Expr::SymbolRef(sym, ver) if is_declared_write(analysis, *sym, *ver) => false,
            Expr::SymbolRef(sym, ver) if !sym.is_external() => {
                let version = analysis.sym(*sym).versions.get(*ver);
                match version.and_then(|v| v.type_source).map(|source| (source, analysis.expr(source))) {
                    // A narrowed, merged or copied value is what it was made from.
                    Some((source, Expr::CastRemove(..) | Expr::TypeFilter(..) | Expr::CastAdd(..) | Expr::Grouped(_)
                        | Expr::StripNil(_) | Expr::StripFalsy(_) | Expr::StripTruthy(_) | Expr::AssignNarrow { .. }
                        | Expr::BranchMerge(_) | Expr::SymbolRef(..) | Expr::BinaryOp { .. })) => follow(source),
                    // A secret can't be a table's key.
                    Some((_, Expr::ForInVar { var_index: 0, .. })) if proof == Proof::Readable => false,
                    _ => is_untyped,
                }
            }
            _ => is_untyped,
        }
    }
    trace(analysis, expr, proof, &mut HashSet::default(), reasons)
}

/// Whether version `ver` of `sym` is a later assignment to a variable declared
/// `---@type T`: the declaration says what it holds, whatever is assigned.
fn is_declared_write(analysis: &AnalysisResult, sym: SymbolIndex, ver: usize) -> bool {
    !sym.is_external()
        && analysis.ir.symbol_type_annotations.get(&sym).is_some_and(|ty| !matches!(ty, ValueType::Any))
        && analysis.sym(sym).versions.get(ver).is_some_and(|v| v.original_type_source.is_some())
}

/// What [`untyped_reason`] found for each value a pass asked about. A pass asks it of
/// every value of a chain (`a.b.c`), at each of the chain's accesses, and one of no
/// known type resolves the whole chain below it: kept per pass, or a chain costs the
/// cube of its length.
pub(super) type UntypedReasons = RefCell<HashMap<ExprId, Option<&'static str>>>;

/// Why nothing declares what `expr` is, for messages: it is `any`, or a parameter
/// (`...` included) without an annotation, or a value of no known type read or
/// returned from one of those. A type guessed from the function's body (`v + 1`
/// makes `v` a number) is no declaration: it describes the uses being checked.
/// Guards don't matter here: one that proves a table readable says nothing about
/// its fields.
pub(super) fn untyped_reason(analysis: &AnalysisResult, expr: ExprId, reasons: &UntypedReasons) -> Option<&'static str> {
    let mut reasons = reasons.borrow_mut();
    const ANY: &str = "is typed `any`";
    const UNDECLARED: &str = "has no declared type";
    let mut seen = HashSet::default();
    // The values walked, and whether each is `any`.
    let mut path: Vec<(ExprId, bool)> = Vec::new();
    let mut current = expr;
    let mut reason = loop {
        if let Some(&known) = reasons.get(&current) {
            break known;
        }
        // A loop's reassignments go around.
        if !seen.insert(current) {
            let any = path.iter().any(|&(_, any)| any);
            return any.then_some(ANY);
        }
        let is_any = is_any(analysis, current);
        path.push((current, is_any));
        let unknown = is_any || analysis.resolve_expr_type(current).is_none();
        let next = match analysis.expr(current) {
            Expr::SymbolRef(sym, ver) if is_declared_write(analysis, *sym, *ver) => None,
            Expr::SymbolRef(sym, ver) if !sym.is_external() => {
                if *ver == 0 && analysis.ir.param_symbols.contains(sym) {
                    let is_self = matches!(&analysis.sym(*sym).id, SymbolIdentifier::Name(name) if name == "self");
                    let undeclared = !is_self && ((unknown && !is_any) || analysis.ir.body_typed_params.contains(sym));
                    if undeclared {
                        break Some(UNDECLARED);
                    }
                    None
                } else {
                    analysis.sym(*sym).versions.get(*ver).and_then(|v| v.type_source)
                }
            }
            Expr::VarArgs(_, file_level) => {
                if unknown && !is_any && !file_level {
                    break Some(UNDECLARED);
                }
                None
            }
            Expr::CastRemove(inner, _) | Expr::TypeFilter(inner, _) | Expr::CastAdd(inner, _) | Expr::Grouped(inner)
            | Expr::StripNil(inner) | Expr::StripFalsy(inner) | Expr::AssignNarrow { inner, .. } => Some(*inner),
            Expr::FieldAccess { table, .. } | Expr::BracketIndex { table, .. } if unknown => Some(*table),
            Expr::FunctionCall { func, .. } if unknown => Some(*func),
            // What a loop over a value gives comes from it.
            Expr::ForInVar { iterator_call, state_expr, .. } if unknown => Some(state_expr.unwrap_or_else(|| iterated(analysis, *iterator_call))),
            _ => None,
        };
        match next {
            Some(next) => current = next,
            None => break None,
        }
    };
    for (value, is_any) in path.into_iter().rev() {
        if is_any {
            reason = reason.or(Some(ANY));
        }
        reasons.insert(value, reason);
    }
    reason
}

/// The value a loop over `iterator` goes through: `t` in `pairs(t)`, for a generic
/// iterator function like it; otherwise the iterator itself.
fn iterated(analysis: &AnalysisResult, iterator: ExprId) -> ExprId {
    if let Expr::FunctionCall { func, args, is_method_call: false, .. } = analysis.expr(iterator)
        && let Some(&first) = args.first()
        && let Some(ValueType::Function(Some(func_idx))) = analysis.resolve_expr_type(*func)
        && !analysis.func(func_idx).generics.is_empty()
    {
        return first;
    }
    iterator
}

/// Whether `expr` resolved to `any`, without cloning its type when it is cached.
fn is_any(analysis: &AnalysisResult, expr: ExprId) -> bool {
    let any = |ty: &ValueType| match ty {
        ValueType::Any => true,
        ValueType::Union(members) => members.contains(&ValueType::Any),
        _ => false,
    };
    match analysis.resolved_expr_cache_get(expr) {
        Some(ty) => any(ty),
        None => analysis.resolve_expr_type(expr).is_some_and(|ty| any(&ty)),
    }
}

/// Fold each report into an earlier one of the same code blaming the same
/// variable, or field chain on one, when that earlier use always runs first:
/// its error stops the code before the later use, and one guard where the value
/// is fetched covers both. The kept report counts the uses it stands for. A use
/// the earlier one doesn't always precede — after a loop or branch it sits in,
/// or after the right side of an `and`/`or` — keeps its own report, as does one
/// of another code (which a config or `@diagnostic` directive may leave shown
/// when it hides the first). A reassignment (a new value, so a new key) or a
/// write to the field chain in between starts over.
pub(super) fn one_report_per_value(analysis: &AnalysisResult, tree: &SyntaxTree, reports: Vec<SecretReport>) -> Vec<SecretReport> {
    struct Kept {
        key: SecretArgKey,
        code: &'static str,
        report: usize,
        /// The source the kept use always runs before (when it runs at all).
        dominates: (u32, u32),
        /// The start of the last use folded into it.
        last: u32,
    }
    let root = SyntaxNode::new_root(tree);
    let mut order: Vec<usize> = (0..reports.len()).collect();
    order.sort_by_key(|&i| reports[i].range);
    let mut kept: Vec<Kept> = Vec::new();
    let mut folded = vec![0usize; reports.len()];
    let mut dropped = vec![false; reports.len()];
    for i in order {
        let Some(key) = analysis.ir.secret_arg_key(reports[i].culprit)
            .filter(|key| matches!(key, SecretArgKey::Symbol(..) | SecretArgKey::Field(..)))
        else { continue };
        let (code, start) = (reports[i].def.code, reports[i].range.0);
        let into = kept.iter_mut().rev().find(|k| {
            k.key == key
                && k.code == code
                && (k.dominates.0..k.dominates.1).contains(&start)
                && !analysis.ir.field_written_before(&key, (k.last, start), start)
        });
        match into {
            Some(k) => {
                folded[k.report] += 1;
                dropped[i] = true;
                k.last = start;
            }
            None => kept.push(Kept { key, code, report: i, dominates: dominated_after(root, start), last: start }),
        }
    }
    reports.into_iter().enumerate()
        .filter(|(i, _)| !dropped[*i])
        .map(|(i, mut report)| {
            match folded[i] {
                0 => {}
                1 => report.message.push_str(" (and 1 more use below)"),
                n => report.message.push_str(&format!(" (and {n} more uses below)")),
            }
            report
        })
        .collect()
}

/// The source that code at `offset` always runs before: the rest of its block
/// — or, inside the right side of an `and`/`or`, only that operand, which
/// runs only when the left side lets it.
fn dominated_after(root: SyntaxNode<'_>, offset: u32) -> (u32, u32) {
    let Some(token) = root.token_at_offset(TextSize::from(offset)).right_biased() else { return (offset, offset) };
    // The innermost node or token on the path up, which the next node contains.
    let mut inner = token.text_range();
    let mut node = token.parent();
    while let Some(current) = node {
        match current.kind() {
            SyntaxKind::Block => return (offset, u32::from(current.text_range().end())),
            SyntaxKind::BinaryExpression => {
                let right_of_and_or = current.children_with_tokens().any(|t| {
                    matches!(t.kind(), SyntaxKind::AndKeyword | SyntaxKind::OrKeyword)
                        && t.text_range().end() <= inner.start()
                });
                if right_of_and_or {
                    return (offset, u32::from(inner.end()));
                }
            }
            _ => {}
        }
        inner = current.text_range();
        node = current.parent();
    }
    (offset, u32::from(inner.end()))
}
/// The values a guard placed at `start` would have to name to silence every
/// `secret-*` report in `[start, end)`: each written as the name or field chain
/// it has in the source, in report order and without repeats.
///
/// `includes_any` counts the `secret-any` reports too.
///
/// `None` when some flagged operand can't be named there — a call result or a
/// computed index has no name at all, and a local declared inside the guarded
/// region has none *yet* at `start`, where naming it would test a nil global
/// instead.
pub fn secret_guard_operands(analysis: &AnalysisResult, tree: &SyntaxTree, (start, end): (u32, u32), includes_any: bool) -> Option<Vec<String>> {
    let scope = analysis.scope_at_offset(start).unwrap_or(ScopeIndex(0));
    let mut names: Vec<String> = Vec::new();
    // Every report, folded ones included: the guard wraps this statement alone.
    for report in every_secret_report(analysis, tree) {
        if report.range.0 < start || report.range.1 > end || (report.def.code == super::SECRET_ANY.code && !includes_any) {
            continue;
        }
        let (root, name) = operand_name(analysis, report.culprit)?;
        let root_name = SymbolIdentifier::Name(name.split(['.', '[']).next()?.to_string());
        if analysis.get_symbol_at(&root_name, scope, start) != Some(root) {
            return None;
        }
        if !names.contains(&name) {
            names.push(name);
        }
    }
    (!names.is_empty()).then_some(names)
}

/// `hp`, `self.hp`, `auras[1].duration` — the source spelling of an operand that a
/// guard call can repeat, with the symbol its root resolved to. `None` for
/// anything else.
pub(super) fn operand_name(analysis: &AnalysisResult, expr: ExprId) -> Option<(SymbolIndex, String)> {
    let mut chain = Vec::new();
    let mut current = unwrap_to_inner_expr(&analysis.ir, expr);
    loop {
        match analysis.expr(current) {
            Expr::CastAdd(inner, _) | Expr::CastRemove(inner, _) | Expr::TypeFilter(inner, _) => {
                current = unwrap_to_inner_expr(&analysis.ir, *inner);
            }
            Expr::FieldAccess { table, field, .. } => {
                chain.push(format!(".{field}"));
                current = unwrap_to_inner_expr(&analysis.ir, *table);
            }
            // A number key: `[1]`, as written.
            Expr::BracketIndex { table, literal_key: Some(key), .. } if key.starts_with('[') => {
                chain.push(key.clone());
                current = unwrap_to_inner_expr(&analysis.ir, *table);
            }
            Expr::SymbolRef(sym, _) => {
                let SymbolIdentifier::Name(root) = &analysis.sym(*sym).id else { return None };
                chain.push(root.clone());
                chain.reverse();
                return Some((*sym, chain.concat()));
            }
            _ => return None,
        }
    }
}

/// Whether secret values apply to `expr` (at `offset`): not inside a
/// Classic-only flavor guard or a guarded `and` chain, nor where
/// `HasSecretRestrictions` is false.
fn active_at(analysis: &AnalysisResult, expr: ExprId, offset: u32) -> bool {
    let scope = analysis.scope_at_offset(offset).unwrap_or(ScopeIndex(0));
    analysis.active_flavors_for_expr(expr, scope, offset) & crate::flavor::SECRET_VALUE_FLAVORS != 0
        && !analysis.ir.secret_context_at(offset).is_some_and(|context| context.all)
}

/// Whether `expr` may hold a secret, without cloning its type when it is cached.
fn is_secret(analysis: &AnalysisResult, expr: ExprId) -> bool {
    if let Some(ty) = analysis.resolved_expr_cache_get(expr) {
        return ty.has_secret();
    }
    if let Expr::SymbolRef(sym, ver) = analysis.expr(expr)
        && let Some(ty) = analysis.sym(*sym).versions.get(*ver).and_then(|v| v.resolved_type.as_ref())
    {
        return ty.has_secret();
    }
    analysis.resolve_expr_type(expr).is_some_and(|ty| ty.has_secret())
}

/// "value from `UnitHealth` may be secret".
fn describe(analysis: &AnalysisResult, expr: ExprId, noun: &str) -> String {
    match secret_origin(analysis, expr, 0) {
        Some(origin) => format!("{noun} from `{origin}` may be secret"),
        None => format!("this {noun} may be secret"),
    }
}

/// An arithmetic, comparison, or negation that `crate::secrets` says errors
/// because an operand may be secret: that operand, the diagnostic, and what
/// to say about it.
fn erroring_secret_op(check: Check<'_>, expr: ExprId) -> Option<(ExprId, &'static DiagnosticDef, &'static str)> {
    let analysis = check.analysis;
    match analysis.expr(unwrap_to_inner_expr(&analysis.ir, expr)) {
        Expr::BinaryOp { op, lhs, rhs } if op.is_arithmetic() || op.is_comparison() => {
            // What a suspect is at runtime isn't known, whatever type was guessed for it.
            let operand_type = |operand: ExprId| match check.suspects {
                Suspects::Secret => analysis.resolve_expr_type(operand),
                Suspects::Any => Some(analysis.resolve_expr_type(operand)
                    .filter(|ty| ty.has_secret() || !check.suspects(operand))
                    .unwrap_or(ValueType::Any)),
            };
            let (lt, rt) = (operand_type(*lhs)?, operand_type(*rhs)?);
            // One already reported for the operand whose type says it may be secret.
            if check.suspects == Suspects::Any && (lt.has_secret() || rt.has_secret()) {
                return None;
            }
            if crate::secrets::binary_op_rule(*op, &lt, &rt) != SecretRule::Error {
                return None;
            }
            let culprit = [*lhs, *rhs].into_iter().find(|&operand| check.suspects(operand))?;
            Some(if op.is_comparison() {
                (culprit, &super::SECRET_COMPARISON, "comparing it errors in addon code; guard with `canaccessvalue`")
            } else {
                (culprit, &super::SECRET_ARITHMETIC, "arithmetic on it errors in addon code; guard with `canaccessvalue` or pass it to a widget")
            })
        }
        Expr::UnaryOp { op: Operator::Subtract, operand }
            if crate::secrets::NEGATE == SecretRule::Error && check.suspects(*operand) =>
        {
            Some((*operand, &super::SECRET_ARITHMETIC, "negating it errors in addon code; guard with `canaccessvalue` or pass it to a widget"))
        }
        _ => None,
    }
}

fn check_operators(check: Check<'_>, reports: &mut Vec<SecretReport>) {
    let analysis = check.analysis;
    let binary = analysis.ir.binary_op_sites.iter().map(|s| (s.expr_id, s.expr_start, s.expr_end));
    let unary = analysis.ir.unary_op_sites.iter().copied();
    for (expr, start, end) in binary.chain(unary) {
        let Some((culprit, def, action)) = erroring_secret_op(check, expr) else { continue };
        // One report per root cause: an operand that is itself an erroring
        // secret operation was already reported at its own site.
        if !active_at(analysis, expr, start) || erroring_secret_op(check, culprit).is_some() {
            continue;
        }
        check.report(
            reports, def, culprit, "value", action, (start, end));
    }
}

/// A numeric `for` loop's start, limit, and step.
fn check_for_bounds(check: Check<'_>, reports: &mut Vec<SecretReport>) {
    let analysis = check.analysis;
    if crate::secrets::NUMERIC_FOR_BOUND != SecretRule::Error {
        return;
    }
    for &(bound, start, end) in &analysis.ir.numeric_for_bound_sites {
        if !check.suspects(bound) || !active_at(analysis, bound, start) || erroring_secret_op(check, bound).is_some() {
            continue;
        }
        check.report(
            reports, &super::SECRET_COMPARISON, bound, "value",
            "using it as a `for` loop bound errors in addon code; guard with `canaccessvalue`",
            (start, end),
        );
    }
}

/// Every truth test Lua forces: a condition, `not`, and the left operand of
/// `and`/`or`. Testing an `and`/`or` expression tests its right operand (the
/// operator tests its left one), so each operand of a chain is checked once.
fn check_conditions(check: Check<'_>, tree: &SyntaxTree, reports: &mut Vec<SecretReport>) {
    let analysis = check.analysis;
    let conditions = analysis.ir.condition_sites.iter().map(|s| (s.expr_id, (s.start, s.end)));
    let nots = analysis.ir.unary_op_sites.iter().filter_map(|&(expr_id, start, end)| match *analysis.expr(expr_id) {
        Expr::UnaryOp { op: Operator::Not, operand } => Some((operand, (start, end))),
        _ => None,
    });
    let left_operands = analysis.ir.binary_op_sites.iter().filter_map(|site| match *analysis.expr(site.expr_id) {
        Expr::BinaryOp { op: Operator::And | Operator::Or, lhs, .. } => Some((lhs, (site.expr_start, site.op_start))),
        _ => None,
    });
    for (tested, range) in conditions.chain(nots).chain(left_operands) {
        check_truth_test(check, tree, tested, range, reports);
    }
}

/// The operand a truth test of `expr` tests — through `and`/`or` to the right
/// operand — and the innermost `and`/`or` it was reached through.
fn tested_operand(analysis: &AnalysisResult, expr: ExprId) -> (ExprId, Option<ExprId>) {
    let mut expr = unwrap_to_inner_expr(&analysis.ir, expr);
    let mut via = None;
    while let Expr::BinaryOp { op: Operator::And | Operator::Or, rhs, .. } = *analysis.expr(expr) {
        via = Some(expr);
        expr = unwrap_to_inner_expr(&analysis.ir, rhs);
    }
    (expr, via)
}

fn check_truth_test(check: Check<'_>, tree: &SyntaxTree, expr: ExprId, fallback: (u32, u32), reports: &mut Vec<SecretReport>) {
    let analysis = check.analysis;
    let (operand, via) = tested_operand(analysis, expr);
    if !check.suspects(operand) {
        return;
    }
    let errors = match check.suspects {
        Suspects::Secret => analysis.resolve_expr_type(operand)
            .is_some_and(|ty| crate::secrets::truth_test_rule(&ty) == SecretRule::Error),
        // It can be a secret boolean as well as any other.
        Suspects::Any => true,
    };
    if !errors || !active_at(analysis, operand, fallback.0) {
        return;
    }
    // A right operand without a range of its own spans from after its operator.
    let range = expr_range(analysis, operand)
        .or_else(|| {
            let site = analysis.ir.binary_op_sites.iter().find(|s| Some(s.expr_id) == via)?;
            Some((skip_trivia(tree, site.op_end), site.expr_end))
        })
        .unwrap_or(fallback);
    check.report(
        reports, &super::SECRET_CONDITION, operand, "boolean",
        match check.suspects {
            Suspects::Secret => "testing it errors in addon code; guard with `canaccessvalue` or use a `...FromBoolean` API",
            Suspects::Any => "testing it errors in addon code when it is a boolean; compare it to `nil` or guard with `canaccessvalue`",
        },
        range,
    );
}

/// The first offset at or after `offset` that isn't whitespace or a comment.
pub(super) fn skip_trivia(tree: &SyntaxTree, mut offset: u32) -> u32 {
    let root = SyntaxNode::new_root(tree);
    while let Some(token) = root.token_at_offset(TextSize::from(offset)).right_biased()
        && token.kind().is_trivia()
    {
        offset = u32::from(token.text_range().end());
    }
    offset
}

/// Best-effort source range of an expression: a binary-op site, call, or field access.
fn expr_range(analysis: &AnalysisResult, expr: ExprId) -> Option<(u32, u32)> {
    let expr = unwrap_to_inner_expr(&analysis.ir, expr);
    if let Some(site) = analysis.ir.binary_op_sites.iter().find(|s| s.expr_id == expr) {
        return Some((site.expr_start, site.expr_end));
    }
    match analysis.expr(expr) {
        Expr::FunctionCall { call_range, .. } => Some(*call_range),
        Expr::FieldAccess { field_range, .. } => *field_range,
        _ => None,
    }
}

fn check_table_keys(check: Check<'_>, reports: &mut Vec<SecretReport>) {
    let analysis = check.analysis;
    // The same bracket can be recorded twice; dedupe only what gets reported.
    let mut seen = crate::collections::HashSet::default();
    for &(key, start, end) in &analysis.ir.bracket_index_sites {
        if crate::secrets::TABLE_KEY != SecretRule::Error
            || !check.suspects(key)
            || !active_at(analysis, key, start)
            || erroring_secret_op(check, key).is_some()
            || !seen.insert((start, end))
        {
            continue;
        }
        check.report(
            reports, &super::SECRET_TABLE_KEY, key, "value",
            "using it as a table key errors in addon code; guard with `canaccessvalue`",
            (start, end),
        );
    }
}

/// `#`, indexing (`x.y`, `x[k]`, `x:m()`), and calls on a value that may be
/// secret, reported at that value.
fn check_access(check: Check<'_>, reports: &mut Vec<SecretReport>) {
    let analysis = check.analysis;
    let lengths = analysis.ir.unary_op_sites.iter().filter_map(|&(expr_id, start, end)| match *analysis.expr(expr_id) {
        Expr::UnaryOp { op: Operator::ArrayLength, operand } => Some((operand, (start, end), crate::secrets::LENGTH, "taking its length")),
        _ => None,
    });
    // An `any` that is called is a function by the author's word, as good as any type.
    let sites = analysis.ir.access_sites.iter()
        .filter(|site| check.suspects == Suspects::Secret || !matches!(site.kind, AccessKind::Call));
    let accesses = sites.map(|site| {
        let (rule, action) = match site.kind {
            AccessKind::Index => (crate::secrets::INDEX, "indexing it"),
            AccessKind::Method => (crate::secrets::INDEX, "calling a method on it"),
            AccessKind::Call => (crate::secrets::CALL, "calling it"),
        };
        (site.receiver, (site.start, site.end), rule, action)
    });
    // `local a, b = f()` lowers the call once per name; report each site once.
    let mut seen = crate::collections::HashSet::default();
    for (value, range, rule, action) in lengths.chain(accesses) {
        if rule != SecretRule::Error
            || !check.suspects(value)
            || !active_at(analysis, value, range.0)
            || erroring_secret_op(check, value).is_some()
            || !seen.insert(range)
        {
            continue;
        }
        check.report(
            reports, &super::SECRET_ACCESS, value, "value",
            &format!("{action} errors in addon code; guard with `canaccessvalue`"),
            range,
        );
    }
}

fn check_arguments(check: Check<'_>, reports: &mut Vec<SecretReport>) {
    let analysis = check.analysis;
    for (call_expr, cr) in &analysis.ir.call_resolutions {
        let Some(policy) = analysis.func(cr.func_idx).secret.as_ref().and_then(|m| m.args.as_ref()) else { continue };
        if crate::secrets::argument_rule(Some(policy.policy)) != SecretRule::Error {
            continue;
        }
        // `none` rejects every caller; `untainted` rejects addon code only.
        let rejection = match policy.policy {
            SecretArgsPolicy::AllowedWhenUntainted => "does not accept secret values from addon code",
            _ => "never accepts secret values",
        };
        // Most of the API rejects secrets, so this runs on nearly every call:
        // name the callee only once a report is certain.
        let mut callee = None;
        for arg in &cr.expected_args {
            // A policy naming its parameters rejects secrets only there.
            if !policy.covers(&arg.param_name)
                || !check.suspects(arg.arg_expr)
                || !active_at(analysis, arg.arg_expr, arg.start)
            {
                continue;
            }
            let callee = callee.get_or_insert_with(|| {
                match analysis.expr(*call_expr) {
                    Expr::FunctionCall { func, is_method_call, .. } => callee_name(analysis, *func, *is_method_call),
                    _ => None,
                }
                .map_or_else(|| "this function".to_string(), |n| format!("`{n}`"))
            });
            reports.push(SecretReport {
                def: check.def(&super::SECRET_ARGUMENT),
                range: (arg.start, arg.end),
                message: format!("{callee} {rejection}, but {}{}; guard with `canaccessvalue`", if check.suspects == Suspects::Secret { "this " } else { "" }, check.describe(arg.arg_expr, "value")),
                culprit: arg.arg_expr,
            });
        }
    }
}

/// Where a secret value came from, for messages: the API call that produced it
/// (`UnitHealth`, `C_Spell.GetSpellCooldown`, `frame:GetText`) or the structure
/// field it was read from.
fn secret_origin(analysis: &AnalysisResult, expr: ExprId, depth: usize) -> Option<String> {
    if depth > 16 {
        return None;
    }
    match analysis.expr(unwrap_to_inner_expr(&analysis.ir, expr)) {
        Expr::CastAdd(inner, _) | Expr::CastRemove(inner, _) | Expr::TypeFilter(inner, _) => {
            secret_origin(analysis, *inner, depth + 1)
        }
        Expr::SymbolRef(sym, ver) => {
            let symbol = analysis.sym(*sym);
            let from_source = symbol.versions.get(*ver)
                .and_then(|v| v.type_source)
                .filter(|_| !sym.is_external())
                .and_then(|source| secret_origin(analysis, source, depth + 1));
            // A value typed by annotation (or with an untraceable source) is named
            // after its variable.
            from_source.or_else(|| match &symbol.id {
                SymbolIdentifier::Name(name) => Some(name.clone()),
                _ => None,
            })
        }
        Expr::BranchMerge(branches) => branches.iter()
            .find(|b| is_secret(analysis, **b))
            .and_then(|b| secret_origin(analysis, *b, depth + 1)),
        Expr::FunctionCall { func, is_method_call, .. } => callee_name(analysis, *func, *is_method_call),
        Expr::FieldAccess { table, field, .. } => {
            let class = match analysis.resolve_expr_type(*table)?.into_strip_opaque() {
                ValueType::Table(Some(idx)) => analysis.table(idx).class_name.clone(),
                _ => None,
            };
            Some(match class {
                Some(class) => format!("{class}.{field}"),
                None => field.clone(),
            })
        }
        Expr::BinaryOp { lhs, rhs, .. } => {
            let secret_side = if is_secret(analysis, *lhs) { *lhs } else { *rhs };
            secret_origin(analysis, secret_side, depth + 1)
        }
        Expr::UnaryOp { operand, .. } => secret_origin(analysis, *operand, depth + 1),
        _ => None,
    }
}

/// `UnitHealth`, `C_Spell.GetSpellCooldown`, or `bar:GetValue` from a callee expression.
fn callee_name(analysis: &AnalysisResult, func: ExprId, is_method_call: bool) -> Option<String> {
    let func = unwrap_to_inner_expr(&analysis.ir, func);
    if let Expr::SymbolRef(sym, _) = analysis.expr(func) {
        return match &analysis.sym(*sym).id {
            SymbolIdentifier::Name(name) => Some(name.clone()),
            _ => None,
        };
    }
    let (root, chain) = analysis.ir.extract_field_chain(func)?;
    let SymbolIdentifier::Name(root_name) = &analysis.sym(root).id else { return None };
    let (last, init) = chain.split_last()?;
    let sep = if is_method_call { ":" } else { "." };
    let mut name = root_name.clone();
    for part in init {
        name.push('.');
        name.push_str(part);
    }
    Some(format!("{name}{sep}{last}"))
}
