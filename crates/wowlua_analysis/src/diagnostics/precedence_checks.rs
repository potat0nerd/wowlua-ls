use crate::analysis::AnalysisResult;
use crate::analysis::lower_expression::string_content_range;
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

/// Whether `expr` is an operation the `or` after it chooses by, not a value it gives a
/// default to: `c and x or 0 + y` is an if-else, `a == b or 0 + y` a condition. The
/// values of an `or` chain have one.
fn is_condition(expr: &Expression<'_>) -> bool {
    match expr {
        Expression::BinaryExpression(binary) => binary.kind() != Operator::Or,
        Expression::UnaryExpression(_) => true,
        _ => false,
    }
}

/// Whether `literal` is a likelier default for the value before the `or` than the first
/// operand of `operator`, where it would do nothing (`"" .. x`, `0 + x`, `1 * x`), or
/// add a number to one. Any other reads as it parses: `name or "Spell " .. id`,
/// `period or 1 / 5`.
fn is_likely_default(literal: &Expression<'_>, operator: Operator) -> bool {
    let Expression::Literal(literal) = literal else { return false };
    let number = literal.get_number();
    let value = number.as_deref().and_then(|text| text.trim().parse::<f64>().ok());
    match operator {
        Operator::Concatenate => {
            number.is_some() || literal.get_string().is_some_and(|text| string_content_range(text.trim()).is_empty())
        }
        Operator::Add | Operator::Subtract => number.is_some(),
        Operator::Multiply => value == Some(0.0) || value == Some(1.0),
        _ => value == Some(0.0),
    }
}

/// The operands of `expr`, and the operator between them, when it's arithmetic or a
/// concatenation.
fn arithmetic<'a>(expr: &Expression<'a>) -> Option<(Expression<'a>, Operator, Expression<'a>)> {
    let Expression::BinaryExpression(binary) = expr else { return None };
    let is_arithmetic = matches!(binary.kind(),
        Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide
        | Operator::Modulo | Operator::Hat | Operator::Concatenate);
    let [left, right] = <[Expression<'a>; 2]>::try_from(binary.get_terms()).ok()?;
    is_arithmetic.then_some((left, binary.kind(), right))
}

/// `a + b or 0`, meant as `a + (b or 0)`: arithmetic never gives a falsy value,
/// so the default is never used. And `a or 0 + b`, meant as `(a or 0) + b`.
fn check_or_default(node: SyntaxNode<'_>, diags: &mut Vec<WowDiagnostic>) {
    let Some(binary) = BinaryExpression::cast(node).filter(|b| b.kind() == Operator::Or) else { return };
    let Ok([left, right]) = <[Expression<'_>; 2]>::try_from(binary.get_terms()) else { return };
    let text = |expr: &Expression<'_>| expr.syntax().text().to_string().trim().to_string();
    let meant = if let Some((_, _, operand)) = arithmetic(&left)
        && is_literal(&right) && !is_literal(&operand)
    {
        format!("({} or {})", text(&operand), text(&right))
    } else if let Some((operand, operator, _)) = arithmetic(&right)
        && is_likely_default(&operand, operator) && !is_condition(&left)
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
