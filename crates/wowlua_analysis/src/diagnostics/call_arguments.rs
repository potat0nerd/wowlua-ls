use crate::analysis::AnalysisResult;
use crate::annotations::AnnotationType;
use crate::collections::HashSet;
use crate::syntax::tree::SyntaxTree;
use crate::types::{Expr, ExprId, Function, SymbolIdentifier, ValueType};
use super::call_sites::{CallSite, call_sites, known_functions, string_literal};
use super::{DiagnosticPass, WowDiagnostic, unwrap_to_inner_expr};

/// Mistakes in what a call passes or does with its result: `unknown-event`,
/// `unknown-script`, `expanded-argument`, `method-without-self` and
/// `discarded-pcall`.
pub struct CallArguments;

impl DiagnosticPass for CallArguments {
    fn run(&self, analysis: &AnalysisResult, _tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        let known = known_functions(analysis);
        let scripts = script_names(analysis);
        for call in call_sites(analysis) {
            check_names(analysis, &call, &scripts, diags);
            let name = known.get(&call.func).copied();
            check_method_arguments(analysis, &call, name, diags);
            match name {
                Some(name @ ("insert" | "tonumber")) => check_expanded(analysis, &call, name, diags),
                // `xpcall` hands them to its handler.
                Some("pcall") if call.discarded => super::DISCARDED_PCALL.emit(
                    diags,
                    "errors this call catches are lost; check its result".to_string(),
                    call.range.0 as usize,
                    call.range.1 as usize,
                ),
                Some("assert") => check_assert(analysis, &call, diags),
                _ => {}
            }
        }
    }
}

/// `unnecessary-assert`: an `assert` whose condition always holds.
fn check_assert(analysis: &AnalysisResult, call: &CallSite<'_>, diags: &mut Vec<WowDiagnostic>) {
    let (Some(&condition), Some(&(start, end))) = (call.args.first(), call.arg_ranges.first()) else { return };
    let Some(ty) = super::redundant_condition::always_truthy(analysis, condition, start) else { return };
    super::UNNECESSARY_ASSERT.emit(
        diags,
        format!("this is always truthy (`{}`), so the assert never fails", analysis.format_type_depth(&ty, 1)),
        start as usize,
        end as usize,
    );
}

fn takes_self(analysis: &AnalysisResult, func: &Function) -> bool {
    func.args.first().is_some_and(|&sym| matches!(&analysis.sym(sym).id, SymbolIdentifier::Name(n) if n == "self"))
}

/// The script types (`onclick`) any widget has, in lower case: the game ignores
/// their case. A widget's own list may lag behind, so they aren't told apart.
fn script_names(analysis: &AnalysisResult) -> HashSet<String> {
    analysis.ir.ext.alias_string_literals.iter()
        .filter(|(alias, _)| alias.starts_with("Script"))
        .flat_map(|(_, names)| names.iter().map(|name| name.to_ascii_lowercase()))
        .collect()
}

/// Events the game has that its documentation, and so the stubs, lack.
const UNDOCUMENTED_EVENTS: &[&str] = &["PLAYER_SWING_RANGE_UPDATE", "SCRIPT_ERROR"];

/// Literal event and script names the game doesn't know, going by the type of
/// the parameter they're passed to.
fn check_names(analysis: &AnalysisResult, call: &CallSite<'_>, scripts: &HashSet<String>, diags: &mut Vec<WowDiagnostic>) {
    let func = analysis.func(call.func);
    let offset = usize::from(call.is_method && takes_self(analysis, func));
    for (i, (&arg, &(start, end))) in call.args.iter().zip(call.arg_ranges).enumerate() {
        let Some(AnnotationType::Simple(ty)) = func.param_annotations.get(i + offset) else { continue };
        // `@generic E: FrameEvent` with `@param event E`.
        let ty = func.generic_constraints_raw.iter()
            .find_map(|(name, constraint)| constraint.as_deref().filter(|_| name == ty))
            .unwrap_or(ty);
        let Some(name) = string_literal(analysis, arg) else { continue };
        if ty == "FrameEvent" {
            // Callback registries take names of their own, too.
            let registers = matches!(analysis.expr(unwrap_to_inner_expr(&analysis.ir, call.callee)), Expr::FieldAccess { field, .. }
                if (field.starts_with("Register") || field.starts_with("Unregister")) && field.contains("Event"));
            if !registers || UNDOCUMENTED_EVENTS.contains(&name.to_ascii_uppercase().as_str()) { continue; }
            let Some(events) = analysis.ir.ext.event_types.get(ty).filter(|events| !events.is_empty()) else { continue };
            // The game ignores case here too.
            if !events.contains_key(name) && !events.contains_key(&name.to_ascii_uppercase()) {
                super::UNKNOWN_EVENT.emit(diags, format!("unknown event '{name}'"), start as usize, end as usize);
            }
        } else if ty.starts_with("Script") && !scripts.is_empty() && !scripts.contains(&name.to_ascii_lowercase())
            && analysis.ir.ext.alias_string_literals.contains_key(ty)
        {
            super::UNKNOWN_SCRIPT.emit(diags, format!("unknown script type '{name}'"), start as usize, end as usize);
        }
    }
}

