//! Snippet completions that write code around what's typed: postfix snippets
//! (`frame@ipairs` becomes a loop over `frame`) and whole statements offered for a
//! keyword (`for` → `for .. in pairs`).

use super::*;

use lsp_types::{CompletionItem, CompletionItemKind, InsertTextFormat};

/// The character between an expression and the postfix snippet applied to it.
const POSTFIX: u8 = b'@';

/// The kind of expression a postfix snippet stands behind.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Subject {
    /// A name or chain of names: `foo`, `foo.bar`.
    Names,
    /// A chain with an index or call in it: `foo[1]`, `foo().bar`.
    Access,
    Call,
    Table,
}

/// Snippet syntax reads `$`, `}` and `\` in inserted source as its own.
fn escape(source: &str) -> String {
    source.replace('\\', "\\\\").replace('$', "\\$").replace('}', "\\}")
}

/// What `snippet` reads as once inserted, to show beside the item.
fn preview(snippet: &str) -> String {
    let mut out = String::new();
    let mut chars = snippet.chars().peekable();
    let mut in_placeholder = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '$' => {
                let braced = chars.next_if_eq(&'{').is_some();
                while chars.next_if(char::is_ascii_digit).is_some() {}
                if braced {
                    in_placeholder = chars.next_if_eq(&':').is_some();
                    if !in_placeholder { chars.next_if_eq(&'}'); }
                }
            }
            '}' if in_placeholder => in_placeholder = false,
            _ => out.push(c),
        }
    }
    out
}

fn snippet_item(label: &str, snippet: String, filter_text: String, sort_text: String, range: (u32, u32)) -> CompletionItem {
    CompletionItem {
        label: label.to_string(),
        kind: Some(CompletionItemKind::SNIPPET),
        documentation: Some(lsp_types::Documentation::MarkupContent(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::Markdown,
            value: format!("```lua\n{}\n```", preview(&snippet)),
        })),
        filter_text: Some(filter_text),
        sort_text: Some(sort_text),
        insert_text: Some(snippet),
        insert_text_format: Some(InsertTextFormat::SNIPPET),
        data: Some(serde_json::json!({ (DATA_REPLACE_START): range.0, (DATA_REPLACE_END): range.1 })),
        ..CompletionItem::default()
    }
}

/// The snippets for `foo@`, or `None` when the cursor isn't after an expression and `@`.
pub(super) fn postfix_completions(tree: &SyntaxTree, offset: u32, source: &str) -> Option<Vec<CompletionItem>> {
    let typed_start = word_start(source, offset);
    let at = typed_start.checked_sub(1).filter(|&i| source.as_bytes()[i as usize] == POSTFIX)?;
    let typed = &source[typed_start as usize..offset as usize];
    let (start, subject) = postfix_subject(tree, at)?;
    let expr = &source[start as usize..at as usize];
    // Clients only take an edit replacing text of the cursor's line.
    if expr.contains('\n') { return None; }

    let items = postfix_snippets(tree, at, source, expr, subject);
    Some(items.into_iter().enumerate()
        .filter(|(_, (key, _))| key.starts_with(typed))
        .map(|(i, (key, snippet))| {
            // Clients match what's replaced, `foo@ip`, against the filter text.
            let filter = format!("{expr}@{key}");
            snippet_item(key, snippet, filter, format!("{i:02}"), (start, offset))
        })
        .collect())
}

fn word_start(source: &str, offset: u32) -> u32 {
    let bytes = source.as_bytes();
    let mut start = offset as usize;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    start as u32
}

/// Whether the bracket `node` opens, if any, is closed: `foo(a@` is inside the call.
fn is_closed(node: SyntaxNode<'_>) -> bool {
    let has = |kind| node.children_with_tokens().any(|c| c.as_token().is_some_and(|t| t.kind() == kind));
    (!has(SyntaxKind::LeftBracket) || has(SyntaxKind::RightBracket))
        && (!has(SyntaxKind::LeftSquareBracket) || has(SyntaxKind::RightSquareBracket))
        && (!has(SyntaxKind::LeftCurlyBracket) || has(SyntaxKind::RightCurlyBracket))
}

