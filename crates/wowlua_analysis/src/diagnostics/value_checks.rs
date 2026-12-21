use crate::analysis::{AnalysisResult, NilGuard};
use crate::analysis::build_ir::trimmed_node_end;
use crate::ast::{AstNode, BinaryExpression, Block, ForCountLoop, ForInLoop, IfBranch, Operator, Statement};
use crate::collections::{HashMap, HashSet};
use crate::syntax::{SyntaxKind, SyntaxNode};
use crate::syntax::stack::ensure_sufficient_stack;
use crate::syntax::tree::SyntaxTree;
use crate::types::{Expr, ExprId, SymbolIdentifier, SymbolIndex, TableInfo, ValueType};
use super::call_sites::{call_sites, known_functions};
use super::suspicious_code::code;
use super::{DiagnosticPass, WowDiagnostic, is_dynamic_bracket_index, unwrap_to_inner_expr};

/// Checks of what an operator or a loop gets, by its type: `falsy-ternary`,
/// `map-as-list` and `unchecked-index`.
pub struct ValueChecks;

impl DiagnosticPass for ValueChecks {
    fn run(&self, analysis: &AnalysisResult, tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        check_ternaries(analysis, diags);
        check_maps(analysis, diags);
        check_indexes(analysis, tree, diags);
    }
}

// ── falsy-ternary ─────────────────────────────────────────────────────────────

/// `a and b or c` with a `b` that may be nil or false: it gives `c` although `a` holds.
fn check_ternaries(analysis: &AnalysisResult, diags: &mut Vec<WowDiagnostic>) {
    let mut tested = HashSet::default();
    for site in &analysis.ir.condition_sites {
        collect_tested(analysis, site.expr_id, &mut tested);
    }
    for &(expr, ..) in &analysis.ir.unary_op_sites {
        if let Expr::UnaryOp { op: Operator::Not, operand } = *analysis.expr(expr) {
            collect_tested(analysis, operand, &mut tested);
        }
    }
    for site in &analysis.ir.binary_op_sites {
        let Expr::BinaryOp { op: Operator::Or, lhs, rhs } = *analysis.expr(site.expr_id) else { continue };
        let Expr::BinaryOp { op: Operator::And, lhs: condition, rhs: value } = *analysis.expr(unwrap_to_inner_expr(&analysis.ir, lhs)) else {
            continue;
        };
        // Where only the truthiness matters, it's plain logic.
        if tested.contains(&site.expr_id) { continue; }
        let literal = |expr: ExprId| match analysis.expr(unwrap_to_inner_expr(&analysis.ir, expr)) {
            Expr::Literal(ty) => Some(ty.clone()),
            _ => None,
        };
        // Falling back to a falsy value instead of a falsy value is harmless.
        if matches!(literal(rhs), Some(ValueType::Nil | ValueType::Boolean(Some(false)))) { continue; }
        let message = match literal(value) {
            Some(falsy @ (ValueType::Nil | ValueType::Boolean(Some(false)))) => {
                format!("always takes the value after 'or', as `{}` is falsy", analysis.format_type_depth(&falsy, 1))
            }
            Some(_) => continue,
            None => {
                let Some(ty) = analysis.resolve_expr_type(value) else { continue };
                // A variable that is only ever nil here is set elsewhere.
                if super::is_type_permissive(&ty) || ty == ValueType::Nil { continue; }
                let (nil, falsy) = falsy_members(&ty);
                // `(a and b) or c` on booleans is logic, unless `c` is always true.
                let only_logic = matches!(ty, ValueType::Boolean(_)) && !matches!(literal(rhs), Some(ValueType::Boolean(Some(true))));
                // `info and info.name or "?"`: the fallback is for a missing name, too.
                if !falsy || only_logic || (nil && shares_symbol(analysis, condition, value)) { continue; }
                format!(
                    "the value after 'and' is `{}`; when it is falsy this gives the value after 'or' instead",
                    analysis.format_type_depth(&ty, 1),
                )
            }
        };
        super::FALSY_TERNARY.emit(diags, message, site.expr_start as usize, site.expr_end as usize);
    }
}

