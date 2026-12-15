use crate::analysis::AnalysisResult;
use crate::ast::{
    Assign, AstNode, BinaryExpression, Block, Expression, ForCountLoop, ForInLoop, FunctionCall, FunctionDefinition,
    IfChain, Operator, RepeatUntilLoop, Statement, TableConstructor, WhileLoop, FieldKind,
};
use crate::collections::HashSet;
use crate::syntax::{NodeOrToken, SyntaxKind, SyntaxNode, SyntaxToken};
use crate::syntax::stack::ensure_sufficient_stack;
use crate::syntax::tree::SyntaxTree;
use crate::types::{ScopeIndex, SymbolIdentifier, SymbolIndex, ValueType};
use super::{DiagnosticDef, DiagnosticPass, WowDiagnostic};

/// Code whose form alone is a mistake: `newline-call`, `invalid-sort-comparator`,
/// `modified-in-loop`, `nil-in-list`, `loop-variable-assignment`,
/// `overwritten-global`, `duplicate-condition`, `identical-branches`,
/// `self-assignment`, `infinite-recursion` and `infinite-loop`.
pub struct SuspiciousCode;

impl DiagnosticPass for SuspiciousCode {
    fn run(&self, analysis: &AnalysisResult, tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        let root = SyntaxNode::new_root(tree);
        let assignments: Vec<Assign<'_>> = root.descendants().filter_map(Assign::cast).collect();
        for element in root.descendants_with_tokens() {
            if let Some(token) = element.as_token() && token.kind() == SyntaxKind::LeftBracket {
                check_newline_call(*token, diags);
            }
        }
        let listed = listed_names(root);
        for node in root.descendants() {
            match node.kind() {
                SyntaxKind::AssignStatement => {
                    let Some(assign) = Assign::cast(node) else { continue };
                    check_self_assignment(assign, diags);
                    check_overwritten_global(analysis, tree, assign, diags);
                }
                SyntaxKind::FunctionCall => {
                    if let Some(call) = FunctionCall::cast(node) { check_sort(call, diags); }
                }
                SyntaxKind::ForCountLoop => {
                    let Some(count) = ForCountLoop::cast(node) else { continue };
                    check_loop_variable(count, diags);
                    check_count_loop_removal(count, diags);
                }
                SyntaxKind::ForInLoop => {
                    if let Some(each) = ForInLoop::cast(node) { check_for_in_changes(each, diags); }
                }
                SyntaxKind::IfChain => {
                    let Some(chain) = IfChain::cast(node) else { continue };
                    check_conditions(chain, diags);
                    check_branches(chain, diags);
                }
                SyntaxKind::BinaryExpression => {
                    if let Some(binary) = BinaryExpression::cast(node) { check_operands(binary, diags); }
                }
                SyntaxKind::TableConstructor => {
                    if let Some(table) = TableConstructor::cast(node) { check_nil_fields(table, &listed, diags); }
                }
                SyntaxKind::FunctionDefinition => {
                    if let Some(func) = FunctionDefinition::cast(node) { check_recursion(func, diags); }
                }
                SyntaxKind::WhileLoop => {
                    if let Some(l) = WhileLoop::cast(node) {
                        check_endless(analysis, tree, l.condition(), l.block(), &assignments, diags);
                    }
                }
                SyntaxKind::RepeatUntilLoop => {
                    if let Some(l) = RepeatUntilLoop::cast(node) {
                        check_endless(analysis, tree, l.condition(), l.block(), &assignments, diags);
                    }
                }
                _ => {}
            }
        }
    }
}

fn emit(def: &DiagnosticDef, diags: &mut Vec<WowDiagnostic>, message: impl Into<String>, node: SyntaxNode<'_>) {
    let range = node.text_range();
    def.emit(diags, message.into(), u32::from(range.start()) as usize, u32::from(range.end()) as usize);
}

