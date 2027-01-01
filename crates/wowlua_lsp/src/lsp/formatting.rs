//! Document and range formatting: re-indents lines and normalizes the spaces
//! between tokens.
//!
//! Only whitespace inside a line ever changes. Line breaks stay where the author
//! put them, long strings and comments keep their text, and runs of spaces that
//! line a column up with a neighbouring line are kept. A file with syntax errors
//! isn't formatted, and a result whose code differs from the input is thrown away.

use crate::collections::HashSet;
use crate::syntax::SyntaxKind as SK;
use crate::syntax::parser::parse;
use crate::syntax::tree::{Child, SyntaxTree, Token};

/// How one level of indentation is written, from the client's request.
#[derive(Clone, Copy, Debug)]
pub struct FormatOptions {
    pub tab_size: usize,
    pub insert_spaces: bool,
    /// End the file with a line break if it has none.
    pub insert_final_newline: bool,
}

impl FormatOptions {
    /// The indentation the Lua in `text` has, for when no editor says: tabs, or as many
    /// spaces as the first line of a block is mostly further in by. Four if nothing
    /// shows it.
    pub fn of_lua(text: &str) -> FormatOptions {
        let opens_block = |line: &str| {
            let line = line.trim_end();
            let last_word = line.rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or_default();
            matches!(last_word, "then" | "do" | "else" | "repeat")
                || line.ends_with(['{', '('])
                || line.ends_with(')') && line.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|word| word == "function")
        };
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        let steps = lines.windows(2).filter(|pair| opens_block(pair[0])).map(|pair| (leading_spaces(pair[0]), leading_spaces(pair[1])));
        Self::of_steps(text, steps)
    }

    /// The indentation of `text`, given how many spaces there are before some lines and
    /// before the ones a level further in.
    pub fn of_steps(text: &str, steps: impl Iterator<Item = (usize, usize)>) -> FormatOptions {
        let tabs = text.lines().filter(|line| line.starts_with('\t')).count();
        let spaces = text.lines().filter(|line| line.starts_with("  ")).count();
        let mut counts: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
        for step in steps.filter_map(|(outer, inner)| inner.checked_sub(outer)).filter(|step| (1..=8).contains(step)) {
            *counts.entry(step).or_default() += 1;
        }
        let step = counts.iter().max_by_key(|&(&step, &count)| (count, std::cmp::Reverse(step))).map_or(4, |(&step, _)| step);
        let insert_spaces = tabs <= spaces;
        FormatOptions { tab_size: if insert_spaces { step } else { 4 }, insert_spaces, insert_final_newline: true }
    }
}

pub fn leading_spaces(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// A replacement for the bytes `start..end` of the formatted text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatEdit {
    pub start: usize,
    pub end: usize,
    pub new_text: String,
}

/// Dropping the spaces of one column can leave the next one unaligned, which the
/// following pass then drops, so formatting repeats until nothing changes.
const MAX_PASSES: usize = 8;

/// The edits formatting `text`, at most one per line. `lines` restricts them to an
/// inclusive range of 0-based lines. `None` when the text can't be formatted.
pub fn format_edits(text: &str, options: FormatOptions, lines: Option<(usize, usize)>) -> Option<Vec<FormatEdit>> {
    line_edits(text, &format_text(text, options)?, lines)
}

/// The edits turning `text` into `formatted`, as [`format_edits`] gives them. `None`
/// when one has lines the other doesn't.
pub fn line_edits(text: &str, formatted: &str, lines: Option<(usize, usize)>) -> Option<Vec<FormatEdit>> {
    let mut edits = Vec::new();
    let mut start = 0;
    let mut new_lines = formatted.split_inclusive('\n');
    for (number, old) in text.split_inclusive('\n').enumerate() {
        // Formatting never adds or removes a line.
        let new = new_lines.next()?;
        if old != new && lines.is_none_or(|(first, last)| (first..=last).contains(&number)) {
            edits.push(line_edit(old, new, start));
        }
        start += old.len();
    }
    Some(edits)
}

/// The smallest edit turning `old`, which starts at `offset`, into `new`.
fn line_edit(old: &str, new: &str, offset: usize) -> FormatEdit {
    let prefix: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let (old_rest, new_rest) = (&old[prefix..], &new[prefix..]);
    let suffix: usize = old_rest.chars().rev().zip(new_rest.chars().rev())
        .take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    FormatEdit {
        start: offset + prefix,
        end: offset + old.len() - suffix,
        new_text: new_rest[..new_rest.len() - suffix].to_string(),
    }
}