/// The longest expression ending at `end`: where it starts, and its kind.
fn postfix_subject(tree: &SyntaxTree, end: u32) -> Option<(u32, Subject)> {
    let token = SyntaxNode::new_root(tree).token_at_offset(TextSize::from(end.checked_sub(1)?)).right_biased()?;
    if u32::from(token.text_range().end()) != end { return None; }
    let node = token.ancestors()
        .take_while(|n| u32::from(n.text_range().end()) == end && is_closed(*n))
        .filter(|n| n.kind().is_identifier() || matches!(n.kind(), SyntaxKind::FunctionCall | SyntaxKind::TableConstructor))
        .last()?;
    let plain = |n: SyntaxNode<'_>| matches!(n.kind(), SyntaxKind::NameRef | SyntaxKind::DotAccess);
    let has_args = node.children().any(|c| c.kind() == SyntaxKind::ArgumentList);
    let subject = match node.kind() {
        SyntaxKind::TableConstructor => Subject::Table,
        SyntaxKind::FunctionCall => Subject::Call,
        SyntaxKind::MethodCall if has_args => Subject::Call,
        _ if node.descendants().all(plain) => Subject::Names,
        _ => Subject::Access,
    };
    Some((u32::from(node.text_range().start()), subject))
}

/// Every snippet that applies to `expr`, which ends at `end`.
fn postfix_snippets(tree: &SyntaxTree, end: u32, source: &str, expr: &str, subject: Subject) -> Vec<(&'static str, String)> {
    let e = escape(expr);
    let mut all: Vec<(&'static str, String)> = Vec::new();
    // `foo:bar` alone isn't an expression; only a call of it is.
    let bare_method = subject != Subject::Call && subject != Subject::Table
        && SyntaxNode::new_root(tree).token_at_offset(TextSize::from(end - 1)).right_biased()
            .and_then(|t| t.parent())
            .is_some_and(|n| n.kind() == SyntaxKind::MethodCall);

    if subject == Subject::Names {
        all.push(("function", format!("function {e}($1)\n\t$0\nend")));
        if let Some((table, name)) = expr.rsplit_once('.') {
            all.push(("method", format!("function {}:{}($1)\n\t$0\nend", escape(table.trim()), escape(name.trim()))));
        }
    }
    if bare_method {
        if let Some((table, name)) = expr.rsplit_once(':') && !table.contains(['(', '[', ':']) {
            all.push(("method", format!("function {}:{}($1)\n\t$0\nend", escape(table.trim()), escape(name.trim()))));
        }
        all.push(("ifcall", format!("if {} then {e}($1) end$0", escape(&expr.replacen(':', ".", 1)))));
        return all;
    }
    if subject == Subject::Call {
        // Calling a method through `pcall` needs the method and its receiver apart.
        if let Some((callee, args)) = call_parts(tree, end, source) {
            let (callee, args) = (escape(callee), escape(args));
            let rest = if args.is_empty() { String::new() } else { format!(", {args}") };
            all.push(("pcall", format!("pcall({callee}{rest})$0")));
            all.push(("xpcall", format!("xpcall({callee}, ${{1:geterrorhandler()}}{rest})$0")));
            all.push(("ifcall", format!("if {callee} then {e} end$0")));
        }
    } else if subject != Subject::Table {
        all.push(("pcall", format!("pcall({e}$1)$0")));
        all.push(("xpcall", format!("xpcall({e}, ${{1:geterrorhandler()}}$2)$0")));
        all.push(("ifcall", format!("if {e} then {e}($1) end$0")));
    }
    all.push(("local", format!("local $1 = {e}$0")));
    all.push(("ipairs", format!("for ${{1:i}}, ${{2:v}} in ipairs({e}) do\n\t$0\nend")));
    all.push(("pairs", format!("for ${{1:k}}, ${{2:v}} in pairs({e}) do\n\t$0\nend")));
    all.push(("unpack", format!("unpack({e})$0")));
    if subject != Subject::Table {
        all.push(("insert", format!("table.insert({e}, $1)$0")));
        all.push(("remove", format!("table.remove({e}$1)$0")));
    }
    all.push(("concat", format!("table.concat({e}$1)$0")));
    if matches!(subject, Subject::Names | Subject::Access) {
        all.push(("++", format!("{e} = {e} + 1$0")));
        all.push(("++?", format!("{e} = ({e} or 0) + 1$0")));
    }
    all
}

/// The function called and the arguments, as written, of the call ending at `end`.
/// `None` for a method call.
fn call_parts<'s>(tree: &SyntaxTree, end: u32, source: &'s str) -> Option<(&'s str, &'s str)> {
    let call = SyntaxNode::new_root(tree).token_at_offset(TextSize::from(end - 1)).right_biased()?
        .ancestors()
        .take_while(|n| u32::from(n.text_range().end()) == end)
        .filter(|n| n.kind() == SyntaxKind::FunctionCall)
        .last()?;
    let args = call.children().find(|c| c.kind() == SyntaxKind::ArgumentList)?.text_range();
    let callee = source[u32::from(call.text_range().start()) as usize..u32::from(args.start()) as usize].trim();
    let args = source[u32::from(args.start()) as usize..u32::from(args.end()) as usize].trim();
    let args = args.strip_prefix('(').and_then(|a| a.strip_suffix(')')).unwrap_or(args).trim();
    Some((callee, args))
}