/// The code of `node` without its whitespace and comments.
pub(super) fn code(node: SyntaxNode<'_>) -> Vec<&str> {
    node.descendants_with_tokens()
        .filter_map(|e| e.as_token().filter(|t| !t.kind().is_trivia()).map(SyntaxToken::text))
        .collect()
}

/// `node` and what runs along with it: everything but the bodies of functions
/// it defines.
fn running<'a>(node: SyntaxNode<'a>) -> Vec<SyntaxNode<'a>> {
    let mut found = Vec::new();
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        found.push(node);
        pending.extend(node.children().filter(|c| c.kind() != SyntaxKind::FunctionDefinition));
    }
    found
}

fn callee(call: FunctionCall<'_>) -> String {
    let args = call.arguments().map(|a| a.syntax().text_range().start());
    call.syntax().descendants_with_tokens()
        .filter_map(|e| e.as_token().copied())
        .take_while(|t| args.is_none_or(|start| t.text_range().start() < start))
        .filter(|t| !t.kind().is_trivia())
        .map(|t| t.text().to_string())
        .collect()
}

/// Whether `node` calls something that may not come back: `error`, `yield`, ….
fn may_not_return(node: SyntaxNode<'_>) -> bool {
    running(node).into_iter().filter_map(FunctionCall::cast).any(|call| {
        let name = callee(call);
        name == "error" || name == "assert" || name.ends_with("yield") || name.ends_with("Error")
    })
}

/// Whether `node` leaves the loop or function it's in.
fn leaves(node: SyntaxNode<'_>) -> bool {
    running(node).into_iter().any(|n| {
        n.kind() == SyntaxKind::ReturnStatement
            || n.children_with_tokens().any(|c| c.as_token().is_some_and(|t| t.kind() == SyntaxKind::BreakKeyword))
    }) || may_not_return(node)
}

// ── newline-call ──────────────────────────────────────────────────────────────

/// A `(` on a new line after something callable: Lua 5.1 refuses to load the file.
fn check_newline_call(paren: SyntaxToken<'_>, diags: &mut Vec<WowDiagnostic>) {
    if paren.parent().is_some_and(|p| p.kind() == SyntaxKind::ParameterList) { return; }
    let mut previous = paren.prev_token();
    let mut new_line = false;
    while let Some(token) = previous && token.kind().is_trivia() {
        new_line |= token.text().contains('\n');
        previous = token.prev_token();
    }
    let Some(previous) = previous.filter(|_| new_line) else { return };
    let Some(parent) = previous.parent() else { return };
    let is_argument = |node: SyntaxNode<'_>| matches!(node.kind(), SyntaxKind::ArgumentList | SyntaxKind::FunctionCall | SyntaxKind::MethodCall);
    let callable = match previous.kind() {
        SyntaxKind::Name => parent.kind().is_identifier(),
        SyntaxKind::RightBracket => parent.kind() == SyntaxKind::GroupedExpression || is_argument(parent),
        SyntaxKind::RightSquareBracket => parent.kind() == SyntaxKind::BracketAccess,
        // The argument of `f"x"` and `f{}`. A plain string or table can't be called.
        SyntaxKind::String | SyntaxKind::RightCurlyBracket => parent.parent().is_some_and(is_argument),
        _ => false,
    };
    if callable {
        let range = paren.text_range();
        super::NEWLINE_CALL.emit(
            diags,
            "ambiguous syntax: Lua can't tell whether this '(' calls the line above, and won't load the file; end that line with ';' or join the lines".to_string(),
            u32::from(range.start()) as usize,
            u32::from(range.end()) as usize,
        );
    }
}

// ── Assignments ───────────────────────────────────────────────────────────────

fn plain_name(node: SyntaxNode<'_>) -> Option<String> {
    if node.kind() != SyntaxKind::NameRef { return None; }
    match code(node).as_slice() {
        [name] => Some((*name).to_string()),
        _ => None,
    }
}