/// `table.insert(t, f())` and `tonumber(f())` with an `f` returning several
/// values: the second is taken as another argument.
fn check_expanded(analysis: &AnalysisResult, call: &CallSite<'_>, name: &str, diags: &mut Vec<WowDiagnostic>) {
    let Some((&last, &(start, end))) = call.args.last().zip(call.arg_ranges.last()) else { return };
    let Expr::FunctionCall { func, .. } = analysis.expr(last) else { return };
    let Some(ValueType::Function(Some(func))) = analysis.resolve_expr_type(*func) else { return };
    let func = analysis.func(func);
    if func.return_annotations.len() < 2 { return; }
    let consequence = match (name, call.args.len()) {
        ("insert", 2) => "the first is taken as the position to insert at",
        ("insert", 3) => "which is too many arguments",
        ("tonumber", 1) => "the second is taken as the base",
        _ => return,
    };
    super::EXPANDED_ARGUMENT.emit(
        diags,
        format!("this call returns several values, and all are passed on: {consequence}; wrap it in parentheses to pass only the first"),
        start as usize,
        end as usize,
    );
}

/// A method passed as a callback that is called without its `self`:
/// `C_Timer.After(1, obj.Update)`.
fn check_method_arguments(analysis: &AnalysisResult, call: &CallSite<'_>, known: Option<&str>, diags: &mut Vec<WowDiagnostic>) {
    let func = analysis.func(call.func);
    let offset = usize::from(call.is_method && takes_self(analysis, func));
    for (i, (&arg, &(start, end))) in call.args.iter().zip(call.arg_ranges).enumerate() {
        let called_bare = match known {
            Some("pcall") => i == 0 && call.args.len() == 1,
            Some("xpcall") => i == 0 && call.args.len() == 2,
            _ => func.param_annotations.get(i + offset).is_some_and(|ty| takes_no_arguments(analysis, ty)),
        };
        if called_bare && let Some(method) = method_value(analysis, arg) {
            super::METHOD_WITHOUT_SELF.emit(
                diags,
                format!("'{method}' is a method, but it is called without its 'self'; wrap it in a function"),
                start as usize,
                end as usize,
            );
        }
    }
}

/// Whether a callback of type `ty` is called without arguments.
fn takes_no_arguments(analysis: &AnalysisResult, ty: &AnnotationType) -> bool {
    match ty {
        // An alternative that isn't a function (`FunctionContainer | fun()`) says
        // nothing about how one passed is called.
        AnnotationType::Union(members) => {
            let callbacks: Vec<bool> = members.iter().filter_map(|m| callback_takes_nothing(analysis, m)).collect();
            !callbacks.is_empty() && callbacks.into_iter().all(|nothing| nothing)
        }
        _ => callback_takes_nothing(analysis, ty) == Some(true),
    }
}

/// Whether the function type `ty` takes no arguments; `None` when it isn't one.
fn callback_takes_nothing(analysis: &AnalysisResult, ty: &AnnotationType) -> Option<bool> {
    if let AnnotationType::Fun(params, _, is_vararg) = ty {
        return Some(params.is_empty() && !is_vararg);
    }
    match analysis.resolve_annotation_type_simple(ty)? {
        ValueType::Function(Some(func)) => {
            let func = analysis.func(func);
            Some(func.args.is_empty() && func.param_annotations.is_empty() && !func.is_vararg)
        }
        ValueType::Function(None) => Some(false),
        _ => None,
    }
}

/// The name of the method `expr` reads without calling it: one declared with
/// `:`, so its first parameter is `self`.
fn method_value(analysis: &AnalysisResult, expr: ExprId) -> Option<String> {
    let expr = unwrap_to_inner_expr(&analysis.ir, expr);
    let Expr::FieldAccess { field, .. } = analysis.expr(expr) else { return None };
    let Some(ValueType::Function(Some(func))) = analysis.resolve_expr_type(expr) else { return None };
    takes_self(analysis, analysis.func(func)).then(|| field.clone())
}