/// What keywords expand to where a statement can start.
const STATEMENTS: &[(&str, &str, &str)] = &[
    ("do", "do .. end", "do\n\t$0\nend"),
    ("elseif", "elseif .. then", "elseif $1 then\n\t$0"),
    ("for", "for .. ipairs", "for ${1:index}, ${2:value} in ipairs(${3:t}) do\n\t$0\nend"),
    ("for", "for .. pairs", "for ${1:key}, ${2:value} in pairs(${3:t}) do\n\t$0\nend"),
    ("for", "for i = ..", "for ${1:i} = ${2:1}, ${3:10} do\n\t$0\nend"),
    ("function", "function ()", "function $1($2)\n\t$0\nend"),
    ("if", "if .. then", "if $1 then\n\t$0\nend"),
    ("local", "local function", "local function $1($2)\n\t$0\nend"),
    ("repeat", "repeat .. until", "repeat\n\t$0\nuntil $1"),
    ("while", "while .. do", "while ${1:true} do\n\t$0\nend"),
];

/// The statements the keyword typed from `prefix_start` to `offset` may begin, or
/// the function it may be inside an expression.
pub(super) fn keyword_snippets(tree: &SyntaxTree, prefix_start: usize, offset: u32, source: &str) -> Vec<CompletionItem> {
    let prefix = &source[prefix_start..offset as usize];
    if prefix.is_empty() { return Vec::new(); }
    let item = |keyword: &str, label: &str, snippet: &str| {
        snippet_item(label, snippet.to_string(), keyword.to_string(), format!("0{keyword}~{label}"), (prefix_start as u32, offset))
    };
    let Some(node) = SyntaxNode::new_root(tree).token_at_offset(TextSize::from(prefix_start as u32)).right_biased() else {
        return Vec::new();
    };
    if !starts_statement(node) {
        // After `.` or in a parameter list nothing is an expression either.
        let is_value = previous_code(node).is_none_or(|p| !matches!(p.kind(), SyntaxKind::Dot | SyntaxKind::Colon | SyntaxKind::FunctionKeyword | SyntaxKind::LocalKeyword));
        return if is_value && "function".starts_with(prefix) {
            vec![item("function", "function ()", "function($1)\n\t$0\nend")]
        } else {
            Vec::new()
        };
    }
    let in_if = node.ancestors().any(|n| n.kind() == SyntaxKind::IfChain);
    STATEMENTS.iter()
        .filter(|(keyword, ..)| keyword.starts_with(prefix))
        // Typed out, these take Enter: accepting a completion instead would be a surprise.
        .filter(|(keyword, ..)| *keyword != prefix || !matches!(*keyword, "do" | "repeat"))
        .filter(|(keyword, ..)| *keyword != "elseif" || in_if)
        .map(|(keyword, label, snippet)| item(keyword, label, snippet))
        .collect()
}