/// Whether an annotation on its own line above `node`, or behind it, is about it.
fn is_annotated(node: SyntaxNode<'_>) -> bool {
    if node.text().to_string().contains("--") { return true; }
    let comment = |mut token: Option<SyntaxToken<'_>>, forward: bool| {
        while let Some(t) = token && t.kind().is_trivia() {
            if t.text().starts_with("---@") || t.text().starts_with("--[[@") { return true; }
            if forward && t.text().contains('\n') { return false; }
            token = if forward { t.next_token() } else { t.prev_token() };
        }
        false
    };
    node.first_token().is_some_and(|t| comment(t.prev_token(), false)) || node.last_token().is_some_and(|t| comment(t.next_token(), true))
}

fn check_self_assignment(assign: Assign<'_>, diags: &mut Vec<WowDiagnostic>) {
    // `row = row` gives `row` the type in a `---@type` by it.
    if is_annotated(assign.syntax()) { return; }
    let (Some(targets), Some(values)) = (assign.variable_list(), assign.expression_list()) else { return };
    // One of several, as in `a, b, c = b, a, c`, is there for the others.
    if targets.identifiers().len() > 1 { return; }
    for (target, value) in targets.identifiers().iter().zip(values.expressions()) {
        if let Some(name) = plain_name(target.syntax()) && plain_name(value.syntax()).as_ref() == Some(&name) {
            emit(&super::SELF_ASSIGNMENT, diags, format!("assigns '{name}' to itself"), assign.syntax());
        }
    }
}

/// The variable `name` is at `at` when it's a local.
fn local_symbol(analysis: &AnalysisResult, tree: &SyntaxTree, name: &str, at: u32) -> Option<SymbolIndex> {
    let scope = analysis.scope_at_offset(at)?;
    let sym = analysis.get_symbol_at(&SymbolIdentifier::Name(name.to_string()), scope, at)?;
    if sym.is_external() { return None; }
    let symbol = analysis.sym(sym);
    let first = symbol.versions.iter().min_by_key(|v| v.def_node.start)?;
    (symbol.scope_idx != ScopeIndex(0) || analysis.is_local_declaration_site(tree, first.def_node.start)).then_some(sym)
}

/// `print = nil`: a function or table of the game's, replaced for every addon.
fn check_overwritten_global(analysis: &AnalysisResult, tree: &SyntaxTree, assign: Assign<'_>, diags: &mut Vec<WowDiagnostic>) {
    let Some(targets) = assign.variable_list() else { return };
    let values = assign.expression_list().map(|l| l.expressions()).unwrap_or_default();
    for (i, target) in targets.identifiers().into_iter().enumerate() {
        let Some(name) = plain_name(target.syntax()) else { continue };
        // `x = _G.x` and `x = x or {}` keep what is there.
        if values.get(i).is_some_and(|value| match code(value.syntax()).as_slice() {
            ["_G", ".", global] => *global == name,
            [global] | [global, "or", ..] => *global == name,
            _ => false,
        }) {
            continue;
        }
        let at = u32::from(target.syntax().text_range().start());
        if analysis.allowed_write_globals.contains(&name) || local_symbol(analysis, tree, &name, at).is_some() { continue; }
        let Some(&sym) = analysis.ir.ext.scope0_symbols.get(&SymbolIdentifier::Name(name.clone())) else { continue };
        if !analysis.is_stub_symbol(sym) { continue; }
        let provides = analysis.sym(sym).versions.first().and_then(|v| {
            v.resolved_type.clone().or_else(|| analysis.resolve_expr_type(v.type_source?))
        });
        if matches!(provides, Some(ValueType::Function(_) | ValueType::Table(_))) {
            emit(
                &super::OVERWRITTEN_GLOBAL, diags,
                format!("replaces the game's '{name}' for every addon; use a local or 'hooksecurefunc'"), target.syntax(),
            );
        }
    }
}