/// Add `expr` and the `and`/`or` operands whose truthiness decides its own.
fn collect_tested(analysis: &AnalysisResult, expr: ExprId, out: &mut HashSet<ExprId>) {
    let expr = unwrap_to_inner_expr(&analysis.ir, expr);
    if let Expr::BinaryOp { op: Operator::And | Operator::Or, lhs, rhs } = *analysis.expr(expr) && out.insert(expr) {
        ensure_sufficient_stack(|| collect_tested(analysis, lhs, out));
        ensure_sufficient_stack(|| collect_tested(analysis, rhs, out));
    }
}

/// Whether `ty` allows nil, and whether it allows any falsy value.
fn falsy_members(ty: &ValueType) -> (bool, bool) {
    match ty {
        ValueType::Nil => (true, true),
        ValueType::Boolean(value) => (false, *value != Some(true)),
        ValueType::Union(members) => members.iter().map(falsy_members).fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1)),
        ValueType::OpaqueAlias(_, inner) | ValueType::Secret(inner) => falsy_members(inner),
        _ => (false, false),
    }
}

fn shares_symbol(analysis: &AnalysisResult, a: ExprId, b: ExprId) -> bool {
    let (mut in_a, mut in_b) = (HashSet::default(), HashSet::default());
    collect_symbols(analysis, a, &mut in_a);
    collect_symbols(analysis, b, &mut in_b);
    !in_a.is_disjoint(&in_b)
}

fn collect_symbols(analysis: &AnalysisResult, expr: ExprId, out: &mut HashSet<SymbolIndex>) {
    let mut add = |expr: ExprId| ensure_sufficient_stack(|| collect_symbols(analysis, expr, out));
    match analysis.expr(unwrap_to_inner_expr(&analysis.ir, expr)) {
        Expr::SymbolRef(sym, _) => { out.insert(*sym); }
        Expr::BinaryOp { lhs, rhs, .. } => { add(*lhs); add(*rhs); }
        Expr::UnaryOp { operand, .. } => add(*operand),
        Expr::FieldAccess { table, .. } => add(*table),
        Expr::BracketIndex { table, key, .. } => { add(*table); add(*key); }
        Expr::FunctionCall { func, args, .. } => { add(*func); args.iter().for_each(|&arg| add(arg)); }
        Expr::OverloadNarrow { inner, .. } | Expr::CastAdd(inner, _) | Expr::CastRemove(inner, _) | Expr::TypeFilter(inner, _) => add(*inner),
        _ => {}
    }
}

// ── map-as-list ───────────────────────────────────────────────────────────────

/// `#map` and `ipairs(map)` for a table without number keys.
fn check_maps(analysis: &AnalysisResult, diags: &mut Vec<WowDiagnostic>) {
    for &(expr, start, end) in &analysis.ir.unary_op_sites {
        let Expr::UnaryOp { op: Operator::ArrayLength, operand } = *analysis.expr(expr) else { continue };
        if let Some(ty) = map_type(analysis, operand) {
            super::MAP_AS_LIST.emit(diags, format!("`{ty}` has no list part, so '#' is always 0"), start as usize, end as usize);
        }
    }
    let known = known_functions(analysis);
    for call in call_sites(analysis).filter(|call| known.get(&call.func) == Some(&"ipairs")) {
        if let Some((&arg, &(start, end))) = call.args.first().zip(call.arg_ranges.first())
            && let Some(ty) = map_type(analysis, arg)
        {
            super::MAP_AS_LIST.emit(
                diags, format!("`{ty}` has no list part, so 'ipairs' finds nothing; use 'pairs'"), start as usize, end as usize,
            );
        }
    }
}

/// The type of `expr`, shown, when it's a map whose keys are never numbers.
fn map_type(analysis: &AnalysisResult, expr: ExprId) -> Option<String> {
    let ty = analysis.resolve_expr_type(expr)?;
    let table = match &ty {
        ValueType::Table(Some(table)) => *table,
        ValueType::Union(members) => match members.iter().filter(|m| **m != ValueType::Nil).collect::<Vec<_>>().as_slice() {
            [ValueType::Table(Some(table))] => *table,
            _ => return None,
        },
        _ => return None,
    };
    let info = analysis.table(table);
    // A class may have a list part it doesn't declare, as a group header's frames.
    let is_map = info.class_name.is_none() && info.array_fields.is_empty() && info.metatable.is_none() && (info.key_type.as_ref().is_some_and(never_number)
            || (info.declared_shape && info.key_type.is_none() && info.value_type.is_none() && !info.fields.is_empty()));
    is_map.then(|| analysis.format_type_depth(&ty, 1))
}