/// `text` formatted, or `None` when it has syntax errors.
pub fn format_text(text: &str, options: FormatOptions) -> Option<String> {
    let mut current = text.to_string();
    for _ in 0..MAX_PASSES {
        let tree = parse(&current);
        if !tree.errors.is_empty() {
            return None;
        }
        let next = format_pass(&tree, options);
        if next == current {
            break;
        }
        if !same_code(&tree, &parse(&next)) {
            log::error!("formatting would have changed the code; leaving the file as it is");
            return None;
        }
        current = next;
    }
    Some(current)
}

/// Whether two trees hold the same tokens, whitespace aside.
fn same_code(a: &SyntaxTree, b: &SyntaxTree) -> bool {
    fn code(tree: &SyntaxTree) -> impl Iterator<Item = (SK, &str)> {
        tree.all_tokens().iter()
            .filter(|t| t.kind != SK::Whitespace)
            .map(|t| (t.kind, token_text(tree, t).trim_end()))
    }
    b.errors.is_empty()
        && code(a).filter(|(k, _)| *k != SK::Newline).eq(code(b).filter(|(k, _)| *k != SK::Newline))
}

fn token_text<'a>(tree: &'a SyntaxTree, token: &Token) -> &'a str {
    &tree.source()[token.start as usize..token.end as usize]
}

/// Something whose contents are indented: a block from its opening keyword to its
/// `end`, or a pair of brackets.
struct Container {
    /// The line its opening token is on, `None` for the file itself.
    opened_on: Option<usize>,
    is_block: bool,
    /// The line its current statement, argument or field started on.
    item_line: Option<usize>,
    /// Whether the next token starts an argument or field.
    at_item: bool,
}

struct Pass<'a> {
    tree: &'a SyntaxTree,
    /// The start of each line.
    line_starts: Vec<usize>,
    /// Indentation levels of the lines seen so far.
    levels: Vec<usize>,
    containers: Vec<Container>,
    /// Where the first token of each statement is.
    statements: HashSet<u32>,
}

fn format_pass(tree: &SyntaxTree, options: FormatOptions) -> String {
    let source = tree.source();
    let line_starts = std::iter::once(0).chain(source.match_indices('\n').map(|(i, _)| i + 1)).collect::<Vec<_>>();
    let mut pass = Pass {
        tree,
        levels: vec![0; line_starts.len()],
        line_starts,
        containers: vec![Container { opened_on: None, is_block: true, item_line: None, at_item: false }],
        statements: statement_starts(tree),
    };
    let columns = pass.columns();
    let tokens = tree.all_tokens();
    let mut out = String::with_capacity(source.len() + source.len() / 8);
    // The last token written on the current line, and the space after it.
    let mut previous: Option<&Token> = None;
    let mut gap: &str = "";
    for (i, token) in tokens.iter().enumerate() {
        let text = token_text(tree, token);
        match token.kind {
            SK::Whitespace => {
                gap = text;
                continue;
            }
            SK::Newline => {
                out.push_str(text);
                previous = None;
                gap = "";
                continue;
            }
            _ if text.is_empty() => continue,
            _ => {}
        }
        let line = pass.line_of(token.start as usize);
        match previous {
            None => {
                let level = pass.level_of(i, gap, options);
                pass.levels[line] = level;
                if options.insert_spaces {
                    out.extend(std::iter::repeat_n(' ', level * options.tab_size));
                } else {
                    out.extend(std::iter::repeat_n('\t', level));
                }
            }
            Some(previous) => {
                let aligned = || {
                    let column = pass.column_of(token, line);
                    [line.checked_sub(1), Some(line + 1)].into_iter().flatten()
                        .any(|l| columns.get(l).is_some_and(|c| c.contains(&column)))
                };
                out.push_str(&spacing(tree, previous, token, gap, aligned));
            }
        }
        out.push_str(if token.kind == SK::Comment { text.trim_end() } else { text });
        pass.enter(token, line);
        // What follows a long string's last line is on that line.
        let last_line = pass.line_of(token.end as usize - 1);
        for l in line + 1..=last_line {
            pass.levels[l] = pass.levels[line];
        }
        previous = Some(token);
        gap = "";
    }
    if options.insert_final_newline && !out.is_empty() && !out.ends_with('\n') {
        out.push_str(if source.contains("\r\n") { "\r\n" } else { "\n" });
    }
    out
}

