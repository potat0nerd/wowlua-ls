use crate::analysis::AnalysisResult;
use crate::ast::{AstNode, Assign, Expression, LocalAssign};
use crate::collections::HashMap;
use crate::syntax::tree::{SyntaxNode, SyntaxTree};
use crate::types::{
    CallResolution, Expr, ExprId, Function, FunctionIndex, SymbolIdentifier, ValueType,
};
use super::{DiagnosticPass, WowDiagnostic};

pub struct DestructureArity;

/// Walk LocalAssign and Assign nodes. When the last RHS expression is a
/// function call and the number of LHS variables exceeds the function's
/// return arity, emit `unbalanced-assignments`.
impl DiagnosticPass for DestructureArity {
    fn run(
        &self,
        analysis: &AnalysisResult,
        tree: &SyntaxTree,
        diags: &mut Vec<WowDiagnostic>,
    ) {
        let root = SyntaxNode::new_root(tree);
        for node in root.descendants() {
            if let Some(assign) = LocalAssign::cast(node) {
                let Some(name_list) = assign.name_list() else { continue };
                let lhs_count = name_list.names().len();
                let expressions = assign
                    .expression_list()
                    .map(|el| el.expressions())
                    .unwrap_or_default();
                check_assignment(diags, analysis, lhs_count, &expressions, assign.syntax().text_range());
            } else if let Some(assign) = Assign::cast(node) {
                let Some(var_list) = assign.variable_list() else { continue };
                let lhs_count = var_list.identifiers().len();
                let expressions = assign
                    .expression_list()
                    .map(|el| el.expressions())
                    .unwrap_or_default();
                check_assignment(diags, analysis, lhs_count, &expressions, assign.syntax().text_range());
            }
        }
    }
}