// ── Loops ─────────────────────────────────────────────────────────────────────

/// The names `node` assigns to, with the assignments.
fn assigned_names<'a>(node: SyntaxNode<'a>) -> Vec<(String, SyntaxNode<'a>)> {
    running(node).into_iter().filter_map(Assign::cast)
        .flat_map(|a| a.variable_list().map(|l| l.identifiers()).unwrap_or_default())
        .filter_map(|target| Some((plain_name(target.syntax())?, target.syntax())))
        .collect()
}

/// Whether `node` declares a local `name`, so that uses of it may mean that one.
fn redeclares(node: SyntaxNode<'_>, name: &str) -> bool {
    running(node).into_iter().filter(|n| n.kind() == SyntaxKind::NameList)
        .any(|list| code(list).contains(&name))
}

fn check_loop_variable(count: ForCountLoop<'_>, diags: &mut Vec<WowDiagnostic>) {
    let (Some(name), Some(block)) = (count.name(), count.block()) else { return };
    if redeclares(block.syntax(), &name) { return; }
    for (assigned, target) in assigned_names(block.syntax()) {
        if assigned == name {
            emit(
                &super::LOOP_VARIABLE_ASSIGNMENT, diags,
                format!("assigning '{name}' doesn't change the loop: the next pass counts on from its own copy"), target,
            );
        }
    }
}

const REMOVE: &[&str] = &["table.remove", "tremove"];
const INSERT: &[&str] = &["table.insert", "tinsert"];

/// The first argument of `call`, as code, when it is one of `functions`.
fn changed_table<'a>(call: FunctionCall<'a>, functions: &[&str]) -> Option<Vec<&'a str>> {
    functions.contains(&callee(call).as_str()).then(|| call.arguments()?.expressions().first().map(|e| code(e.syntax())))?
}

/// Whether the loop ends in the block of `node`, after it: `table.remove(t, i) break`.
fn ends_loop_after(node: SyntaxNode<'_>) -> bool {
    let mut statement = node;
    while let Some(parent) = statement.parent() {
        if parent.kind() == SyntaxKind::Block {
            let start = statement.text_range().start();
            return parent.children_with_tokens().filter(|c| c.text_range().start() > start).any(|c| {
                c.as_token().is_some_and(|t| t.kind() == SyntaxKind::BreakKeyword)
                    || matches!(c, NodeOrToken::Node(n) if n.kind() == SyntaxKind::ReturnStatement)
            });
        }
        // `return table.remove(t, i)`
        if parent.kind() == SyntaxKind::ReturnStatement { return true; }
        statement = parent;
    }
    false
}

