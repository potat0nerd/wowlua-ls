use super::{DiagnosticPass, WowDiagnostic, is_expr_truthiness_uncertain};
use super::secret_values::skip_trivia;
use crate::analysis::{AnalysisResult, BinaryOpSite};
use crate::ast::Operator;
use crate::collections::{HashMap, HashSet};
use crate::syntax::stack::ensure_sufficient_stack;
use crate::syntax::tree::SyntaxTree;
use crate::types::{Expr, ExprId, ValueType};

/// Flags an `if`/`elseif`/`while`/`repeat...until` condition that relies on
/// Lua's truthiness instead of being a `boolean`: `if x then` where
/// `if x ~= nil then` is meant. Every operand the condition tests through
/// `and`, `or` and `not` is checked on its own.
pub struct NonBooleanCondition;

impl DiagnosticPass for NonBooleanCondition {
    fn run(&self, analysis: &AnalysisResult, tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        // Double negation explicitly tests truthiness even in a return or assignment.
        // Visit outer negations first so each operand gets one report.
        let coercions = analysis.ir.unary_op_sites.iter().rev().filter(|&&(id, _, _)| {
            let Expr::UnaryOp { op: Operator::Not, mut operand } = *analysis.expr(id) else { return false };
            while let Expr::Grouped(inner) = *analysis.expr(operand) { operand = inner; }
            matches!(analysis.expr(operand), Expr::UnaryOp { op: Operator::Not, .. })
        });

        let logical_sites = analysis.ir.binary_op_sites.iter()
            .filter(|site| matches!(analysis.expr(site.expr_id), Expr::BinaryOp { op: Operator::And | Operator::Or, .. }))
            .map(|site| (site.expr_id, site))
            .collect();
        let mut checker = Checker { analysis, tree, logical_sites, checked_ops: HashSet::default(), diags };
        for site in &analysis.ir.condition_sites {
            checker.check(site.expr_id, (site.start, site.end), false);
        }
        // Lua uses "x and true or false" (or the dual form) to convert
        // arbitrary values to booleans. Ordinary value fallbacks stay legal.
        for site in analysis.ir.binary_op_sites.iter().rev() {
            if is_boolean_conversion(analysis, site.expr_id) {
                checker.check(site.expr_id, (site.expr_start, site.expr_end), false);
            }
        }
        for &(expr, start, end) in coercions {
            checker.check(expr, (start, end), false);
        }
    }
}

fn is_boolean_conversion(analysis: &AnalysisResult, id: ExprId) -> bool {
    let ungroup = |mut id| {
        while let Expr::Grouped(inner) = *analysis.expr(id) { id = inner; }
        id
    };
    let Expr::BinaryOp { op, lhs, rhs } = *analysis.expr(id) else { return false };
    let (inner, fallback) = match op {
        Operator::Or => (Operator::And, false),
        Operator::And => (Operator::Or, true),
        _ => return false,
    };
    let literal = |id, value| matches!(analysis.expr(ungroup(id)), Expr::Literal(ValueType::Boolean(Some(v))) if *v == value);
    literal(rhs, fallback) && matches!(*analysis.expr(ungroup(lhs)),
        Expr::BinaryOp { op, rhs, .. } if op == inner && literal(rhs, !fallback))
}

struct Checker<'a> {
    analysis: &'a AnalysisResult,
    tree: &'a SyntaxTree,
    checked_ops: HashSet<ExprId>,
    /// The source ranges of the file's `and`/`or` expressions.
    logical_sites: HashMap<ExprId, &'a BinaryOpSite>,
    diags: &'a mut Vec<WowDiagnostic>,
}

