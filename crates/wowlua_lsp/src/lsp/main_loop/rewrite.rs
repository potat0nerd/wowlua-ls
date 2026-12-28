//! Code actions that rewrite code in place: quick fixes for syntax from other
//! languages and for code that reads differently from how it parses, swapping
//! arguments, and turning JSON into a table.

use super::*;
use crate::ast::{Assign, Expression};
use crate::syntax::TokenAtOffset;

fn offset_at(text: &str, position: Position) -> usize {
    crate::lsp::lsp_position_to_offset(text, position.line, position.character, use_utf8()) as usize
}

fn edit_at(text: &str, start: usize, end: usize, new_text: impl Into<String>) -> lsp_types::TextEdit {
    let numbers = crate::lsp::SafeLinePositions::new(text);
    lsp_types::TextEdit { range: numbers.lsp_range(start, end, use_utf8()), new_text: new_text.into() }
}

/// Where the code before `offset` ends, its trailing whitespace and comments
/// left out.
fn code_end_before(tree: &SyntaxTree, offset: usize) -> Option<usize> {
    crate::syntax::SyntaxNode::new_root(tree).descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia())
        .map(|t| u32::from(t.text_range().end()) as usize)
        .take_while(|&end| end <= offset)
        .last()
}

/// The expression `code` starts with, as Lua reads it: its range, and whether it's an
/// operation, of which an operator put before it would take the first operand alone.
/// `None` where `code` doesn't start with one complete expression.
fn leading_expression(code: &str) -> Option<(std::ops::Range<usize>, bool)> {
    const TARGET: &str = "_=";
    let source = format!("{TARGET}{code}");
    let tree = parse_lua(&source);
    let assign = crate::syntax::SyntaxNode::new_root(&tree).descendants().find_map(Assign::cast)?;
    let values = assign.expression_list()?.expressions();
    let [value] = values.as_slice() else { return None };
    let tokens: Vec<_> = value.syntax().descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia())
        .collect();
    // Lua won't load a call whose `(` starts a line: that's the next statement.
    let next_statement = tokens.windows(2).find_map(|pair| {
        let (end, paren) = (u32::from(pair[0].text_range().end()) as usize, u32::from(pair[1].text_range().start()) as usize);
        let callable = matches!(pair[0].kind(), SyntaxKind::Name | SyntaxKind::String
            | SyntaxKind::RightBracket | SyntaxKind::RightSquareBracket | SyntaxKind::RightCurlyBracket);
        (pair[1].kind() == SyntaxKind::LeftBracket && callable && source.get(end..paren)?.contains('\n')).then_some(end)
    });
    if let Some(end) = next_statement {
        return leading_expression(source.get(TARGET.len()..end)?);
    }
    let (first, last) = (tokens.first()?, tokens.last()?);
    let range = u32::from(first.text_range().start()) as usize..u32::from(last.text_range().end()) as usize;
    // Whatever follows it, the value itself has to be whole.
    if !parse_lua(&format!("{TARGET}({}\n)", source.get(range.clone())?)).errors.is_empty() {
        return None;
    }
    let operation = matches!(value, Expression::BinaryExpression(_) | Expression::UnaryExpression(_));
    Some((range.start - TARGET.len()..range.end - TARGET.len(), operation))
}

/// Whether a `,` can go between two tokens of a table constructor: whether an entry can
/// end with `before`, and one start with `after`.
fn separates_entries(before: SyntaxKind, after: SyntaxKind) -> bool {
    let is_value = |kind| matches!(kind, SyntaxKind::Name | SyntaxKind::String | SyntaxKind::Number | SyntaxKind::TripleDot
        | SyntaxKind::NilKeyword | SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword);
    (is_value(before) || matches!(before, SyntaxKind::RightBracket | SyntaxKind::RightCurlyBracket
        | SyntaxKind::RightSquareBracket | SyntaxKind::EndKeyword))
        && (is_value(after) || matches!(after, SyntaxKind::LeftBracket | SyntaxKind::LeftCurlyBracket
            | SyntaxKind::LeftSquareBracket | SyntaxKind::Minus | SyntaxKind::Hash | SyntaxKind::NotKeyword
            | SyntaxKind::FunctionKeyword))
}