/// Removing from, or adding to, the table a `for … in` loop goes through.
fn check_for_in_changes(each: ForInLoop<'_>, diags: &mut Vec<WowDiagnostic>) {
    let (Some(iterated), Some(block)) = (each.expression_list(), each.block()) else { return };
    let values = iterated.expressions();
    let (is_list, table) = match values.as_slice() {
        [Expression::FunctionCall(call)] => {
            let Some(arg) = call.arguments().and_then(|a| a.expressions().first().copied()) else { return };
            match callee(*call).as_str() {
                "ipairs" => (true, arg),
                "pairs" => (false, arg),
                _ => return,
            }
        }
        [Expression::Identifier(next), table, ..] if code(next.syntax()) == ["next"] => (false, *table),
        _ => return,
    };
    // The result of a call is another table each time.
    if running(table.syntax()).iter().any(|n| FunctionCall::cast(*n).is_some()) { return; }
    let table = code(table.syntax());
    let key = each.name_list().and_then(|l| l.names().into_iter().next()).unwrap_or_default();

    for node in running(block.syntax()) {
        if let Some(call) = FunctionCall::cast(node) {
            let message = if changed_table(call, REMOVE).as_ref() == Some(&table) {
                "removing from the list this loop goes through makes it skip elements; loop backwards with 'for i = #list, 1, -1 do'"
            } else if changed_table(call, INSERT).as_ref() == Some(&table) {
                if is_list { "adding to the list this loop goes through can keep it from ending" } else { "adding to the table this loop goes through can make it skip or repeat elements" }
            } else {
                continue;
            };
            if !ends_loop_after(node) { emit(&super::MODIFIED_IN_LOOP, diags, message, node); }
        }
        // `t[other] = value` may add a key. Setting the current one, or nil, is fine.
        let Some(assign) = Assign::cast(node).filter(|_| !is_list) else { continue };
        let (Some(targets), Some(values)) = (assign.variable_list(), assign.expression_list()) else { continue };
        let values = values.expressions();
        for (i, target) in targets.identifiers().iter().enumerate() {
            let target = target.syntax();
            if target.kind() != SyntaxKind::BracketAccess { continue; }
            if matches!(values.get(i), Some(Expression::Literal(value)) if value.is_nil()) { continue; }
            let target_code = code(target);
            let Some(index) = target_code.strip_prefix(table.as_slice()) else { continue };
            let sets_current = matches!(index, ["[", k, "]"] if *k == key);
            let one_index = index.first() == Some(&"[") && target.children().next().is_some_and(|base| code(base) == table);
            // `t.name = f(t.name)`: the key is there.
            let is_read = values.get(i).is_some_and(|value| value.syntax().descendants().any(|n| code(n) == target_code));
            if one_index && !sets_current && !is_read && !ends_loop_after(node) {
                emit(
                    &super::MODIFIED_IN_LOOP, diags,
                    "adding a key to the table this loop goes through can make it skip or repeat elements; collect the new keys and add them after the loop",
                    target,
                );
            }
        }
    }
}

/// `for i = 1, #t do table.remove(t, i) end`: what follows moves down past `i`.
fn check_count_loop_removal(count: ForCountLoop<'_>, diags: &mut Vec<WowDiagnostic>) {
    let (Some(name), Some(bounds), Some(block)) = (count.name(), count.expression_list(), count.block()) else { return };
    let bounds = bounds.expressions();
    let [_, last] = bounds.as_slice() else { return };
    let last = code(last.syntax());
    let ["#", table @ ..] = last.as_slice() else { return };
    for node in running(block.syntax()) {
        let Some(call) = FunctionCall::cast(node) else { continue };
        if changed_table(call, REMOVE).as_deref() != Some(table) { continue; }
        let index = call.arguments().and_then(|a| a.expressions().get(1).map(|e| code(e.syntax())));
        if index.as_deref() == Some(&[name.as_str()]) && !ends_loop_after(node) {
            emit(
                &super::MODIFIED_IN_LOOP, diags,
                "removing from the list this loop goes through makes it skip elements; loop backwards with 'for i = #list, 1, -1 do'", node,
            );
        }
    }
}

/// A loop whose condition only reads locals that nothing in it changes.
fn check_endless(
    analysis: &AnalysisResult, tree: &SyntaxTree, condition: Option<Expression<'_>>, block: Option<Block<'_>>,
    assignments: &[Assign<'_>], diags: &mut Vec<WowDiagnostic>,
) {
    let (Some(condition), Some(block)) = (condition, block) else { return };
    let mut names = Vec::new();
    for node in running(condition.syntax()) {
        match node.kind() {
            SyntaxKind::NameRef => names.extend(plain_name(node)),
            SyntaxKind::BinaryExpression | SyntaxKind::GroupedExpression | SyntaxKind::Literal => {}
            // `#list` changes with the list.
            SyntaxKind::UnaryExpression if code(node).first() == Some(&"not") || code(node).first() == Some(&"-") => {}
            _ => return,
        }
    }
    // `while true do` says what it means.
    if names.is_empty() || leaves(block.syntax()) { return; }
    let at = u32::from(condition.syntax().text_range().start());
    let function_of = |node: SyntaxNode<'_>| {
        node.ancestors().find(|a| a.kind() == SyntaxKind::FunctionDefinition).map(|f| f.text_range())
    };
    let loop_range = block.syntax().text_range();
    let loop_function = function_of(block.syntax());
    for name in &names {
        if local_symbol(analysis, tree, name, at).is_none() || redeclares(block.syntax(), name) { return; }
        let changed = assignments.iter().any(|assign| {
            let node = assign.syntax();
            let range = node.text_range();
            // In the loop, or in another function, which the loop may call.
            (loop_range.start() <= range.start() && range.end() <= loop_range.end() || function_of(node) != loop_function)
                && assign.variable_list().is_some_and(|l| l.identifiers().iter().any(|t| plain_name(t.syntax()).as_ref() == Some(name)))
        });
        if changed { return; }
    }
    emit(&super::INFINITE_LOOP, diags, "nothing in this loop changes its condition, so it never ends once it repeats", condition.syntax());
}