/// Where each statement's first token starts.
fn statement_starts(tree: &SyntaxTree) -> HashSet<u32> {
    let mut starts = HashSet::default();
    for block in tree.descendants(tree.root()).filter(|&id| tree.node_kind(id) == SK::Block) {
        for child in tree.node_children(block) {
            starts.insert(match child {
                Child::Node(id) => tree.node(*id).start,
                Child::Token(id) => tree.token(*id).start,
            });
        }
    }
    starts
}

impl Pass<'_> {
    fn line_of(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= offset) - 1
    }

    /// Where `token` is on its line, not counting the line's indentation.
    fn column_of(&self, token: &Token, line: usize) -> usize {
        let before = &self.tree.source()[self.line_starts[line]..token.start as usize];
        before.trim_start().chars().count()
    }

    /// The columns of each line at which a token follows a space.
    fn columns(&self) -> Vec<HashSet<usize>> {
        let mut columns = vec![HashSet::default(); self.line_starts.len()];
        for pair in self.tree.all_tokens().windows(2) {
            if pair[0].kind == SK::Whitespace && !matches!(pair[1].kind, SK::Whitespace | SK::Newline) {
                let line = self.line_of(pair[1].start as usize);
                let column = self.column_of(&pair[1], line);
                if column > 0 {
                    columns[line].insert(column);
                }
            }
        }
        columns
    }

    /// The level of what's directly inside the innermost container.
    fn inside(&self) -> usize {
        self.containers.last().and_then(|c| c.opened_on).map_or(0, |line| self.levels[line] + 1)
    }

    /// The level of the line the innermost container opened on.
    fn outside(&self) -> usize {
        self.containers.last().and_then(|c| c.opened_on).map_or(0, |line| self.levels[line])
    }

    /// The level of a line starting with token `index`, now indented by `existing`.
    fn level_of(&self, index: usize, existing: &str, options: FormatOptions) -> usize {
        let tokens = self.tree.all_tokens();
        let token = &tokens[index];
        if token.kind != SK::Comment {
            return self.level_of_code(index);
        }
        // A comment goes with the code it stands above.
        let Some(next) = (index..tokens.len()).find(|&i| !tokens[i].kind.is_trivia() && tokens[i].end > tokens[i].start) else {
            return self.inside();
        };
        match tokens[next].kind {
            // Above `else`, it may describe the branch that follows.
            SK::ElseKeyword | SK::ElseIfKeyword => {
                let width: usize = existing.chars().map(|c| if c == '\t' { options.tab_size } else { 1 }).sum();
                if width <= self.outside() * options.tab_size { self.outside() } else { self.inside() }
            }
            kind if is_closer(kind) => self.inside(),
            _ => self.level_of_code(next),
        }
    }

    fn level_of_code(&self, index: usize) -> usize {
        let token = &self.tree.all_tokens()[index];
        let Some(container) = self.containers.last() else { return 0 };
        if is_closer(token.kind) || matches!(token.kind, SK::ElseKeyword | SK::ElseIfKeyword | SK::ThenKeyword)
            || (token.kind == SK::DoKeyword && self.parent_kind(token) != SK::DoBlock)
        {
            return self.outside();
        }
        let starts_item = if container.is_block { self.statements.contains(&token.start) } else { container.at_item };
        // Separators may lead the lines instead of ending them.
        let leads_item = !container.is_block && matches!(token.kind, SK::Comma | SK::Semicolon);
        if starts_item || leads_item {
            return self.inside();
        }
        // A line continuing a statement or argument.
        let base = container.item_line.map_or_else(|| self.outside(), |line| self.levels[line]);
        // `local t =` with its table's `{` on the next line.
        if token.kind == SK::LeftCurlyBracket && self.follows_assignment(index) { base } else { base + 1 }
    }

    fn follows_assignment(&self, index: usize) -> bool {
        self.tree.all_tokens()[..index].iter().rev()
            .find(|t| !t.kind.is_trivia())
            .is_some_and(|t| matches!(t.kind, SK::Assign | SK::ReturnKeyword))
    }

    fn parent_kind(&self, token: &Token) -> SK {
        self.tree.node_kind(token.parent_node)
    }

    /// Track what `token`, on `line`, opens, closes or starts.
    fn enter(&mut self, token: &Token, line: usize) {
        if token.kind == SK::Comment {
            return;
        }
        if is_closer(token.kind) {
            if self.containers.len() > 1 {
                self.containers.pop();
            }
            return;
        }
        if let Some(container) = self.containers.last_mut() {
            if container.is_block {
                if self.statements.contains(&token.start) {
                    container.item_line = Some(line);
                }
            } else if std::mem::take(&mut container.at_item) {
                container.item_line = Some(line);
            }
            if !container.is_block && matches!(token.kind, SK::Comma | SK::Semicolon) {
                container.at_item = true;
            }
        }
        let is_block = match token.kind {
            SK::ElseKeyword | SK::ElseIfKeyword => {
                if self.containers.len() > 1 {
                    self.containers.pop();
                }
                true
            }
            SK::FunctionKeyword | SK::IfKeyword | SK::WhileKeyword | SK::ForKeyword | SK::RepeatKeyword => true,
            SK::DoKeyword if self.parent_kind(token) == SK::DoBlock => true,
            SK::LeftBracket | SK::LeftCurlyBracket | SK::LeftSquareBracket => false,
            _ => return,
        };
        self.containers.push(Container { opened_on: Some(line), is_block, item_line: None, at_item: !is_block });
    }
}