/// Whether adding `word` (`then`, `do` or `,`) before `at`, where the parser misses it,
/// leaves code Lua can read on from there.
fn can_add(word: &str, tree: &SyntaxTree, at: usize) -> bool {
    let tokens: Vec<(usize, SyntaxKind)> = crate::syntax::SyntaxNode::new_root(tree).descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia())
        .map(|t| (u32::from(t.text_range().start()) as usize, t.kind()))
        .collect();
    let (before, following) = tokens.split_at(tokens.partition_point(|&(start, _)| start < at));
    if word == "," {
        return before.last().zip(following.first()).is_some_and(|(before, after)| separates_entries(before.1, after.1));
    }
    // `if a b then`: the word is there, and what's before it is wrong.
    !matches!(
        following.iter().map(|&(_, kind)| kind).find(|kind| matches!(kind, SyntaxKind::Assign | SyntaxKind::Semicolon) || kind.is_keyword()
            && !matches!(kind, SyntaxKind::AndKeyword | SyntaxKind::OrKeyword | SyntaxKind::NotKeyword
                | SyntaxKind::NilKeyword | SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword)),
        Some(SyntaxKind::ThenKeyword | SyntaxKind::DoKeyword)
    )
}

/// Quick fixes for a `syntax` error whose cause is another language's spelling.
pub(super) fn syntax_error_fix(
    uri: &lsp_types::Uri,
    text: &str,
    diag: &lsp_types::Diagnostic,
    tree: &SyntaxTree,
) -> Option<CodeAction> {
    let at = offset_at(text, diag.range.start);
    let rest = text.get(at..)?;
    let before = &text[..at];
    let replace = |found: &str, new: &str| Some((format!("Replace `{found}` with `{}`", new.trim()), edit_at(text, at, at + found.len(), new)));
    let expected = diag.message.strip_prefix("expected `").and_then(|m| m.split_once('`')).map(|(word, _)| word);

    // Wherever an operator of another language is, the parser stops there with
    // several errors: the fix goes with the one that isn't about a missing word.
    let operator = ["!=", "&&", "||", "//", "/*", "!", "++", "+=", "-=", "*=", "/=", "..="].into_iter().find(|op| rest.starts_with(op));
    let fix = match operator {
        _ if diag.message != "unexpected token" && expected.is_none() => None,
        Some(_) if expected.is_some() => None,
        Some("!=") => replace("!=", "~="),
        Some("&&") => replace("&&", "and"),
        Some("||") => replace("||", "or"),
        Some("!") => replace("!", "not "),
        Some("//") => replace("//", "--"),
        Some("/*") => {
            let end = at + rest.find("*/")?;
            let body = text.get(at + 2..end)?;
            // Text with `]]` in it needs a longer bracket.
            let level = (0..).map(|n| "=".repeat(n)).find(|eq| !body.contains(&format!("]{eq}]")))?;
            Some(("Replace `/* */` with `--[[ ]]`".to_string(), edit_at(text, at, end + 2, format!("--[{level}[{body}]{level}]"))))
        }
        Some(op) => {
            // `x += 1`: only a name or a chain of them can be repeated safely.
            let line = before.rsplit('\n').next()?;
            let target = line.trim();
            let simple = !target.is_empty() && target.split('.').all(|part| {
                part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !part.starts_with(|c: char| c.is_ascii_digit()) && !part.is_empty()
            });
            if !simple { return None; }
            let target_end = line.trim_end().len() + (at - line.len());
            if op == "++" {
                Some(("Replace `++` with an assignment".to_string(), edit_at(text, target_end, at + 2, format!(" = {target} + 1"))))
            } else {
                let after = at + op.len();
                let (range, operation) = leading_expression(&text[after..])?;
                let value = text.get(after + range.start..after + range.end)?;
                // `x -= a - b` takes all of `a - b` away.
                let value_text = if operation { format!("({value})") } else { value.to_string() };
                let sign = &op[..op.len() - 1];
                Some((format!("Replace `{op}` with an assignment"),
                    edit_at(text, target_end, after + range.end, format!(" = {target} {sign} {value_text}"))))
            }
        }
        None if rest.starts_with("==") && expected.is_none() => {
            let statement = before.rsplit('\n').next()?.trim_start();
            if !statement.starts_with("local ") { return None; }
            replace("==", "=")
        }
        None if rest.starts_with('=') && !rest.starts_with("==") && expected == Some("then") => replace("=", "=="),
        None => {
            let word = expected.filter(|word| matches!(*word, "then" | "do" | ",") && can_add(word, tree, at))?;
            let end = code_end_before(tree, at)?;
            let space = if word == "," { "" } else { " " };
            Some((format!("Add `{word}`"), edit_at(text, end, end, format!("{space}{word}"))))
        }
    };
    let (title, edit) = fix?;
    Some(quickfix(uri, diag, title, edit))
}