/// Shared logic for both local and non-local assignments. Checks whether
/// the last RHS expression is a function call whose return arity is less
/// than the number of LHS variables receiving values from it.
fn check_assignment(
    diags: &mut Vec<WowDiagnostic>,
    analysis: &AnalysisResult,
    lhs_count: usize,
    expressions: &[Expression<'_>],
    assign_range: crate::syntax::tree::TextRange,
) {
    // Only handle multi-return: more LHS targets than RHS expressions,
    // with the last RHS being a function call.
    if lhs_count <= expressions.len() { return; }
    let Some(Expression::FunctionCall(call)) = expressions.last() else { return };
    let call_range = call.syntax().text_range();
    let call_start = u32::from(call_range.start());
    let call_end = u32::from(call_range.end());

    let (expr_id, arity) = if let Some((expr_id, cr)) = find_call_resolution(analysis, call_start, call_end) {
        // The call may reach any of several functions: it gives as many values as the one
        // returning the most.
        let Some(arity) = std::iter::once(return_arity(analysis, cr.func_idx, Some(&cr), 0))
            .chain(other_callees(analysis, expr_id, cr.func_idx).into_iter().map(|f| return_arity(analysis, f, None, 0)))
            .chain(other_inline_callees(analysis, expr_id).into_iter().map(|s| shape_return_arity(&s)))
            .try_fold(0, |most, arity| Some(most.max(arity?)))
        else {
            return;
        };
        (expr_id, arity)
    } else if let Some((expr_id, arity)) = find_inline_call_arity(analysis, call_start, call_end) {
        (expr_id, arity)
    } else {
        return;
    };

    // Variables receiving values from the call = lhs_count - (expressions.len() - 1)
    let vars_from_call = lhs_count - (expressions.len() - 1);
    if vars_from_call > arity {
        let func_name = find_call_name(analysis, expr_id);
        let msg = format_message(func_name.as_deref(), arity, vars_from_call);
        super::UNBALANCED_ASSIGNMENTS.emit(
            diags,
            msg,
            u32::from(assign_range.start()) as usize,
            u32::from(assign_range.end()) as usize,
        );
    }
}

/// Find the IR `FunctionCall` expr at `ret_index=0` that matches the given
/// AST call range, and return its ExprId + CallResolution.
fn find_call_resolution(
    analysis: &AnalysisResult,
    call_start: u32,
    call_end: u32,
) -> Option<(ExprId, CallResolution)> {
    for (expr_id, expr) in analysis.local_exprs() {
        if let Expr::FunctionCall {
            call_range: (s, e),
            ret_index: 0,
            ..
        } = expr
            && *s == call_start && *e == call_end
        {
            if let Some(cr) = analysis.ir.call_resolutions.get(&expr_id) {
                return Some((expr_id, cr.clone()));
            }
            // No call_resolutions entry — this happens for calls that the
            // resolver couldn't fully process (e.g. no type-args to bind).
            // Fall back to resolving the callee type directly.
            if let Expr::FunctionCall { func: callee, .. } = expr
                && let Some(func_idx) = resolve_callee(analysis, *callee)
            {
                return Some((
                    expr_id,
                    CallResolution {
                        func_idx,
                        expected_args: Vec::new(),
                        generic_subs: Vec::new(),
                        key_arguments: None,
                        unbound_generics: Vec::new(),
                        projected_f_idx: None,
                        receiver_param_subs: crate::collections::HashMap::default(),
                        receiver_table_idx: None,
                        keyof_arg_targets: crate::collections::HashMap::default(),
                    },
                ));
            }
            return None;
        }
    }
    None
}

/// Resolve a callee expression to a FunctionIndex.
fn resolve_callee(analysis: &AnalysisResult, callee: ExprId) -> Option<FunctionIndex> {
    let callee_type = analysis.resolve_expr_type(callee)?;
    match callee_type {
        ValueType::Function(Some(idx)) => Some(idx),
        ValueType::Table(Some(table_idx)) => {
            if let Some(fi) = analysis.table(table_idx).call_func {
                Some(fi)
            } else {
                analysis.resolve_constructor_func(table_idx)
            }
        }
        _ => None,
    }
}

/// The functions the call `call` may reach besides `resolved`, the one its resolution
/// settled on: the others its callee holds (`local f = new and f1 or f2`, a function
/// defined in each branch of an `if`), and the other definitions the file gives the
/// field it calls.
fn other_callees(analysis: &AnalysisResult, call: ExprId, resolved: FunctionIndex) -> Vec<FunctionIndex> {
    let Expr::FunctionCall { func: callee, .. } = analysis.expr(call) else { return Vec::new() };
    let mut found = held_functions(analysis, *callee);
    if let Expr::FieldAccess { table, field, .. } = analysis.expr(super::unwrap_to_inner_expr(&analysis.ir, *callee))
        && let Some(ValueType::Table(Some(receiver))) = analysis.resolve_expr_type(*table).map(|t| t.strip_nil())
    {
        found.extend(analysis.ir.field_assignments.iter()
            .filter(|write| write.field_name == *field
                && (write.table_idx == receiver || analysis.is_subclass_of(receiver, write.table_idx)))
            .flat_map(|write| held_functions(analysis, write.actual_expr)));
    }
    found.retain(|&idx| idx != resolved);
    found
}

/// The functions `expr` may hold.
fn held_functions(analysis: &AnalysisResult, expr: ExprId) -> Vec<FunctionIndex> {
    if let Expr::FunctionDef(idx) = analysis.expr(expr) {
        return vec![*idx];
    }
    match analysis.resolve_expr_type(expr) {
        Some(ValueType::Function(Some(idx))) => vec![idx],
        Some(ValueType::Union(members)) => members.iter().filter_map(|m| match m {
            ValueType::Function(Some(idx)) => Some(*idx),
            _ => None,
        }).collect(),
        _ => Vec::new(),
    }
}

/// The inline cross-file callable shapes (`FunctionSig` / callable `TableShape`)
/// the call `call` may reach alongside its arena `FunctionIndex`.
fn other_inline_callees(analysis: &AnalysisResult, call: ExprId) -> Vec<std::sync::Arc<crate::types::FunctionShape>> {
    let Expr::FunctionCall { func: callee, .. } = analysis.expr(call) else { return Vec::new() };
    let mut found = held_inline_calls(analysis, *callee);
    if let Expr::FieldAccess { table, field, .. } = analysis.expr(super::unwrap_to_inner_expr(&analysis.ir, *callee))
        && let Some(ValueType::Table(Some(receiver))) = analysis.resolve_expr_type(*table).map(|t| t.strip_nil())
    {
        found.extend(analysis.ir.field_assignments.iter()
            .filter(|write| write.field_name == *field
                && (write.table_idx == receiver || analysis.is_subclass_of(receiver, write.table_idx)))
            .flat_map(|write| held_inline_calls(analysis, write.actual_expr)));
    }
    found
}

fn held_inline_calls(analysis: &AnalysisResult, expr: ExprId) -> Vec<std::sync::Arc<crate::types::FunctionShape>> {
    let Some(ty) = analysis.resolve_expr_type(expr) else { return Vec::new() };
    match ty {
        ValueType::Union(members) => members.iter().filter_map(ValueType::inline_call).cloned().collect(),
        other => other.inline_call().cloned().into_iter().collect(),
    }
}

fn shape_return_arity(shape: &crate::types::FunctionShape) -> Option<usize> {
    if (shape.is_vararg && shape.returns.is_empty())
        || shape.returns.last().is_some_and(is_dynamic_return_type)
    {
        None
    } else {
        Some(shape.returns.len())
    }
}

/// Return arity for a call whose callee resolved purely to inline `FunctionSig` /
/// callable `TableShape` types (which bypass `call_resolutions`).
fn find_inline_call_arity(
    analysis: &AnalysisResult,
    call_start: u32,
    call_end: u32,
) -> Option<(ExprId, usize)> {
    for (expr_id, expr) in analysis.local_exprs() {
        if let Expr::FunctionCall {
            call_range: (s, e),
            ret_index: 0,
            func: callee,
            ..
        } = expr
            && *s == call_start && *e == call_end
        {
            let ty = analysis.resolve_expr_type(*callee)?;
            let calls: Vec<&std::sync::Arc<crate::types::FunctionShape>> = match &ty {
                ValueType::Union(members) => {
                    let non_nil: Vec<&ValueType> = members.iter().filter(|m| !matches!(m, ValueType::Nil)).collect();
                    if non_nil.is_empty() || non_nil.iter().any(|m| m.inline_call().is_none()) {
                        return None;
                    }
                    non_nil.into_iter().filter_map(ValueType::inline_call).collect()
                }
                other => vec![other.inline_call()?],
            };
            let arity = calls.into_iter()
                .map(|s| shape_return_arity(s))
                .try_fold(0, |most, a| Some(most.max(a?)))?;
            return Some((expr_id, arity));
        }
    }
    None
}

/// How many functions deep the count of the values a function returns follows the
/// calls they end in (`return f()`).
const MAX_TAIL_CALLS: usize = 8;

/// The most values the body of `func_idx`, which nothing annotates, returns. `None`
/// where that isn't known: a `return` ending in `...`, or in a call that may give any
/// number of values.
pub fn body_return_count(analysis: &AnalysisResult, func_idx: FunctionIndex) -> Option<usize> {
    returned_values(analysis, func_idx, 0)
}

/// The last value of each `return` in the body of `func_idx`, with its slot.
fn last_returned(analysis: &AnalysisResult, func_idx: FunctionIndex) -> impl Iterator<Item = (usize, Option<ExprId>)> {
    let mut last_values: HashMap<(u32, u32), (usize, Option<ExprId>)> = HashMap::default();
    for &sym in &analysis.func(func_idx).rets {
        let SymbolIdentifier::FunctionRet(owner, slot) = analysis.sym(sym).id else { continue };
        let Some(version) = analysis.sym(sym).versions.first() else { continue };
        if owner != func_idx {
            continue;
        }
        let last = last_values.entry((version.def_node.start, version.def_node.end)).or_insert((slot, version.type_source));
        if slot > last.0 {
            *last = (slot, version.type_source);
        }
    }
    last_values.into_values()
}

fn returned_values(analysis: &AnalysisResult, func_idx: FunctionIndex, tail_calls: usize) -> Option<usize> {
    last_returned(analysis, func_idx).try_fold(0, |most, (slot, value)| {
        let count = match value.map(|v| (v, analysis.expr(v))) {
            Some((_, Expr::VarArgs(..))) => return None,
            // The call gives the values from the slot of its first on.
            Some((call, &Expr::FunctionCall { ret_index, .. })) => {
                (slot + 1).checked_sub(ret_index + 1)? + call_arity(analysis, call, tail_calls + 1)?
            }
            _ => slot + 1,
        };
        Some(most.max(count))
    })
}

/// The most values the call `call` gives, `None` where that isn't known.
fn call_arity(analysis: &AnalysisResult, call: ExprId, tail_calls: usize) -> Option<usize> {
    if tail_calls > MAX_TAIL_CALLS {
        return None;
    }
    let Expr::FunctionCall { func: callee, .. } = analysis.expr(call) else { return None };
    let resolution = analysis.ir.call_resolutions.get(&call);
    let func_idx = resolution.map(|r| r.func_idx).or_else(|| resolve_callee(analysis, *callee))?;
    std::iter::once(return_arity(analysis, func_idx, resolution, tail_calls))
        .chain(other_callees(analysis, call, func_idx).into_iter().map(|f| return_arity(analysis, f, None, tail_calls)))
        .chain(other_inline_callees(analysis, call).into_iter().map(|s| shape_return_arity(&s)))
        .try_fold(0, |most, arity| Some(most.max(arity?)))
}

/// Compute the return arity of a function at a call site, whose resolution is
/// `call_resolution` where the call resolved to that function.
/// Returns `None` when the arity is unknown or unbounded (vararg return).
fn return_arity(
    analysis: &AnalysisResult,
    func_idx: FunctionIndex,
    call_resolution: Option<&CallResolution>,
    tail_calls: usize,
) -> Option<usize> {
    let func = analysis.func(func_idx);
    // Vararg return: no upper bound
    if func.has_vararg_return {
        return None;
    }

    // Another definition of the function, which the index has no signature of, may
    // return more; so may the call its body's `return` ends in.
    if func.open_returns || analysis.ir.ext.redefined_funcs.contains(&func_idx) {
        return None;
    }

    // Any non-return-only overload with vararg tail: no upper bound
    if func.overloads.iter().any(|o| !o.is_return_only && o.has_vararg_tail) {
        return None;
    }

    // Handle returns<F> projections: resolve F from generic subs
    if !func.return_projections.is_empty() {
        return return_arity_with_projection(analysis, func, call_resolution?, tail_calls);
    }

    // Annotated returns — take the max of primary annotations and overloads.
    // This is conservative: if any overload returns more values, we allow
    // that many variables. We could instead warn per-overload, but that
    // requires call-site overload selection which isn't available here.
    if !func.return_annotations.is_empty() {
        // Cross-file counterpart of the dynamic-trailing case below. A *deferred*
        // function (no authored `@return`) has its `return_annotations` filled by
        // the body-harvest overlay (`deferred.rs::ensure_overlay`), not by the
        // author — so when its last harvested slot is `any`, the arity is a lower
        // bound exactly as in the same-file body path, and over-destructure is not
        // flagged. An *authored* `@return` (including `@return any`) is absent from
        // `deferred_returns`, so it stays an authoritative arity that still warns.
        // Gated on no non-return-only overloads so the arity is purely
        // annotation-derived (correlated synthesis emits return-only overloads).
        if func_idx.is_external()
            && analysis.ir.ext.deferred_returns.contains(&func_idx)
            && !func.overloads.iter().any(|o| !o.is_return_only)
            && func.return_annotations.last().is_some_and(is_dynamic_return_type)
        {
            return None;
        }
        let base = func.return_annotations.len();
        let max_overload = max_non_return_only_overload_arity(func);
        return Some(base.max(max_overload));
    }

    // Overloads only (no primary return annotations)
    if func.overloads.iter().any(|o| !o.is_return_only) {
        return Some(max_non_return_only_overload_arity(func));
    }

    // Explicit void return
    if func.explicit_void_return {
        return Some(0);
    }

    // Inferred from body: the most values a `return` gives.
    if !func.rets.is_empty() {
        // A function of this file passing on what another returns isn't held to the
        // values that one gives today.
        if tail_calls == 0 && last_returned(analysis, func_idx).any(|(_, value)| {
            value.is_some_and(|v| matches!(analysis.expr(v), Expr::FunctionCall { .. } | Expr::VarArgs(..)))
        }) {
            return None;
        }
        let count = returned_values(analysis, func_idx, tail_calls)?;
        // Dynamic trailing return: when the last returned value resolves to
        // `any` — e.g. a position pulled from a dynamically-built `table<K,V>`
        // (`return id, t[15], t[17] or 0`), or any other value the inference
        // can't pin to a concrete type — the literal value count is only a
        // *lower* bound on what the function effectively yields, so a caller may
        // legitimately destructure more variables than there are syntactic slots.
        // Treat the arity as unbounded here rather than flag `unbalanced-assignments`.
        // Confidently-typed trailing returns (literals, classes, primitives) keep the
        // warning. Scoped to body inference (no `@return`): an explicit annotation —
        // including `@return any` — is an authoritative contract and still warns.
        let last_slot_dynamic = count.checked_sub(1)
            .and_then(|slot| crate::analysis::queries::return_type_at_slot(&analysis.ir, &func.rets, slot))
            .is_some_and(|t| is_dynamic_return_type(&t));
        return (!last_slot_dynamic).then_some(count);
    }

    // Body was analyzed (same-file) and falls through with no return statements:
    // the function genuinely returns 0 values.
    if func.implicit_nil_return {
        return Some(0);
    }

    // Unknown
    None
}

/// Compute return arity when the function uses `returns<F>` projections.
///
/// Currently resolves only the first `Return` projection found. Functions
/// with multiple independent projections are rare; if needed, this could
/// be extended to combine arity from all projections.
fn return_arity_with_projection(
    analysis: &AnalysisResult,
    func: &Function,
    call_resolution: &CallResolution,
    tail_calls: usize,
) -> Option<usize> {
    // Use projected_f_idx if available (set during call resolution)
    let f_idx = call_resolution.projected_f_idx.or_else(|| {
        // Try to resolve F from generic_subs (uses the first Return projection)
        func.return_projections.values().find_map(|proj| {
            if let crate::types::ProjectionKind::Return(name, _) = proj {
                call_resolution.generic_subs.iter().find_map(|(gname, vt, _)| {
                    if gname == name
                        && let ValueType::Function(Some(f)) = vt
                    {
                        Some(*f)
                    } else {
                        None
                    }
                })
            } else {
                None
            }
        })
    })?;

    let f = analysis.func(f_idx);
    if f.has_vararg_return || f.open_returns || analysis.ir.ext.redefined_funcs.contains(&f_idx) {
        return None;
    }

    // When the last `returns<F>` projection is at or beyond the last return
    // annotation, higher return slots expand into F's returns.  This covers
    // both the common single-annotation pattern (`@return returns<F>`) and
    // mixed patterns like pcall (`@return boolean`, `@return returns<F>`).
    let last_proj = func.return_projections.keys().max().copied().unwrap_or(0);
    let expansion_possible = last_proj + 1 >= func.return_annotations.len();

    if expansion_possible {
        // Effective arity = slots before projection + F's return arity
        let f_arity = if !f.return_annotations.is_empty() {
            f.return_annotations.len()
        } else if !f.rets.is_empty() {
            returned_values(analysis, f_idx, tail_calls + 1)?
        } else {
            return None;
        };
        // e.g. pcall: last_proj=1 (the `returns<F>` slot) + f_arity=3
        // → 4 total (boolean, ret1, ret2, ret3)
        return Some(last_proj + f_arity);
    }

    // Multiple return annotations where expansion isn't possible:
    // projections substitute types but don't add extra slots.
    Some(func.return_annotations.len())
}

/// Whether a body-inferred return slot's type is "dynamic" — `any` (possibly
/// nil-unioned). `any` is the manifestation of a value the inference couldn't
/// pin to a concrete type: a dynamically-keyed `table<K,V>` access, an
/// untyped-receiver field, etc. A dynamic *trailing* slot makes the syntactic
/// value count a lower bound rather than an exact arity, so the over-destructure
/// check backs off. (`make_union` collapses `any | T` to `any` for any non-nil
/// `T`, so in practice this is `Any` or `any?`; the recursion just keeps the
/// predicate honest for any union shape.)
fn is_dynamic_return_type(t: &ValueType) -> bool {
    match t {
        ValueType::Any => true,
        ValueType::Union(members) => members.iter().any(is_dynamic_return_type),
        _ => false,
    }
}

/// Max return count across non-return-only overloads (0 if none).
fn max_non_return_only_overload_arity(func: &Function) -> usize {
    func.overloads
        .iter()
        .filter(|o| !o.is_return_only && !o.has_vararg_tail)
        .map(|o| o.returns.len())
        .max()
        .unwrap_or(0)
}

fn format_message(func_name: Option<&str>, arity: usize, vars: usize) -> String {
    let ret_word = if arity == 1 { "value" } else { "values" };
    let var_word = if vars == 1 { "variable" } else { "variables" };
    if let Some(name) = func_name {
        format!("{name}() returns {arity} {ret_word} but assigned to {vars} {var_word}")
    } else {
        format!("function returns {arity} {ret_word} but assigned to {vars} {var_word}")
    }
}

/// Try to extract a human-readable function name from the callee expression.
fn find_call_name(analysis: &AnalysisResult, expr_id: ExprId) -> Option<String> {
    if let Expr::FunctionCall { func: callee, .. } = analysis.expr(expr_id) {
        match analysis.expr(*callee) {
            Expr::SymbolRef(sym_idx, _) => {
                if let SymbolIdentifier::Name(n) = &analysis.sym(*sym_idx).id {
                    return Some(n.clone());
                }
            }
            Expr::FieldAccess { field, .. } => {
                return Some(field.clone());
            }
            _ => {}
        }
    }
    None
}
