//! Calls and well-known functions, as the checks of their arguments need them.

use crate::analysis::AnalysisResult;
use crate::collections::HashMap;
use crate::types::{Expr, ExprId, FunctionIndex, SymbolIdentifier, ValueType};
use super::unwrap_to_inner_expr;

/// Functions with checks of their own, by the name they're known under here and
/// the paths they're reachable as.
const KNOWN: &[(&str, &[&str])] = &[
    ("format", &["string.format", "format"]),
    ("find", &["string.find", "strfind"]),
    ("match", &["string.match", "strmatch"]),
    ("gmatch", &["string.gmatch", "gmatch"]),
    ("gsub", &["string.gsub", "gsub"]),
    ("insert", &["table.insert", "tinsert"]),
    ("ipairs", &["ipairs"]),
    ("tonumber", &["tonumber"]),
    ("pcall", &["pcall"]),
    ("xpcall", &["xpcall"]),
    ("assert", &["assert"]),
];

/// The functions of [`KNOWN`] the API stubs define. A call through a local
/// (`local format = string.format`) resolves to the same function.
pub(super) fn known_functions(analysis: &AnalysisResult) -> HashMap<FunctionIndex, &'static str> {
    let global = |name: &str| {
        let sym = *analysis.ir.ext.scope0_symbols.get(&SymbolIdentifier::Name(name.to_string()))?;
        let version = analysis.sym(sym).versions.first()?;
        version.resolved_type.clone().or_else(|| analysis.resolve_expr_type(version.type_source?))
    };
    let mut functions = HashMap::default();
    for (name, paths) in KNOWN {
        for path in *paths {
            let found = match path.split_once('.') {
                None => global(path),
                Some((table, field)) => match global(table) {
                    Some(ValueType::Table(Some(table))) => {
                        analysis.get_field(table, field).and_then(|f| analysis.resolve_expr_type(f.expr))
                    }
                    _ => None,
                },
            };
            if let Some(ValueType::Function(Some(func))) = found {
                functions.insert(func, *name);
            }
        }
    }
    functions
}

/// A call in the file's own code.
pub(super) struct CallSite<'a> {
    pub func: FunctionIndex,
    /// The callee, `x.y` or `x:y`.
    pub callee: ExprId,
    pub args: &'a [ExprId],
    pub arg_ranges: &'a [(u32, u32)],
    pub range: (u32, u32),
    pub is_method: bool,
    pub discarded: bool,
}

impl CallSite<'_> {
    /// The arguments with a method call's receiver first, and their ranges
    /// (the receiver's is the call's).
    pub fn with_receiver(&self, analysis: &AnalysisResult) -> Vec<(ExprId, (u32, u32))> {
        let mut all: Vec<_> = self.args.iter().copied().zip(self.arg_ranges.iter().copied()).collect();
        if self.is_method
            && let Expr::FieldAccess { table, .. } = analysis.expr(unwrap_to_inner_expr(&analysis.ir, self.callee))
        {
            all.insert(0, (*table, self.range));
        }
        all
    }
}

/// Every call whose function is known, once each.
pub(super) fn call_sites(analysis: &AnalysisResult) -> impl Iterator<Item = CallSite<'_>> {
    let mut seen = crate::collections::HashSet::default();
    analysis.local_exprs().filter_map(move |(_, expr)| {
        let Expr::FunctionCall { func: callee, args, arg_ranges, ret_index: 0, call_range, discarded, is_method_call } = expr else {
            return None;
        };
        // A loop's condition, for one, is lowered twice.
        if !seen.insert(*call_range) {
            return None;
        }
        let Some(ValueType::Function(Some(func))) = analysis.resolve_expr_type(*callee) else { return None };
        Some(CallSite {
            func, callee: *callee, args, arg_ranges, range: *call_range, is_method: *is_method_call, discarded: *discarded,
        })
    })
}

/// The value of `expr` when it is a string literal, without its quotes.
pub(super) fn string_literal(analysis: &AnalysisResult, expr: ExprId) -> Option<&str> {
    let expr = unwrap_to_inner_expr(&analysis.ir, expr);
    match analysis.expr(expr) {
        Expr::Literal(ValueType::String(_)) => analysis.ir.string_literals.get(&expr).map(String::as_str),
        _ => None,
    }
}

/// How many values `expr` passes on as the last argument of a call: 1 unless it
/// is a call returning several, `None` when that isn't known.
pub(super) fn value_count(analysis: &AnalysisResult, expr: ExprId) -> Option<usize> {
    match analysis.expr(expr) {
        Expr::VarArgs(..) => None,
        Expr::FunctionCall { func, .. } => {
            let Some(ValueType::Function(Some(func))) = analysis.resolve_expr_type(*func) else { return None };
            let func = analysis.func(func);
            let count = func.return_annotations.len();
            (count > 0 && !func.has_vararg_return && func.overloads.iter().all(|o| !o.is_return_only)).then_some(count)
        }
        _ => Some(1),
    }
}