fn quickfix(uri: &lsp_types::Uri, diag: &lsp_types::Diagnostic, title: String, edit: lsp_types::TextEdit) -> CodeAction {
    CodeAction {
        title,
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(vec![diag.clone()]),
        edit: Some(single_file_edit(uri, vec![edit])),
        is_preferred: Some(true),
        ..Default::default()
    }
}

/// Quick fix for `newline-call`: end the line above.
pub(super) fn newline_call_fix(
    uri: &lsp_types::Uri,
    text: &str,
    diag: &lsp_types::Diagnostic,
    tree: &SyntaxTree,
) -> Option<CodeAction> {
    let end = code_end_before(tree, offset_at(text, diag.range.start))?;
    Some(quickfix(uri, diag, "End the line above with `;`".to_string(), edit_at(text, end, end, ";")))
}

/// Quick fix for `ambiguity-1`: parentheses around the `or`, as the message has it.
pub(super) fn or_default_fix(uri: &lsp_types::Uri, text: &str, diag: &lsp_types::Diagnostic) -> Option<CodeAction> {
    let meant = diag.message.split_once("did you mean '")?.1.strip_suffix("'?")?;
    let (start, end) = (offset_at(text, diag.range.start), offset_at(text, diag.range.end));
    let inner = meant.strip_prefix('(')?.strip_suffix(')')?;
    // The `or` operands are next to each other in the code too.
    let whole = text.get(start..end)?;
    let at = start + whole.find(inner)?;
    Some(quickfix(uri, diag, format!("Change to `{meant}`"), edit_at(text, at, at + inner.len(), meant)))
}

/// Swap the argument or parameter at `offset` with the next one, or the last one
/// with the one before it.
pub(super) fn swap_argument_action(uri: &lsp_types::Uri, text: &str, offset: usize, tree: &SyntaxTree) -> Option<CodeAction> {
    let token = match crate::syntax::SyntaxNode::new_root(tree).token_at_offset((offset as u32).into()) {
        TokenAtOffset::Single(token) => token,
        TokenAtOffset::Between(left, right) => if right.kind().is_trivia() || matches!(right.kind(), SyntaxKind::Comma | SyntaxKind::RightBracket) { left } else { right },
        TokenAtOffset::None => return None,
    };
    let mut node = token.parent();
    while let Some(n) = node {
        match n.kind() {
            SyntaxKind::ArgumentList | SyntaxKind::ParameterList => break,
            // Inside a function or table that is an argument, it's that code the cursor is on.
            SyntaxKind::Block | SyntaxKind::TableConstructor => return None,
            _ => node = n.parent(),
        }
    }
    let list = node?;
    let what = if list.kind() == SyntaxKind::ParameterList { "parameter" } else { "argument" };

    // The items as the list's commas divide it, without the space around them.
    let mut items: Vec<Option<(usize, usize)>> = vec![None];
    let mut depth_tokens = list.descendants_with_tokens().filter_map(|e| e.into_token());
    let open = depth_tokens.next()?;
    if open.kind() != SyntaxKind::LeftBracket { return None; }
    let mut depth = 0;
    for token in depth_tokens {
        match token.kind() {
            SyntaxKind::RightBracket if depth == 0 => break,
            SyntaxKind::Comma if depth == 0 => {
                items.push(None);
                continue;
            }
            kind if kind.is_trivia() => continue,
            SyntaxKind::LeftBracket | SyntaxKind::LeftCurlyBracket | SyntaxKind::LeftSquareBracket | SyntaxKind::FunctionKeyword => depth += 1,
            SyntaxKind::RightBracket | SyntaxKind::RightCurlyBracket | SyntaxKind::RightSquareBracket => depth -= 1,
            // A function argument's blocks end with as many `end`s as they open.
            SyntaxKind::EndKeyword => depth -= 1,
            SyntaxKind::IfKeyword | SyntaxKind::DoKeyword => depth += 1,
            SyntaxKind::RepeatKeyword => depth += 1,
            SyntaxKind::UntilKeyword => depth -= 1,
            _ => {}
        }
        let range = token.text_range();
        let (start, end) = (u32::from(range.start()) as usize, u32::from(range.end()) as usize);
        let item = items.last_mut()?.get_or_insert((start, end));
        item.1 = end;
    }
    let items: Vec<(usize, usize)> = items.into_iter().collect::<Option<_>>()?;
    let index = items.iter().position(|&(start, end)| offset >= start && offset <= end)?;
    // `...` has to stay last in a parameter list.
    let movable = |&(start, end): &(usize, usize)| what == "argument" || text.get(start..end) != Some("...");
    let (first, second, direction) = match items.get(index + 1).filter(|item| movable(item)) {
        Some(&next) => (items[index], next, "next"),
        None => (*items.get(index.checked_sub(1)?)?, items[index], "previous"),
    };
    if !movable(&items[index]) { return None; }
    let edits = vec![
        edit_at(text, first.0, first.1, text.get(second.0..second.1)?),
        edit_at(text, second.0, second.1, text.get(first.0..first.1)?),
    ];
    Some(CodeAction {
        title: format!("Swap {what} with the {direction} one"),
        kind: Some(CodeActionKind::REFACTOR_REWRITE),
        edit: Some(single_file_edit(uri, edits)),
        ..Default::default()
    })
}