impl Checker<'_> {
    /// Check the value `expr` tests. `range` covers it in the source, and
    /// `negated` is whether an odd number of `not`s apply to it.
    fn check(&mut self, expr: ExprId, range: (u32, u32), negated: bool) {
        match *self.analysis.expr(expr) {
            Expr::Grouped(inner) => {
                let range = self.inside_parens(range);
                ensure_sufficient_stack(|| self.check(inner, range, negated));
            }
            Expr::UnaryOp { op: Operator::Not, operand } => {
                if !self.checked_ops.insert(expr) { return; }
                let range = self.after_not(range);
                ensure_sufficient_stack(|| self.check(operand, range, !negated));
            }
            Expr::BinaryOp { op: Operator::And | Operator::Or, lhs, rhs } => {
                if !self.checked_ops.insert(expr) { return; }
                let (left, right) = match self.logical_sites.get(&expr) {
                    Some(site) => (
                        (site.expr_start, site.op_start),
                        (skip_trivia(self.tree, site.op_end), site.expr_end),
                    ),
                    None => (range, range),
                };
                // A surrounding 'not' belongs to the whole logical expression.
                // Replacing either operand must preserve its own truth value.
                ensure_sufficient_stack(|| self.check(lhs, left, false));
                ensure_sufficient_stack(|| self.check(rhs, right, false));
            }
            // A comparison is a boolean whatever its operands are, also where
            // their types (and so its own) couldn't be resolved.
            Expr::BinaryOp { op, .. } if op.is_comparison() => {}
            // An undefined global, or code that didn't parse. The syntax error
            // is the report for the latter.
            Expr::Unknown if !self.tree.errors.is_empty() => {}
            _ => self.check_value(expr, range, negated),
        }
    }

    fn check_value(&mut self, expr: ExprId, (start, end): (u32, u32), negated: bool) {
        let ty = self.analysis.resolve_expr_type(expr);
        let mut kinds = Kinds::default();
        match &ty {
            Some(ty) => kinds.add(ty),
            None => kinds.unknown = true,
        }
        if kinds.is_boolean() { return; }
        // A table lookup, say, can be nil though its declared type isn't.
        kinds.nil = kinds.nil || is_expr_truthiness_uncertain(self.analysis, expr);

        let source = self.tree.source();
        let text = source[start as usize..end as usize].trim_end();
        let end = start as usize + text.len();
        let advice = if matches!(ty, Some(ValueType::Any)) && text.len() <= 40 && !text.contains('\n') {
            let op = if negated { "==" } else { "~=" };
            format!("use `{text} {op} nil` for a nil check (false is non-nil)")
        } else {
            kinds.advice(text, negated)
        };
        let shown = ty.map_or_else(|| "unknown".to_string(), |ty| self.analysis.format_type_depth(&ty, 1));
        super::NON_BOOLEAN_CONDITION.emit(
            self.diags,
            format!("condition is `{shown}`, not `boolean`; {advice}"),
            start as usize,
            end,
        );
    }

    /// The operand's range in a `not` expression's.
    fn after_not(&self, (start, end): (u32, u32)) -> (u32, u32) {
        if self.tree.source()[start as usize..end as usize].starts_with("not") {
            (skip_trivia(self.tree, start + 3), end)
        } else {
            (start, end)
        }
    }

    /// The range between the parentheses of a parenthesized expression's.
    fn inside_parens(&self, (start, end): (u32, u32)) -> (u32, u32) {
        let text = self.tree.source()[start as usize..end as usize].trim_end();
        if text.len() >= 2 && text.starts_with('(') && text.ends_with(')') {
            (skip_trivia(self.tree, start + 1), start + text.len() as u32 - 1)
        } else {
            (start, end)
        }
    }
}

/// The kinds of value a type allows, as a truth test tells them apart.
#[derive(Default)]
struct Kinds {
    nil: bool,
    boolean: bool,
    /// Any other value, which Lua always takes as true.
    other: bool,
    /// `any`, a type parameter, or a type that couldn't be resolved.
    unknown: bool,
}

impl Kinds {
    fn add(&mut self, ty: &ValueType) {
        match ty {
            ValueType::Nil => self.nil = true,
            ValueType::Boolean(_) => self.boolean = true,
            ValueType::Any | ValueType::TypeVariable(_) => self.unknown = true,
            ValueType::Union(members) => members.iter().for_each(|m| self.add(m)),
            ValueType::OpaqueAlias(_, inner) | ValueType::Secret(inner) | ValueType::CaseInsensitive(inner) => self.add(inner),
            _ => self.other = true,
        }
    }

    fn is_boolean(&self) -> bool {
        self.boolean && !self.nil && !self.other && !self.unknown
    }

    /// What to write instead of testing `text`, with the same meaning where
    /// one comparison has it.
    fn advice(&self, text: &str, negated: bool) -> String {
        let (op, value) = match (self.unknown, self.nil, self.boolean, self.other) {
            (false, true, false, _) => (if negated { "==" } else { "~=" }, "nil"),
            (false, true, true, false) => (if negated { "~=" } else { "==" }, "true"),
            (false, false, true, true) => (if negated { "==" } else { "~=" }, "false"),
            (false, false, false, _) => return "it is always true".to_string(),
            _ => return "compare it with the value you mean, such as `nil` or `false`".to_string(),
        };
        // Long or multi-line source would drown the advice.
        let text = if text.len() > 40 || text.contains('\n') { "…" } else { text };
        format!("use `{text} {op} {value}`")
    }
}