fn is_closer(kind: SK) -> bool {
    matches!(kind, SK::EndKeyword | SK::UntilKeyword | SK::RightBracket | SK::RightCurlyBracket | SK::RightSquareBracket)
}

/// The space between two tokens on one line, now `existing`.
fn spacing(tree: &SyntaxTree, previous: &Token, next: &Token, existing: &str, aligned: impl Fn() -> bool) -> String {
    let parent = |token: &Token| tree.node_kind(token.parent_node);
    let at_most_one = || if existing.is_empty() { String::new() } else { " ".to_string() };
    // One space, or as many as keep a column lined up.
    let one = || if existing.len() > 1 && aligned() { existing.to_string() } else { " ".to_string() };
    let none = String::new;

    if next.kind == SK::Comment {
        let text = token_text(tree, next);
        let is_block = text.starts_with("--[[") || text.starts_with("--[=");
        return if existing.is_empty() && !is_block { " ".to_string() } else { existing.to_string() };
    }
    if previous.kind == SK::Comment {
        return existing.to_string();
    }
    // `t[ [[key]] ]`: without the space, the brackets would start a long string.
    if previous.kind == SK::LeftSquareBracket && token_text(tree, next).starts_with('[') {
        return " ".to_string();
    }
    if next.kind == SK::RightSquareBracket && token_text(tree, previous).ends_with(']') && previous.kind == SK::String {
        return " ".to_string();
    }
    let is_unary = |token: &Token| matches!(token.kind, SK::Minus | SK::Hash) && parent(token) == SK::UnaryExpression;
    let is_binary = |token: &Token| parent(token) == SK::BinaryExpression && is_operator(token.kind);
    match (previous.kind, next.kind) {
        (_, SK::Comma | SK::Semicolon | SK::RightBracket | SK::RightSquareBracket | SK::Dot | SK::Colon) => none(),
        (SK::LeftBracket | SK::LeftSquareBracket | SK::Dot | SK::Colon, _) => none(),
        (SK::LeftCurlyBracket, SK::RightCurlyBracket) => none(),
        (SK::Comma | SK::Semicolon, _) => one(),
        (SK::LeftCurlyBracket, _) | (_, SK::RightCurlyBracket) => at_most_one(),
        (_, SK::LeftBracket) if matches!(parent(next), SK::ArgumentList | SK::ParameterList) => none(),
        // An index, not a `[key] = value` field.
        (_, SK::LeftSquareBracket) if parent(next) != SK::Field => none(),
        // `- -x`, as `--x` is a comment.
        (SK::Minus, SK::Minus) if is_unary(previous) => " ".to_string(),
        _ if is_unary(previous) => none(),
        (SK::Assign, _) | (_, SK::Assign) => one(),
        _ if is_binary(previous) || is_binary(next) => one(),
        _ if is_word(previous.kind) && is_word(next.kind) => one(),
        _ if previous.kind.is_keyword() || next.kind.is_keyword() => one(),
        _ => at_most_one(),
    }
}