fn never_number(key: &ValueType) -> bool {
    match key {
        ValueType::String(_) | ValueType::Boolean(_) | ValueType::Function(_) | ValueType::KeyOf(_) => true,
        ValueType::Union(members) => members.iter().all(never_number),
        ValueType::CaseInsensitive(inner) | ValueType::OpaqueAlias(_, inner) => never_number(inner),
        _ => false,
    }
}

// ── unchecked-index ───────────────────────────────────────────────────────────

fn start_of(node: SyntaxNode<'_>) -> u32 {
    u32::from(node.text_range().start())
}

fn enclosing_function(node: SyntaxNode<'_>) -> Option<u32> {
    node.ancestors().skip(1).find(|a| a.kind() == SyntaxKind::FunctionDefinition).map(start_of)
}

/// The elements each operator uses, by the operator's range, and each element by
/// its own, which is what an access to it is recorded at (both without the trivia a
/// node may end in, as the analysis records them).
fn element_sites(tree: &SyntaxTree) -> HashMap<(u32, u32), Vec<SyntaxNode<'_>>> {
    let mut sites: HashMap<(u32, u32), Vec<SyntaxNode<'_>>> = HashMap::default();
    for element in SyntaxNode::new_root(tree).descendants().filter(|n| n.kind() == SyntaxKind::BracketAccess) {
        let operator = element.ancestors().skip(1).find(|a| a.kind() != SyntaxKind::GroupedExpression)
            .filter(|parent| parent.kind() == SyntaxKind::BinaryExpression);
        for node in std::iter::once(element).chain(operator) {
            sites.entry((start_of(node), trimmed_node_end(node))).or_default().push(element);
        }
    }
    sites
}

/// Where the code tests or sets an element (`if t[k] then`, `t[k] = {}`), and the
/// function that's in, by the element's code. Whether the test guards a later use
/// isn't worked out: having one shows that a missing element was thought of.
fn settled_elements(tree: &SyntaxTree) -> HashMap<String, Vec<(u32, Option<u32>)>> {
    let mut settled: HashMap<String, Vec<(u32, Option<u32>)>> = HashMap::default();
    for element in SyntaxNode::new_root(tree).descendants().filter(|n| n.kind() == SyntaxKind::BracketAccess) {
        let Some(parent) = element.ancestors().skip(1).find(|a| a.kind() != SyntaxKind::GroupedExpression) else { continue };
        let decides = match parent.kind() {
            SyntaxKind::BinaryExpression => BinaryExpression::cast(parent).is_some_and(|b| {
                matches!(b.kind(), Operator::And | Operator::Or | Operator::Equals | Operator::NotEquals)
            }),
            SyntaxKind::UnaryExpression => code(parent).first() == Some(&"not"),
            SyntaxKind::IfBranch | SyntaxKind::WhileLoop | SyntaxKind::RepeatUntilLoop | SyntaxKind::VariableList => true,
            // `assert(t[k])`, `type(t[k])`
            SyntaxKind::ArgumentList => parent.parent().is_some_and(|call| matches!(code(call).first(), Some(&("assert" | "type")))),
            _ => false,
        };
        if decides {
            // `t[k] = t[k] + 1` reads it first.
            let at = if parent.kind() == SyntaxKind::VariableList {
                parent.parent().map_or(u32::MAX, |assign| u32::from(assign.text_range().end()) - 1)
            } else {
                start_of(element)
            };
            settled.entry(code(element).concat()).or_default().push((at, enclosing_function(element)));
        }
    }
    settled
}