// ── Conditions ────────────────────────────────────────────────────────────────

fn check_conditions(chain: IfChain<'_>, diags: &mut Vec<WowDiagnostic>) {
    let mut earlier: Vec<Vec<&str>> = Vec::new();
    for branch in chain.if_branches() {
        let Some(condition) = branch.expression() else { continue };
        let text = code(condition.syntax());
        if earlier.contains(&text) {
            emit(
                &super::DUPLICATE_CONDITION, diags,
                "an earlier branch has the same condition, so this one never runs", condition.syntax(),
            );
        }
        earlier.push(text);
    }
}

/// Whether only the truthiness of the operator at `node` matters: it's all of a
/// condition, or an operand of one.
fn only_tested(node: SyntaxNode<'_>) -> bool {
    let Some(parent) = node.parent() else { return false };
    match parent.kind() {
        SyntaxKind::GroupedExpression => only_tested(parent),
        SyntaxKind::BinaryExpression => {
            BinaryExpression::cast(parent).is_some_and(|b| matches!(b.kind(), Operator::And | Operator::Or)) && only_tested(parent)
        }
        SyntaxKind::UnaryExpression => code(parent).first() == Some(&"not"),
        SyntaxKind::IfBranch | SyntaxKind::WhileLoop | SyntaxKind::RepeatUntilLoop => true,
        _ => false,
    }
}

/// `a == 1 or a == 1`.
fn check_operands(binary: BinaryExpression<'_>, diags: &mut Vec<WowDiagnostic>) {
    if !matches!(binary.kind(), Operator::And | Operator::Or) { return; }
    let terms = binary.get_terms();
    let [lhs, rhs] = terms.as_slice() else { return };
    // Calling twice may be meant: `pop() or pop()`.
    if running(rhs.syntax()).iter().any(|n| FunctionCall::cast(*n).is_some()) { return; }
    // `a and a > 1 and a or b` gives the value of `a`.
    if binary.kind() == Operator::And && !only_tested(binary.syntax()) { return; }
    let wanted = code(rhs.syntax());
    let mut lhs = *lhs;
    loop {
        let (rest, last) = match lhs {
            Expression::BinaryExpression(inner) if inner.kind() == binary.kind() => match inner.get_terms().as_slice() {
                [rest, last] => (Some(*rest), *last),
                _ => return,
            },
            other => (None, other),
        };
        if code(last.syntax()) == wanted {
            emit(&super::DUPLICATE_CONDITION, diags, "this repeats an earlier operand", rhs.syntax());
            return;
        }
        let Some(rest) = rest else { return };
        lhs = rest;
    }
}

fn check_branches(chain: IfChain<'_>, diags: &mut Vec<WowDiagnostic>) {
    let Some(last) = chain.else_branch().and_then(|b| b.block()) else { return };
    let wanted = code(last.syntax());
    if wanted.is_empty() { return; }
    if chain.if_branches().iter().all(|b| b.block().is_some_and(|b| code(b.syntax()) == wanted)) {
        emit(&super::IDENTICAL_BRANCHES, diags, "every branch does the same", chain.syntax());
    }
}