/// Turn selected JSON into the Lua table it describes.
pub(super) fn json_to_lua_action(uri: &lsp_types::Uri, text: &str, range: Range) -> Option<CodeAction> {
    let (start, end) = (offset_at(text, range.start), offset_at(text, range.end));
    let selected = text.get(start..end)?;
    let json = selected.trim();
    let start = start + selected.find(json)?;
    let lua = json_to_lua(json)?;
    Some(CodeAction {
        title: "Convert JSON to a Lua table".to_string(),
        kind: Some(CodeActionKind::REFACTOR_REWRITE),
        edit: Some(single_file_edit(uri, vec![edit_at(text, start, start + json.len(), lua)])),
        ..Default::default()
    })
}

/// `json` as Lua, in its own layout. `None` when it isn't JSON, or is Lua as it is.
fn json_to_lua(json: &str) -> Option<String> {
    if !json.starts_with(['{', '[']) || serde_json::from_str::<serde_json::Value>(json).is_err() {
        return None;
    }
    let mut lua = String::new();
    let mut rest = json;
    while let Some(c) = rest.chars().next() {
        match c {
            '"' => {
                let mut escaped = false;
                let end = 2 + rest[1..].find(|c| {
                    let closes = c == '"' && !escaped;
                    escaped = c == '\\' && !escaped;
                    closes
                })?;
                let value: String = serde_json::from_str(&rest[..end]).ok()?;
                rest = &rest[end..];
                let after = rest.trim_start();
                if let Some(after) = after.strip_prefix(':') {
                    if is_lua_name(&value) {
                        lua.push_str(&value);
                    } else {
                        lua.push('[');
                        push_lua_string(&mut lua, &value);
                        lua.push(']');
                    }
                    lua.push_str(" = ");
                    rest = after.trim_start_matches([' ', '\t']);
                } else {
                    push_lua_string(&mut lua, &value);
                }
                continue;
            }
            '[' => lua.push('{'),
            ']' => lua.push('}'),
            'n' => {
                lua.push_str("nil");
                rest = rest.strip_prefix("null")?;
                continue;
            }
            c => lua.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    (lua != json).then_some(lua)
}

fn is_lua_name(text: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
        "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
    ];
    !text.is_empty()
        && !text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !KEYWORDS.contains(&text)
}

fn push_lua_string(lua: &mut String, value: &str) {
    lua.push('"');
    for c in value.chars() {
        match c {
            '"' => lua.push_str("\\\""),
            '\\' => lua.push_str("\\\\"),
            '\n' => lua.push_str("\\n"),
            '\r' => lua.push_str("\\r"),
            '\t' => lua.push_str("\\t"),
            // Lua 5.1 has decimal escapes only, of up to three digits.
            c if c.is_ascii_control() => lua.push_str(&format!("\\{:03}", c as u32)),
            c => lua.push(c),
        }
    }
    lua.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri() -> lsp_types::Uri {
        "file:///project/a.lua".parse().unwrap()
    }

    fn apply(text: &str, action: CodeAction) -> String {
        let mut edits = action.edit.unwrap().changes.unwrap().remove(&uri()).unwrap();
        edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
        let mut out = text.to_string();
        for edit in edits {
            let (start, end) = (offset_at(text, edit.range.start), offset_at(text, edit.range.end));
            out.replace_range(start..end, &edit.new_text);
        }
        out
    }

    /// Each fix the syntax errors of `text` offer, applied on its own.
    fn fixed(text: &str) -> Vec<String> {
        let tree = parse_lua(text);
        let numbers = crate::lsp::SafeLinePositions::new(text);
        tree.errors.iter().filter_map(|error| {
            let diag = lsp_types::Diagnostic {
                range: numbers.lsp_range(error.start as usize, error.end as usize, use_utf8()),
                message: error.message.clone(),
                ..Default::default()
            };
            Some(apply(text, syntax_error_fix(&uri(), text, &diag, &tree)?))
        }).collect()
    }

    #[test]
    fn other_languages_operators() {
        assert_eq!(fixed("if a != b then end\n"), ["if a ~= b then end\n"]);
        assert_eq!(fixed("if a && b then end\n"), ["if a and b then end\n"]);
        assert_eq!(fixed("if !a then end\n"), ["if not a then end\n"]);
        assert_eq!(fixed("if a = b then end\n"), ["if a == b then end\n"]);
        assert_eq!(fixed("local x == 1\n"), ["local x = 1\n"]);
        assert_eq!(fixed("// note\n"), ["-- note\n"]);
        assert_eq!(fixed("/* a ]] b */ local x\n"), ["--[=[ a ]] b ]=] local x\n"]);
        assert_eq!(fixed("t.n += 2\n"), ["t.n = t.n + 2\n"]);
        assert_eq!(fixed("n -= a - b -- note\n"), ["n = n - (a - b) -- note\n"]);
        assert_eq!(fixed("n++\n"), ["n = n + 1\n"]);
        // Calling `f` twice isn't the same.
        assert!(fixed("f().n += 2\n").is_empty());
    }

    /// `x += value` takes the value as Lua reads it: past a `--` or `;` in a string, over
    /// several lines, and no further than it goes.
    #[test]
    fn compound_assignment_values() {
        assert_eq!(fixed("s ..= \"b--c\"\n"), ["s = s .. \"b--c\"\n"]);
        assert_eq!(fixed("s ..= \"a;b\" ; print(s)\n"), ["s = s .. \"a;b\" ; print(s)\n"]);
        assert_eq!(fixed("x += 1 y = 2\n"), ["x = x + 1 y = 2\n"]);
        assert_eq!(fixed("x += 1 x += 2\n"), ["x = x + 1 x += 2\n"]);
        assert_eq!(fixed("x -= f(a, -- note\n  b)\n"), ["x = x - f(a, -- note\n  b)\n"]);
        assert_eq!(fixed("x -= a -- note\n  - b\ny = 1\n"), ["x = x - (a -- note\n  - b)\ny = 1\n"]);
        assert_eq!(fixed("x *= -y\n"), ["x = x * (-y)\n"]);
        assert_eq!(fixed("do\n  x += 1 end\n"), ["do\n  x = x + 1 end\n"]);
        // Lua doesn't take a `(` on the next line for a call's.
        assert_eq!(fixed("x += n\n(a or b)()\n"), ["x = x + n\n(a or b)()\n"]);
        // Half-typed.
        assert!(fixed("x +=\n").is_empty());
        assert!(fixed("x += f(\n").is_empty());
        assert!(fixed("x += a +\n").is_empty());
        assert!(fixed("x += 1, 2\n").is_empty());
    }

    /// The fixes are reached from the diagnostics the server publishes.
    #[test]
    fn offered_for_published_diagnostics() {
        let uri = uri();
        let titles = |text: &str| -> Vec<String> {
            let configs = Arc::new(crate::config::ProjectConfigs::default());
            let tree = parse_lua(text);
            let analysis = analyze_lua_parsed(&uri, &Arc::new(PreResolvedGlobals::empty()), &configs, &tree);
            let semantic = crate::diagnostics::run_all(&analysis, &tree);
            let diags = crate::lsp::diagnostics::build_lsp_diagnostics(
                &uri, text, &tree.errors, &semantic, &[], &[], &Default::default(), &Default::default(),
            );
            compute_code_actions(&uri, text, Range::default(), &diags, Some((&tree, &analysis)), None).into_iter()
                .filter_map(|action| match action {
                    CodeActionOrCommand::CodeAction(action) if action.is_preferred == Some(true) => Some(action.title),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(titles("local a, b\nif a != b then a() end\n"), ["Replace `!=` with `~=`"]);
        assert_eq!(titles("local a, b\na = a + b or 0\n"), ["Change to `(b or 0)`"]);
        assert_eq!(titles("local a\na()\n(a)()\n"), ["End the line above with `;`"]);
    }

    #[test]
    fn missing_words() {
        assert_eq!(fixed("if a == 1 -- note\n  f()\nend\n"), ["if a == 1 then -- note\n  f()\nend\n"]);
        assert_eq!(fixed("while a\n  f()\nend\n"), ["while a do\n  f()\nend\n"]);
        assert_eq!(fixed("local t = {\n  a = 1\n  b = 2,\n}\n"), ["local t = {\n  a = 1,\n  b = 2,\n}\n"]);
        assert_eq!(fixed("local t = {\n  { 1 }\n  { 2 },\n}\n"), ["local t = {\n  { 1 },\n  { 2 },\n}\n"]);
        // Nothing a `,` before it would make right.
        assert!(fixed("local t = {\"name\": \"bob\"}\n").is_empty());
        assert!(fixed("local t = { a = 1\nlocal b\n").is_empty());
        // The word is there already.
        assert!(fixed("if a b then f() end\n").is_empty());
        assert!(fixed("while a b do f() end\n").is_empty());
    }

    #[test]
    fn swaps_arguments() {
        let swap = |text: &str| {
            let offset = text.find('^').unwrap();
            let text = text.replace('^', "");
            let tree = parse_lua(&text);
            swap_argument_action(&uri(), &text, offset, &tree).map(|action| apply(&text, action))
        };
        assert_eq!(swap("f(^a, b, c)").as_deref(), Some("f(b, a, c)"));
        assert_eq!(swap("f(a, b, ^c)").as_deref(), Some("f(a, c, b)"));
        assert_eq!(swap("f(^g(1, 2), h)").as_deref(), Some("f(h, g(1, 2))"));
        assert_eq!(swap("f(function(a) if a then for i = 1, 2 do g(a, i) end end end, ^b)").as_deref(),
            Some("f(b, function(a) if a then for i = 1, 2 do g(a, i) end end end)"));
        assert_eq!(swap("local function f(^a, b, ...) end").as_deref(), Some("local function f(b, a, ...) end"));
        assert_eq!(swap("local function f(a, ^b, ...) end").as_deref(), Some("local function f(b, a, ...) end"));
        assert_eq!(swap("f(^a)"), None);
        assert_eq!(swap("f(function() ^g() end, b)"), None);
    }

    #[test]
    fn converts_json() {
        assert_eq!(json_to_lua("{\n  \"a\": [1, null, true],\n  \"b c\": \"x\\u0001\\\"\",\n  \"end\": {}\n}").as_deref(),
            Some("{\n  a = {1, nil, true},\n  [\"b c\"] = \"x\\001\\\"\",\n  [\"end\"] = {}\n}"));
        assert_eq!(json_to_lua("{ a = 1 }"), None);
        assert_eq!(json_to_lua("{}"), None);
        assert_eq!(json_to_lua("1"), None);
    }
}