/// Whether a comparison with the list's length around `element` (`list[key]`) says
/// that it has the element: `if i <= #list then`, `#list > 0 and`, or an earlier
/// `if #list == 0 then return end`.
fn is_length_guarded(element: SyntaxNode<'_>) -> bool {
    let text = code(element);
    // The last bracket pair holds the key.
    let mut depth = 0;
    let Some(open) = text.iter().rposition(|&token| {
        match token {
            "]" => depth += 1,
            "[" => depth -= 1,
            _ => {}
        }
        depth == 0
    }) else { return false };
    let list = text[..open].concat();
    let key = text[open + 1..text.len() - 1].concat();

    let mut inside = element;
    for node in element.ancestors().skip(1) {
        if node.kind() == SyntaxKind::FunctionDefinition { return false; }
        let held = if let Some(branch) = IfBranch::cast(node) {
            inside.kind() != SyntaxKind::Condition && branch.expression().is_some_and(|cond| says_has_element(cond.syntax(), &list, &key, true))
        } else if let Some(bin) = BinaryExpression::cast(node) {
            let terms = bin.get_terms();
            terms.len() == 2 && start_of(terms[0].syntax()) != start_of(inside) && match bin.kind() {
                Operator::And => says_has_element(terms[0].syntax(), &list, &key, true),
                Operator::Or => says_has_element(terms[0].syntax(), &list, &key, false),
                _ => false,
            }
        } else if let Some(block) = Block::cast(node) {
            block.statements().iter().take_while(|stmt| start_of(stmt.syntax()) < start_of(inside)).any(|stmt| {
                let Statement::If(chain) = stmt else { return false };
                let branches = chain.if_branches();
                let [branch] = branches.as_slice() else { return false };
                chain.else_branch().is_none()
                    && branch.block().is_some_and(|b| matches!(b.statements().last(), Some(Statement::Return(_))))
                    && branch.expression().is_some_and(|cond| says_has_element(cond.syntax(), &list, &key, false))
            })
        } else {
            false
        };
        if held { return true; }
        inside = node;
    }
    false
}

/// Whether `condition` being true (or false, `when` says which) means that `list` has
/// the element at `key`.
fn says_has_element(condition: SyntaxNode<'_>, list: &str, key: &str, when: bool) -> bool {
    if condition.kind() == SyntaxKind::GroupedExpression {
        return condition.children().next().is_some_and(|inner| ensure_sufficient_stack(|| says_has_element(inner, list, key, when)));
    }
    let Some(bin) = BinaryExpression::cast(condition) else { return false };
    let terms = bin.get_terms();
    let [left, right] = terms.as_slice() else { return false };
    let op = bin.kind();
    if matches!((op, when), (Operator::And, true) | (Operator::Or, false)) {
        return [left, right].into_iter().any(|term| ensure_sufficient_stack(|| says_has_element(term.syntax(), list, key, when)));
    }
    let length = format!("#{list}");
    let (left, right) = (code(left.syntax()).concat(), code(right.syntax()).concat());
    // As `#list <op> bound`.
    let (op, bound) = if left == length {
        (op, right)
    } else if right == length {
        let flipped = match op {
            Operator::LessThan => Operator::GreaterThan,
            Operator::LessThanOrEquals => Operator::GreaterThanOrEquals,
            Operator::GreaterThan => Operator::LessThan,
            Operator::GreaterThanOrEquals => Operator::LessThanOrEquals,
            other => other,
        };
        (flipped, left)
    } else {
        return false;
    };
    let op = match op {
        _ if when => op,
        Operator::LessThan => Operator::GreaterThanOrEquals,
        Operator::LessThanOrEquals => Operator::GreaterThan,
        Operator::Equals => Operator::NotEquals,
        Operator::NotEquals => Operator::Equals,
        _ => return false,
    };
    match (bound.parse::<i64>(), key.parse::<i64>()) {
        (Ok(bound), Ok(key)) => match op {
            Operator::Equals | Operator::GreaterThanOrEquals => bound >= key,
            Operator::GreaterThan => bound + 1 >= key,
            Operator::NotEquals => bound == 0 && key == 1,
            _ => false,
        },
        _ => bound == key && matches!(op, Operator::Equals | Operator::GreaterThan | Operator::GreaterThanOrEquals),
    }
}

/// Whether `key` is `n % #list + 1`, which never leaves a list that has something.
fn is_wrapped_index(analysis: &AnalysisResult, list: ExprId, key: ExprId) -> bool {
    let ir = &analysis.ir;
    let inner = |expr| ir.expr(unwrap_to_inner_expr(ir, expr));
    let Expr::BinaryOp { op: Operator::Add, lhs, rhs } = *inner(key) else { return false };
    let wrap = |expr| matches!(*inner(expr), Expr::BinaryOp { op: Operator::Modulo, rhs: count, .. }
        if matches!(*inner(count), Expr::UnaryOp { op: Operator::ArrayLength, operand }
            if match (inner(operand), inner(list)) {
                (Expr::SymbolRef(a, _), Expr::SymbolRef(b, _)) => a == b,
                _ => false,
            }));
    wrap(lhs) || wrap(rhs)
}