// ── Tables, comparators, recursion ────────────────────────────────────────────

/// Functions that stop at a nil in the list they're given, or may.
const LIST_FUNCTIONS: &[&str] = &["ipairs", "unpack", "table.concat", "table.insert", "tinsert", "table.remove", "tremove", "table.sort", "sort"];

/// The names used as a list, with '#' or one of [`LIST_FUNCTIONS`].
fn listed_names(root: SyntaxNode<'_>) -> HashSet<String> {
    root.descendants().filter_map(|node| match node.kind() {
        SyntaxKind::UnaryExpression => match code(node).as_slice() {
            ["#", name] => Some((*name).to_string()),
            _ => None,
        },
        SyntaxKind::FunctionCall => {
            let call = FunctionCall::cast(node)?;
            let args = call.arguments()?.expressions();
            // `unpack(t, 1, 3)` says how many there are.
            let is_list = LIST_FUNCTIONS.contains(&callee(call).as_str()) && (callee(call) != "unpack" || args.len() == 1);
            args.first().filter(|_| is_list).and_then(|arg| plain_name(arg.syntax()))
        }
        _ => None,
    }).collect()
}

/// Whether the new table at `node` is used as a list: passed to a list function,
/// or stored in a variable of `listed`. Others may well have fixed positions.
fn is_listed(node: SyntaxNode<'_>, listed: &HashSet<String>) -> bool {
    let Some(list) = node.parent() else { return false };
    match list.kind() {
        SyntaxKind::UnaryExpression => code(list).first() == Some(&"#"),
        SyntaxKind::ArgumentList => list.parent().and_then(FunctionCall::cast).is_some_and(|call| {
            let args = call.arguments().map(|a| a.expressions()).unwrap_or_default();
            LIST_FUNCTIONS.contains(&callee(call).as_str()) && args.first().is_some_and(|a| a.syntax().id == node.id)
                && (callee(call) != "unpack" || args.len() == 1)
        }),
        SyntaxKind::ExpressionList => {
            let position = list.children().position(|c| c.id == node.id).unwrap_or(0);
            let Some(assign) = list.parent() else { return false };
            let name = if let Some(local) = crate::ast::LocalAssign::cast(assign) {
                local.name_list().and_then(|l| l.names().get(position).cloned())
            } else {
                Assign::cast(assign).and_then(|a| plain_name(a.variable_list()?.identifiers().get(position)?.syntax()))
            };
            name.is_some_and(|name| listed.contains(&name))
        }
        _ => false,
    }
}

fn check_nil_fields(table: TableConstructor<'_>, listed: &HashSet<String>, diags: &mut Vec<WowDiagnostic>) {
    if !is_listed(table.syntax(), listed) { return; }
    let values: Vec<Expression<'_>> = table.fields().iter().filter_map(|f| match f.kind() {
        Some(FieldKind::Positional(value)) => Some(value),
        _ => None,
    }).collect();
    let Some(last) = values.iter().rposition(|v| !matches!(v, Expression::Literal(l) if l.is_nil())) else { return };
    for value in &values[..last] {
        if matches!(value, Expression::Literal(l) if l.is_nil()) {
            emit(&super::NIL_IN_LIST, diags, "'ipairs' stops at this nil, and '#' may count up to it or past it", value.syntax());
        }
    }
}

