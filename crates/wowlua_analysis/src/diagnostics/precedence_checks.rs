use crate::analysis::AnalysisResult;
use crate::ast::{AstNode, BinaryExpression, Expression, Operator};
use crate::syntax::SyntaxNode;
use super::{DiagnosticPass, WowDiagnostic};

/// `ambiguity-1`: `a + b or 0`, which parses differently from how it reads.
pub struct PrecedenceChecks;

impl DiagnosticPass for PrecedenceChecks {
    fn visit_node(&self, node: SyntaxNode<'_>, _analysis: &AnalysisResult, diags: &mut Vec<WowDiagnostic>) {
        check_or_default(node, diags);
    }
}

fn is_literal(expr: &Expression<'_>) -> bool {
    matches!(expr, Expression::Literal(_))
}

/// `c and x`, which makes the `or` after it an if-else: `c and x or "n" .. y` reads
/// as it parses.
fn is_and(expr: &Expression<'_>) -> bool {
    matches!(expr, Expression::BinaryExpression(binary) if binary.kind() == Operator::And)
}

/// The operands of `expr` when it's arithmetic or a concatenation.
fn arithmetic<'a>(expr: &Expression<'a>) -> Option<(Expression<'a>, Expression<'a>)> {
    let Expression::BinaryExpression(binary) = expr else { return None };
    let is_arithmetic = matches!(binary.kind(),
        Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide
        | Operator::Modulo | Operator::Hat | Operator::Concatenate);
    let [left, right] = <[Expression<'a>; 2]>::try_from(binary.get_terms()).ok()?;
    is_arithmetic.then_some((left, right))
}

/// `a + b or 0`, meant as `a + (b or 0)`: arithmetic never gives a falsy value,
/// so the default is never used.
fn check_or_default(node: SyntaxNode<'_>, diags: &mut Vec<WowDiagnostic>) {
    let Some(binary) = BinaryExpression::cast(node).filter(|b| b.kind() == Operator::Or) else { return };
    let Ok([left, right]) = <[Expression<'_>; 2]>::try_from(binary.get_terms()) else { return };
    let text = |expr: &Expression<'_>| expr.syntax().text().to_string().trim().to_string();
    let meant = if let Some((_, operand)) = arithmetic(&left)
        && is_literal(&right) && !is_literal(&operand)
    {
        format!("({} or {})", text(&operand), text(&right))
    } else if let Some((operand, _)) = arithmetic(&right)
        && is_literal(&operand) && arithmetic(&left).is_none() && !is_and(&left)
    {
        format!("({} or {})", text(&left), text(&operand))
    } else {
        return;
    };
    let range = node.text_range();
    super::AMBIGUITY.emit(
        diags,
        format!("arithmetic binds tighter than 'or', so it's done first; did you mean '{meant}'?"),
        u32::from(range.start()) as usize,
        u32::from(range.start()) as usize + node.text().to_string().trim_end().len(),
    );
}