/// Whether `key` is the number of an element the constructor `list` is bound to
/// lists (`local counts = { 0, 0 }` read as `counts[2]`).
fn is_listed_element(analysis: &AnalysisResult, list: ExprId, key: ExprId) -> bool {
    let ir = &analysis.ir;
    let Some(number) = ir.number_literals.get(&unwrap_to_inner_expr(ir, key)).and_then(|n| n.parse::<usize>().ok()) else { return false };
    let Expr::SymbolRef(sym, _) = *ir.expr(unwrap_to_inner_expr(ir, list)) else { return false };
    // Only the one value is ever assigned.
    let mut values = analysis.sym(sym).versions.iter().filter_map(|ver| ver.type_source);
    let (Some(value), None) = (values.next(), values.next()) else { return false };
    matches!(*ir.expr(unwrap_to_inner_expr(ir, value)), Expr::TableConstructor(table)
        if (1..=analysis.table(table).array_fields.len()).contains(&number))
}

/// Whether the constructor every value of `list` comes from lists an element at `key`
/// (`local step = steps[name]`, with `steps = { UP = { 0, 1 }, … }`, read as `step[2]`).
fn every_list_has_element(analysis: &AnalysisResult, list: ExprId, key: ExprId) -> bool {
    let ir = &analysis.ir;
    let Some(number) = ir.number_literals.get(&unwrap_to_inner_expr(ir, key)).and_then(|n| n.parse::<usize>().ok()) else { return false };
    every_table(analysis, list, |table| (1..=table.array_fields.len()).contains(&number))
}

/// Whether `key` is known to be one of the names `table` has entries for
/// (`if side == "LEFT" or side == "RIGHT" then … offsets[side]`).
fn is_named_entry(analysis: &AnalysisResult, table: ExprId, key: ExprId) -> bool {
    let names = match analysis.resolve_expr_type(key) {
        Some(ValueType::Union(members)) => members,
        Some(name) => vec![name],
        None => return false,
    };
    every_table(analysis, table, |table| names.iter().all(|name| {
        matches!(name, ValueType::String(Some(name)) if table.fields.contains_key(name))
    }))
}

/// Whether `expr` is one or more tables that `holds` is true of. Nil is
/// `need-check-nil`'s to report.
fn every_table(analysis: &AnalysisResult, expr: ExprId, holds: impl Fn(&TableInfo) -> bool) -> bool {
    let members = match analysis.resolve_expr_type(expr).map(|ty| ty.strip_nil()) {
        Some(ValueType::Union(members)) => members,
        Some(ty) => vec![ty],
        None => return false,
    };
    !members.is_empty() && members.iter().all(|ty| matches!(ty, ValueType::Table(Some(idx)) if holds(analysis.table(*idx))))
}