/// A comparator that is true for equal elements makes the sort run past the
/// list's ends.
fn check_sort(call: FunctionCall<'_>, diags: &mut Vec<WowDiagnostic>) {
    if !["table.sort", "sort"].contains(&callee(call).as_str()) { return; }
    let args = call.arguments().map(|a| a.expressions()).unwrap_or_default();
    let Some(Expression::Function(comparator)) = args.get(1) else { return };
    let Some(block) = comparator.block() else { return };
    for node in running(block.syntax()).into_iter().filter(|n| n.kind() == SyntaxKind::ReturnStatement) {
        let Some(mut value) = crate::ast::Return::cast(node).and_then(|r| r.expression_list()?.expressions().first().copied()) else { continue };
        loop {
            value = match value {
                Expression::GroupedExpression(g) => match g.get_expression() { Some(inner) => inner, None => break },
                Expression::BinaryExpression(b) if matches!(b.kind(), Operator::And | Operator::Or) => match b.get_terms().last() {
                    Some(last) => *last,
                    None => break,
                },
                _ => break,
            };
        }
        if let Expression::BinaryExpression(b) = value && let Some(strict) = match b.kind() {
            Operator::LessThanOrEquals => Some("<"),
            Operator::GreaterThanOrEquals => Some(">"),
            _ => None,
        } {
            emit(
                &super::INVALID_SORT_COMPARATOR, diags,
                format!("a comparator must be false for equal elements, or sorting can error; use '{strict}'"), value.syntax(),
            );
        }
    }
}

/// A function that calls itself before anything could stop it.
fn check_recursion(func: FunctionDefinition<'_>, diags: &mut Vec<WowDiagnostic>) {
    let (Some(name), Some(block)) = (
        func.identifier().map(|i| code(i.syntax()).concat()).or_else(|| func.name()), func.block(),
    ) else { return };
    let own_params = func.params().map(|p| p.parameters()).unwrap_or_default();
    // `function Obj:Update()` calls itself as `self:Update()`, too.
    let (base, method) = name.rsplit_once(':').map_or((name.as_str(), None), |(base, method)| (base, Some(method)));
    let root = base.split(['.', '[']).next().unwrap_or(base);
    if own_params.iter().any(|p| p == root) || redeclares(block.syntax(), root) { return; }
    // `function f() f = make() return f() end` replaces itself.
    if running(block.syntax()).into_iter().filter_map(Assign::cast)
        .any(|a| a.variable_list().is_some_and(|l| l.identifiers().iter().any(|t| {
            let target = code(t.syntax()).concat();
            target == name || target == root || method.is_some_and(|m| target == format!("{base}.{m}") || target == format!("self.{m}"))
        })))
    {
        return;
    }
    let names = match method {
        Some(method) => vec![name.clone(), format!("{base}.{method}"), format!("self:{method}")],
        None => vec![name.clone()],
    };
    for statement in block.statements() {
        match statement {
            Statement::FunctionDefinition(_) => continue,
            Statement::If(_) | Statement::While(_) | Statement::Repeat(_) | Statement::ForCountLoop(_)
            | Statement::ForInLoop(_) | Statement::Do(_) => {
                if leaves(statement.syntax()) { return; }
                continue;
            }
            _ => {}
        }
        if let Some(call) = unconditional_calls(statement.syntax()).into_iter().find(|c| names.contains(&callee(*c))) {
            emit(&super::INFINITE_RECURSION, diags, format!("'{name}' always calls itself here, so it never ends"), call.syntax());
            return;
        }
        if leaves(statement.syntax()) { return; }
    }
}

/// The calls that run whenever `node` does, so not those after an `and` or `or`.
fn unconditional_calls<'a>(node: SyntaxNode<'a>) -> Vec<FunctionCall<'a>> {
    let mut calls: Vec<FunctionCall<'a>> = FunctionCall::cast(node).into_iter().collect();
    let lazy = BinaryExpression::cast(node).is_some_and(|b| matches!(b.kind(), Operator::And | Operator::Or));
    let children = node.children().filter(|c| c.kind() != SyntaxKind::FunctionDefinition).take(if lazy { 1 } else { usize::MAX });
    for child in children {
        calls.extend(ensure_sufficient_stack(|| unconditional_calls(child)));
    }
    calls
}
