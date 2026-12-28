use crate::analysis::AnalysisResult;
use crate::types::{Expr, ExprId, SymbolIdentifier, ValueType};
use super::{unwrap_to_inner_expr, DiagnosticPass, WowDiagnostic};

pub struct CannotCall;

fn is_any_callee(ty: &ValueType) -> bool {
    match ty {
        ValueType::Any => true,
        ValueType::Union(types) => types.iter().any(is_any_callee),
        ValueType::OpaqueAlias(_, inner) | ValueType::Secret(inner) | ValueType::CaseInsensitive(inner) => is_any_callee(inner),
        _ => false,
    }
}

fn is_callable(ty: &ValueType, analysis: &AnalysisResult) -> bool {
    match ty {
        ValueType::Function(_) => true,
        ValueType::Any | ValueType::TypeVariable(_) => true,
        ValueType::FunctionSig(_) | ValueType::TableShape(_) => ty.inline_call().is_some(),
        ValueType::Table(Some(table_idx)) => {
            is_table_callable(*table_idx, analysis)
        }
        ValueType::Table(None) => false, // bare `table` — not callable
        // One gets its metatable where it can't be seen: `getmetatable(newproxy(true))`.
        ValueType::Userdata => true,
        ValueType::Union(types) | ValueType::Intersection(types) => {
            types.iter().any(|t| is_callable(t, analysis))
        }
        ValueType::OpaqueAlias(_, inner) | ValueType::Secret(inner) | ValueType::CaseInsensitive(inner) => is_callable(inner, analysis),
        _ => false,
    }
}

fn is_table_callable(table_idx: crate::types::TableIndex, analysis: &AnalysisResult) -> bool {
    let table = analysis.table(table_idx);
    if table.call_func.is_some() || analysis.resolve_constructor_func(table_idx).is_some() {
        return true;
    }
    // Check raw metatable for __call
    if table.metatable.is_some_and(|mt| analysis.table(mt).fields.contains_key("__call")) {
        return true;
    }
    let ir = &analysis.ir;
    if ir.call_field(table_idx).is_some()
        || ir.metatable_calls.contains_key(&ir.called_as(table_idx))
        || ir.workspace_table(table_idx).is_some_and(|t| matches!(ir.workspace_table_calls.get(&t), Some(Some(_))))
    {
        return true;
    }
    // For external tables, check the local class overlay which may have call_func
    // set from setmetatable() resolution during per-file analysis.
    if table_idx.is_external()
        && let Some(class_name) = &table.class_name
        && let Some(&local_idx) = analysis.ir.classes.get(class_name.as_str())
        && local_idx != table_idx
    {
        return is_table_callable(local_idx, analysis);
    }
    false
}

/// Whether `callee` is the `self` of a method of a plain table. The method takes
/// whatever it is called with (`filters.first(isReady, 1)`), and calling that says it
/// isn't the table it is defined on.
fn is_plain_receiver(analysis: &AnalysisResult, callee: ExprId, ty: &ValueType) -> bool {
    let Expr::SymbolRef(sym, _) = *analysis.expr(unwrap_to_inner_expr(&analysis.ir, callee)) else { return false };
    matches!(ty, ValueType::Table(Some(table)) if analysis.table(*table).class_name.is_none())
        && matches!(&analysis.sym(sym).id, SymbolIdentifier::Name(name) if name == "self")
        && analysis.local_functions().any(|(_, func)| func.args.first() == Some(&sym))
}

impl DiagnosticPass for CannotCall {
    fn run(&self, analysis: &AnalysisResult, _tree: &crate::syntax::tree::SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        for (_, expr) in analysis.local_exprs() {
            let Expr::FunctionCall { func: callee, ret_index, call_range, .. } = expr else { continue };
            if *ret_index != 0 { continue; }
            let Some(callee_type) = analysis.resolve_expr_type(*callee) else { continue };
            if is_any_callee(&callee_type) {
                let (start, end) = match analysis.expr(*callee) {
                    Expr::FieldAccess { field_range: Some(range), .. } => *range,
                    _ => *call_range,
                };
                let message = match super::secret_values::operand_name(analysis, *callee) {
                    Some((_, name)) => format!("`{name}` has type `any` and may not be callable. Check `type({name}) == \"function\"` before calling it"),
                    None => "A value of type `any` may not be callable. Check its type before calling it".to_string(),
                };
                super::CALL_ANY.emit(diags, message, start as usize, end as usize);
                continue;
            }
            if is_callable(&callee_type, analysis) { continue; }
            // A field the code only clears (`self.OnReady = nil` after its one call) says
            // nothing of what it holds until then, which something out of sight sets.
            if callee_type == ValueType::Nil && matches!(analysis.expr(unwrap_to_inner_expr(&analysis.ir, *callee)), Expr::FieldAccess { .. }) {
                continue;
            }
            if is_plain_receiver(analysis, *callee, &callee_type) { continue; }
            let type_str = analysis.format_type_depth(&callee_type, 1);
            super::CANNOT_CALL.emit(
                diags,
                format!("cannot call a value of type '{type_str}'"),
                call_range.0 as usize,
                call_range.1 as usize,
            );
        }
    }
}