/// `list[1].name`, `list[1] + 1`, …: an element used as if it's always there.
fn check_indexes(analysis: &AnalysisResult, tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
    // The variables loops give existing keys: `for i = 1, #list do`.
    let mut numeric_loops = HashMap::default();
    let mut loop_keys: Vec<(String, u32, u32)> = Vec::new();
    for node in SyntaxNode::new_root(tree).descendants() {
        if let Some(count) = ForCountLoop::cast(node)
            && let Some(body) = count.block()
        {
            numeric_loops.insert(start_of(node), start_of(body.syntax()));
        }
        let name = ForCountLoop::cast(node).and_then(|l| l.name())
            .or_else(|| ForInLoop::cast(node)?.name_list()?.names().into_iter().next());
        if let Some(name) = name {
            let range = node.text_range();
            loop_keys.push((name, u32::from(range.start()), u32::from(range.end())));
        }
    }
    // A numeric loop can use a separate count. Match the actual loop
    // declaration so that a shadowing local or a pairs key does not count.
    if !numeric_loops.is_empty() {
        let mut warned = HashSet::default();
        for &(read, base, start, end) in &analysis.ir.bracket_table_sites {
            let Expr::BracketIndex { key, .. } = *analysis.expr(read) else { continue };
            let Expr::SymbolRef(sym, _) = *analysis.expr(unwrap_to_inner_expr(&analysis.ir, key)) else { continue };
            let Some(header) = analysis.sym(sym).versions.first().map(|v| v.def_node.start) else { continue };
            let Some(&body) = numeric_loops.get(&header) else { continue };
            let Some(ty) = map_type(analysis, base) else { continue };
            // #map in the loop header already has a more direct warning.
            if let Some(chain) = analysis.ir.extract_field_chain(base) {
                if !warned.insert((sym, chain.clone())) || analysis.ir.unary_op_sites.iter().any(|&(id, at, _)| {
                    (header..body).contains(&at) && matches!(*analysis.expr(id),
                        Expr::UnaryOp { op: Operator::ArrayLength, operand }
                        if analysis.ir.extract_field_chain(operand).as_ref() == Some(&chain))
                }) { continue; }
            }
            super::MAP_AS_LIST.emit(diags, format!("`{ty}` has no numeric keys. Use 'pairs' to iterate over it"), start as usize, end as usize);
        }
    }
    let settled = settled_elements(tree);
    let is_settled = |range: (u32, u32), element: SyntaxNode<'_>| {
        let function = enclosing_function(element);
        settled.get(&code(element).concat()).is_some_and(|places| places.iter().any(|&(at, f)| at < range.0.max(start_of(element)) && f == function))
    };
    let sites = element_sites(tree);
    let is_loop_key = |key: ExprId, at: u32| match analysis.expr(unwrap_to_inner_expr(&analysis.ir, key)) {
        Expr::SymbolRef(sym, _) => matches!(&analysis.sym(*sym).id, SymbolIdentifier::Name(name)
            if loop_keys.iter().any(|(n, start, end)| n == name && (*start..*end).contains(&at))),
        _ => false,
    };

    // `list[i - 1]` in `for i = 2, #list do`.
    let is_previous_of_loop_key = |key: ExprId, at: u32| match *analysis.expr(unwrap_to_inner_expr(&analysis.ir, key)) {
        Expr::BinaryOp { op: Operator::Subtract, lhs, rhs } =>
            is_loop_key(lhs, at) && analysis.ir.number_literals.contains_key(&unwrap_to_inner_expr(&analysis.ir, rhs)),
        _ => false,
    };

    let mut seen = HashSet::default();
    let mut check = |element: ExprId, range: (u32, u32), used: &str| {
        // A nil check wraps what it guards.
        let element = match analysis.expr(element) {
            Expr::Grouped(inner) => *inner,
            _ => element,
        };
        let Expr::BracketIndex { table: list, key, .. } = *analysis.expr(element) else { return };
        // `list[#list]`: code that does that knows the list has something.
        let is_last = matches!(analysis.expr(unwrap_to_inner_expr(&analysis.ir, key)), Expr::UnaryOp { op: Operator::ArrayLength, .. });
        if is_last || !is_dynamic_bracket_index(analysis, element) || is_loop_key(key, range.0)
            || is_previous_of_loop_key(key, range.0)
            || is_wrapped_index(analysis, list, key)
            || is_listed_element(analysis, list, key)
            || every_list_has_element(analysis, list, key)
            || is_named_entry(analysis, list, key)
        {
            return;
        }
        let Some(ty) = analysis.resolve_expr_type(element) else { return };
        // `need-check-nil` has the ones declared to be nil.
        if super::is_type_permissive(&ty) || falsy_members(&ty).0 { return; }
        let guarded = analysis.scope_at_offset(range.0)
            .is_none_or(|scope| analysis.nil_guard_at(element, scope, range.0) != NilGuard::Unguarded);
        if guarded || sites.get(&range).is_some_and(|elements| elements.iter().all(|&e| is_settled(range, e) || is_length_guarded(e))) || !seen.insert(range) {
            return;
        }
        super::UNCHECKED_INDEX.emit(
            diags,
            format!("{used} an element that may not be there; check that it isn't nil"),
            range.0 as usize,
            range.1 as usize,
        );
    };
    for site in &analysis.ir.binary_op_sites {
        let Expr::BinaryOp { op, lhs, rhs } = *analysis.expr(site.expr_id) else { continue };
        let ordered = op.is_comparison() && !matches!(op, Operator::Equals | Operator::NotEquals);
        if op.is_arithmetic() || op == Operator::Concatenate || ordered {
            for operand in [lhs, rhs] {
                check(operand, (site.expr_start, site.expr_end), "calculates with");
            }
        }
    }
    // A write into an element usually follows the line that made sure of it
    // (`t[k] = t[k] or {}`).
    for site in analysis.ir.access_sites.iter().filter(|site| !site.in_target) {
        check(site.receiver, (site.start, site.end), "uses");
    }
}