fn previous_code(token: SyntaxToken<'_>) -> Option<SyntaxToken<'_>> {
    let mut previous = token.prev_token();
    while let Some(p) = previous && p.kind().is_trivia() {
        previous = p.prev_token();
    }
    previous
}

/// Whether a statement can start at `token`.
fn starts_statement(token: SyntaxToken<'_>) -> bool {
    use SyntaxKind as SK;
    let Some(previous) = previous_code(token) else { return true };
    let ends_statement = matches!(
        previous.kind(),
        SK::ThenKeyword | SK::DoKeyword | SK::ElseKeyword | SK::RepeatKeyword | SK::EndKeyword | SK::BreakKeyword
            | SK::Semicolon | SK::Name | SK::Number | SK::String | SK::RightBracket | SK::RightSquareBracket
            | SK::RightCurlyBracket | SK::NilKeyword | SK::TrueKeyword | SK::FalseKeyword | SK::TripleDot
    );
    ends_statement && token.ancestors()
        .find(|n| matches!(n.kind(), SK::Block | SK::TableConstructor | SK::ArgumentList | SK::ParameterList | SK::GroupedExpression | SK::BracketAccess | SK::Condition))
        .is_none_or(|n| n.kind() == SK::Block)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The items at `|`, as (label, the text with the item inserted and previewed).
    fn items(text: &str, of: fn(&SyntaxTree, u32, &str) -> Vec<CompletionItem>) -> Vec<(String, String)> {
        let offset = text.find('|').unwrap();
        let source = text.replacen('|', "", 1);
        let tree = crate::syntax::parser::parse(&source);
        of(&tree, offset as u32, &source).into_iter().map(|item| {
            let data = item.data.unwrap();
            let at = |key| data.get(key).unwrap().as_u64().unwrap() as usize;
            let mut result = source.clone();
            result.replace_range(at(DATA_REPLACE_START)..at(DATA_REPLACE_END), &preview(&item.insert_text.unwrap()));
            (item.label, result)
        }).collect()
    }

    fn postfix(text: &str) -> Vec<(String, String)> {
        items(text, |tree, offset, source| postfix_completions(tree, offset, source).unwrap_or_default())
    }

    fn keywords(text: &str) -> Vec<(String, String)> {
        items(text, |tree, offset, source| keyword_snippets(tree, word_start(source, offset) as usize, offset, source))
    }

    fn labels(items: &[(String, String)]) -> Vec<&str> {
        items.iter().map(|(label, _)| label.as_str()).collect()
    }

    #[track_caller]
    fn expands(text: &str, label: &str, expected: &str) {
        let all = postfix(text);
        let found = all.iter().find(|(l, _)| l == label).unwrap_or_else(|| panic!("no `{label}` in {all:?}"));
        assert_eq!(found.1, expected);
    }

    #[test]
    fn postfix_wraps_the_expression() {
        expands("frames@|", "ipairs", "for i, v in ipairs(frames) do\n\t\nend");
        expands("ns.frames@pai|", "pairs", "for k, v in pairs(ns.frames) do\n\t\nend");
        expands("ns.Run@|", "function", "function ns.Run()\n\t\nend");
        expands("ns.Run@|", "method", "function ns:Run()\n\t\nend");
        expands("ns:Run@|", "method", "function ns:Run()\n\t\nend");
        expands("ns:Run@|", "ifcall", "if ns.Run then ns:Run() end");
        expands("Load(1, a)@|", "pcall", "pcall(Load, 1, a)");
        expands("Load()@|", "xpcall", "xpcall(Load, geterrorhandler())");
        expands("Load(1)@|", "ifcall", "if Load then Load(1) end");
        expands("t[1]@|", "++?", "t[1] = (t[1] or 0) + 1");
        expands("foo(a + b.c@con|)", "concat", "foo(a + table.concat(b.c))");
        expands("foo({ 1, 2 }@|)", "unpack", "foo(unpack({ 1, 2 }))");
    }

    #[test]
    fn postfix_offers_what_applies() {
        assert_eq!(labels(&postfix("frames@p|")), ["pcall", "pairs"]);
        assert_eq!(labels(&postfix("obj:Load()@p|")), ["pairs"], "pcall can't call a method as written");
        assert!(!labels(&postfix("t[1]@|")).contains(&"function"));
        assert!(postfix("local x = 1@|").is_empty());
        assert!(postfix("-- frames@|").is_empty());
        assert!(postfix("@|").is_empty());
        assert!(postfix("foo(\n1)@|").is_empty(), "spans lines");
    }

    /// The inserted source holds characters snippet syntax gives a meaning.
    #[test]
    fn postfix_escapes_the_source() {
        expands(r#"t["$1}\n"]@|"#, "unpack", r#"unpack(t["$1}\n"])"#);
        let tree = crate::syntax::parser::parse("t[\"$1\"]@");
        let items = postfix_completions(&tree, 8, "t[\"$1\"]@").unwrap();
        let unpack = items.iter().find(|i| i.label == "unpack").unwrap();
        assert_eq!(unpack.insert_text.as_deref(), Some("unpack(t[\"\\$1\"])$0"));
        assert_eq!(unpack.filter_text.as_deref(), Some("t[\"$1\"]@unpack"));
    }

    #[test]
    fn keywords_expand_to_statements() {
        let all = keywords("fo|");
        assert_eq!(labels(&all), ["for .. ipairs", "for .. pairs", "for i = .."]);
        assert_eq!(all[2].1, "for i = 1, 10 do\n\t\nend");
        assert_eq!(labels(&keywords("if a then\n    wh|\nend")), ["while .. do"]);
        assert_eq!(labels(&keywords("foo()\nif|")), ["if .. then"]);
        assert_eq!(labels(&keywords("local x = 1\nlo|")), ["local function"]);
        assert_eq!(labels(&keywords("if a then\n    x()\nelsei|\nend")), ["elseif .. then"]);
        assert!(keywords("elsei|").is_empty());
        // `while x do` and Enter: the typed keyword stays as it is.
        assert!(keywords("do|").is_empty());
    }

    #[test]
    fn values_expand_to_functions_only() {
        assert_eq!(keywords("local f = func|"), [("function ()".to_string(), "local f = function()\n\t\nend".to_string())]);
        assert_eq!(labels(&keywords("foo(fu|)")), ["function ()"]);
        assert!(keywords("foo(wh|)").is_empty());
        assert!(keywords("local t = {\n    fo|\n}").is_empty());
    }
}