fn is_operator(kind: SK) -> bool {
    matches!(
        kind,
        SK::Plus | SK::Minus | SK::Asterisk | SK::Slash | SK::Modulo | SK::Hat | SK::DoubleDot
            | SK::EqualsBoolean | SK::NotEqualsBoolean | SK::LessThan | SK::GreaterThan
            | SK::LessThanOrEquals | SK::GreaterThanOrEquals | SK::AndKeyword | SK::OrKeyword
    )
}

fn is_word(kind: SK) -> bool {
    kind.is_keyword() || matches!(kind, SK::Name | SK::Number | SK::Parameter | SK::ParameterVarArgs | SK::TripleDot)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABS: FormatOptions = FormatOptions { tab_size: 4, insert_spaces: false, insert_final_newline: true };
    const SPACES: FormatOptions = FormatOptions { tab_size: 4, insert_spaces: true, insert_final_newline: true };

    fn check(input: &str, expected: &str) {
        let formatted = format_text(input, SPACES).expect("formats");
        assert_eq!(formatted, expected, "\n--- got ---\n{formatted}\n--- expected ---\n{expected}");
        assert_eq!(format_text(&formatted, SPACES).as_deref(), Some(expected), "formatting twice changes it again");
    }

    #[test]
    fn spaces_between_tokens() {
        check("local x=1+2*3\n", "local x = 1 + 2 * 3\n");
        check("foo ( a,b , c )\n", "foo(a, b, c)\n");
        check("local s = \"a\"..b..'c'\n", "local s = \"a\" .. b .. 'c'\n");
        check("local n = - x + # t\n", "local n = -x + #t\n");
        check("local n = - - x\n", "local n = - -x\n");
        check("local f=function (a,...)return a end\n", "local f = function(a, ...) return a end\n");
        check("if(a)then b()end\n", "if (a) then b() end\n");
        check("if not(a==b)and c~=d then end\n", "if not (a == b) and c ~= d then end\n");
        check("obj : method ( ) . field [ 1 ] = nil\n", "obj:method().field[1] = nil\n");
        check("for i=1,10 do print(i) end\n", "for i = 1, 10 do print(i) end\n");
        check("local v = t[ [[key]] ]\n", "local v = t[ [[key]] ]\n");
        check("return  {}\n", "return {}\n");
    }

    /// Both ways of writing these are common, so the author's is kept.
    #[test]
    fn braces_and_call_strings_keep_their_style() {
        check("local a, b = {1,2}, { 1,2 }\n", "local a, b = {1, 2}, { 1, 2 }\n");
        check("local a = {   1   }\n", "local a = { 1 }\n");
        check("local a = {  }\n", "local a = {}\n");
        check("foo\"x\"\nfoo \"x\"\nfoo{}\n", "foo\"x\"\nfoo \"x\"\nfoo{}\n");
    }

    #[test]
    fn indents_blocks() {
        check(
            "function f(a)\nif a then\nprint(1)\nelseif b then\nprint(2)\nelse\nrepeat\nx()\nuntil y\nend\nwhile z do\ndo\nw()\nend\nend\nend\n",
            "function f(a)\n    if a then\n        print(1)\n    elseif b then\n        print(2)\n    else\n        repeat\n            x()\n        until y\n    end\n    while z do\n        do\n            w()\n        end\n    end\nend\n",
        );
    }

    #[test]
    fn leading_commas_line_up() {
        check("foo(a\n, b\n, c\n, d\n)\n", "foo(a\n    , b\n    , c\n    , d\n)\n");
    }

    /// Brackets and blocks opened on one line indent what's inside them once.
    #[test]
    fn indents_callbacks_and_tables_once() {
        check(
            "frame:SetScript(\"OnEvent\", function(self)\nself:Hide()\nend)\nfoo({\na = 1,\nb = {\n2,\n},\n}, function()\nbar()\nend)\n",
            "frame:SetScript(\"OnEvent\", function(self)\n    self:Hide()\nend)\nfoo({\n    a = 1,\n    b = {\n        2,\n    },\n}, function()\n    bar()\nend)\n",
        );
    }

    #[test]
    fn indents_continued_lines() {
        check(
            "local x = a\nand b\nor c\nif a\nand b\nthen\nc()\nend\nreturn Builder\n:New(function()\nx()\nend)\n:Done()\n",
            "local x = a\n    and b\n    or c\nif a\n    and b\nthen\n    c()\nend\nreturn Builder\n    :New(function()\n        x()\n    end)\n    :Done()\n",
        );
        check("local t =\n{\na = 1,\n}\n", "local t =\n{\n    a = 1,\n}\n");
        check("foo(\na,\nb\n+ c\n)\n", "foo(\n    a,\n    b\n        + c\n)\n");
    }

    #[test]
    fn indents_comments_with_the_code_below() {
        check(
            "if a then\n-- one\nx()\n-- last\nend\n  -- top\ny()\n",
            "if a then\n    -- one\n    x()\n    -- last\nend\n-- top\ny()\n",
        );
        // Above `else`, at the branch's own level or the `if`'s.
        let kept = "if a then\n    x()\n-- otherwise\nelse\n    y()\n    -- done\nend\n";
        check(kept, kept);
        let inner = "if a then\n    x()\n    -- that's all\nelse\n    y()\nend\n";
        check(inner, inner);
    }

    #[test]
    fn keeps_long_strings_comments_and_blank_lines() {
        let text = "local s = [[\n  keep\n\tthis  \n]]\n\n\n--[[\n   and this\n]]\nlocal t = 1\n";
        check(text, text);
        check("do\nfoo([[\n raw\n]], {\na,\n})\nend\n", "do\n    foo([[\n raw\n]], {\n        a,\n    })\nend\n");
    }

    #[test]
    fn keeps_aligned_columns() {
        let aligned = "local a   = 1\nlocal bcd = 2\nlocal t = {\n    x  = 1, -- one\n    yy = 22,  -- two\n}\n";
        check(aligned, aligned);
        check("local a   = 1\nprint(a)\n", "local a = 1\nprint(a)\n");
    }

    #[test]
    fn strips_trailing_space_and_ends_with_a_newline() {
        check("local a = 1   \n   \n-- note  \nlocal b = 2", "local a = 1\n\n-- note\nlocal b = 2\n");
        let no_final = FormatOptions { insert_final_newline: false, ..SPACES };
        assert_eq!(format_text("local a=1", no_final).unwrap(), "local a = 1");
        assert_eq!(format_text("", SPACES).unwrap(), "");
    }

    #[test]
    fn keeps_crlf_line_endings() {
        check("do\r\nx()\r\nend", "do\r\n    x()\r\nend\r\n");
    }

    #[test]
    fn writes_tabs() {
        assert_eq!(format_text("do\n  x()\nend\n", TABS).unwrap(), "do\n\tx()\nend\n");
    }

    #[test]
    fn leaves_files_with_syntax_errors_alone() {
        assert_eq!(format_text("local x = = 1\n", SPACES), None);
        assert_eq!(format_text("if a then\n", SPACES), None);
    }

    #[test]
    fn range_edits_touch_only_their_lines() {
        let text = "local a=1\ndo\nlocal b=2\nend\nlocal c=3";
        assert_eq!(
            format_edits(text, SPACES, Some((2, 2))).unwrap(),
            vec![FormatEdit { start: 13, end: 21, new_text: "    local b = ".to_string() }],
        );
        assert_eq!(format_edits("local a = 1\n", SPACES, None).unwrap(), vec![]);
        let all = format_edits(text, SPACES, None).unwrap();
        assert_eq!(all.len(), 3);
        let mut applied = text.to_string();
        for edit in all.iter().rev() {
            applied.replace_range(edit.start..edit.end, &edit.new_text);
        }
        assert_eq!(applied, format_text(text, SPACES).unwrap());
    }

    #[test]
    fn indentation_of_lua() {
        let of = |text: &str| {
            let options = FormatOptions::of_lua(text);
            if options.insert_spaces { options.tab_size } else { 0 }
        };
        assert_eq!(of("if a then\n  b()\nelse\n  c()\nend\n"), 2);
        assert_eq!(of("local t = {\n   a = 1,\n}\nfunction t:f(x)\n   return x\nend\n"), 3);
        assert_eq!(of("while a do\n\tb()\n\tc()\nend\n"), 0, "tabs");
        assert_eq!(of("a = 1\nb = 2\n"), 4, "no blocks");
        // Lined up, not indented.
        assert_eq!(of("call(a,\n     b)\ncall(c,\n     d)\nif a then\n  b()\nend\n"), 2);
        assert_eq!(of("local x = a\n      or b\n"), 4);
    }
}
