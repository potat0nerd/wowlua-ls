use crate::analysis::AnalysisResult;
use crate::syntax::tree::SyntaxTree;
use crate::types::{Expr, ExprId, ValueType};
use super::call_sites::{CallSite, call_sites, known_functions, string_literal, value_count};
use super::lua_strings::{check_pattern, check_replacement, is_plain, parse_format, unescape};
use super::{DiagnosticPass, WowDiagnostic, unwrap_to_inner_expr};

/// `invalid-format` and `invalid-pattern`: literal formats and patterns passed
/// to the `string` functions that the game rejects, or that don't fit the other
/// arguments.
pub struct StringArguments;

impl DiagnosticPass for StringArguments {
    fn run(&self, analysis: &AnalysisResult, _tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        let known = known_functions(analysis);
        if known.is_empty() { return; }
        for call in call_sites(analysis) {
            match known.get(&call.func).copied() {
                Some("format") => check_format(analysis, &call, diags),
                Some(name @ ("find" | "match" | "gmatch" | "gsub")) => check_pattern_call(analysis, &call, name, diags),
                _ => {}
            }
        }
    }
}

fn check_format(analysis: &AnalysisResult, call: &CallSite<'_>, diags: &mut Vec<WowDiagnostic>) {
    let all = call.with_receiver(analysis);
    let Some((&(format, format_range), values)) = all.split_first() else { return };
    let Some(text) = string_literal(analysis, format) else { return };
    let mut emit = |message: String, (start, end): (u32, u32)| {
        super::INVALID_FORMAT.emit(diags, message, start as usize, end as usize);
    };
    let conversions = match parse_format(&unescape(text)) {
        Ok(conversions) => conversions,
        Err(problem) => return emit(format!("invalid format: {problem}"), format_range),
    };
    // The last argument may stand for several values, or none.
    let count = values.last().map_or(Some(0), |&(last, _)| value_count(analysis, last).map(|n| values.len() - 1 + n));
    let needed = conversions.iter().map(|c| c.argument + 1).max().unwrap_or(0);
    if let Some(count) = count && needed > count {
        emit(format!("format needs {needed} value{}, but gets {count}", if needed == 1 { "" } else { "s" }), format_range);
    }
    if needed < values.len() {
        emit("format doesn't use this argument".to_string(), values[needed].1);
    }
    for conversion in &conversions {
        let Some(&(value, range)) = values.get(conversion.argument) else { continue };
        let Some(ty) = analysis.resolve_expr_type(value) else { continue };
        let wants_string = matches!(conversion.kind, 's' | 'q');
        if !fits(&ty, wants_string, string_literal(analysis, value)) {
            emit(
                format!(
                    "'%{}' takes a {}, got `{}`",
                    conversion.kind, if wants_string { "string or number" } else { "number" }, analysis.format_type_depth(&ty, 1),
                ),
                range,
            );
        }
    }
}

/// Whether `%s` (`wants_string`) or a number conversion takes every value of `ty`.
/// `%d` prints 0 for text that isn't a number, and `literal` is that text if known.
fn fits(ty: &ValueType, wants_string: bool, literal: Option<&str>) -> bool {
    match ty {
        ValueType::Any | ValueType::TypeVariable(_) | ValueType::Number | ValueType::NumberLiteral(_) | ValueType::Intersection(_) => true,
        ValueType::String(value) => {
            wants_string || value.as_deref().or(literal).is_some_and(|text| text.trim().parse::<f64>().is_ok())
        }
        ValueType::KeyOf(_) => wants_string,
        ValueType::Union(members) => {
            // A union that has a fitting type is only wrong for certain when it
            // allows nil: `date()` is `string|osdate`, going by its format.
            let fitting = members.iter().any(|m| fits(m, wants_string, literal));
            fitting && (members.contains(&ValueType::Any) || !members.contains(&ValueType::Nil))
        }
        ValueType::OpaqueAlias(_, inner) | ValueType::Secret(inner) | ValueType::CaseInsensitive(inner) => fits(inner, wants_string, literal),
        _ => false,
    }
}

fn check_pattern_call(analysis: &AnalysisResult, call: &CallSite<'_>, name: &str, diags: &mut Vec<WowDiagnostic>) {
    let all = call.with_receiver(analysis);
    let Some(&(pattern, pattern_range)) = all.get(1) else { return };
    let Some(text) = string_literal(analysis, pattern) else { return };
    let text = unescape(text);
    if name == "find" && (is_plain(&text) || all.get(3).is_some_and(|&(plain, _)| !is_falsy_literal(analysis, plain))) {
        return;
    }
    let mut emit = |message: String, (start, end): (u32, u32)| {
        super::INVALID_PATTERN.emit(diags, message, start as usize, end as usize);
    };
    let captures = match check_pattern(&text) {
        Ok(captures) => captures,
        Err(problem) => return emit(format!("invalid pattern: {problem}"), pattern_range),
    };
    if name == "gsub"
        && let Some(&(replacement, range)) = all.get(2)
        && let Some(text) = string_literal(analysis, replacement)
        && let Err(problem) = check_replacement(&unescape(text), captures)
    {
        emit(format!("invalid replacement: {problem}"), range);
    }
}

fn is_falsy_literal(analysis: &AnalysisResult, expr: ExprId) -> bool {
    matches!(
        analysis.expr(unwrap_to_inner_expr(&analysis.ir, expr)),
        Expr::Literal(ValueType::Nil | ValueType::Boolean(Some(false)))
    )
}
