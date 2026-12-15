use crate::analysis::AnalysisResult;
use crate::annotations::AnnotationType;
use crate::syntax::tree::SyntaxTree;
use crate::types::{SymbolIndex, ValueType};
use super::{DiagnosticPass, WowDiagnostic, types_disjoint};

/// `---@cast x T` where no value of `x`'s type is a `T`. A cast to a wider or a
/// narrower type is what casts are for, so only disjoint types are reported, and
/// only of a variable whose type is declared: correcting an inferred one is fine.
pub struct CastTypeMismatch;

impl DiagnosticPass for CastTypeMismatch {
    fn run(&self, analysis: &AnalysisResult, _tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        for cast in &analysis.ir.replacing_casts {
            if !is_declared(analysis, cast.symbol) { continue; }
            let Some(actual) = analysis.resolve_expr_type(cast.value) else { continue };
            // `nil` is only what it holds so far.
            if actual == ValueType::Nil || !types_disjoint(&actual, &cast.target) { continue; }
            super::CAST_TYPE_MISMATCH.emit(
                diags,
                format!(
                    "cannot cast '{}' to '{}'",
                    analysis.format_value_type_depth(&actual, 1),
                    analysis.format_value_type_depth(&cast.target, 1),
                ),
                cast.start as usize,
                cast.end as usize,
            );
        }
    }
}

/// Whether a `@type` or `@param` gives the type of the variable.
fn is_declared(analysis: &AnalysisResult, symbol: SymbolIndex) -> bool {
    analysis.ir.symbol_type_annotations.contains_key(&symbol)
        || analysis.local_functions().any(|(_, func)| {
            let position = func.args.iter().position(|&arg| arg == symbol);
            position.and_then(|i| func.param_annotations.get(i))
                .is_some_and(|ty| *ty != AnnotationType::Simple(String::new()))
        })
}
