//! Formats UI XML: indentation, and the spaces in tags.
//!
//! As the Lua formatter does, it changes only whitespace inside lines: line breaks stay
//! where the author put them, and so do the values, texts and comments. A document
//! with errors isn't formatted, and a result that says anything else than its input is
//! thrown away.

use super::parse::{parse_xml, Span, TokenKind, XmlDocument};
use crate::lsp::formatting::{leading_spaces, FormatOptions};

/// The indentation a document has: how much further in than its parent an element is,
/// where both start a line.
pub fn indentation(doc: &XmlDocument) -> FormatOptions {
    let indent = |element: usize| {
        let start = doc.elements[element].open.start;
        let line = &doc.text[doc.text[..start].rfind('\n').map_or(0, |i| i + 1)..start];
        line.trim_start_matches('\u{feff}').trim().is_empty().then(|| leading_spaces(line))
    };
    let steps = (0..doc.elements.len()).filter_map(|e| Some((indent(doc.elements[e].parent?)?, indent(e)?)));
    FormatOptions::of_steps(&doc.text, steps)
}

/// `text` formatted, or `None` when it has errors or isn't a WoW addon's XML.
pub fn format_xml(text: &str, options: FormatOptions) -> Option<String> {
    let doc = parse_xml(text);
    if doc.kind().is_none() || !doc.errors.is_empty() {
        return None;
    }
    let formatted = Formatter::new(&doc, options).run();
    if !says_the_same(&doc, &parse_xml(&formatted)) {
        log::error!("formatting would have changed the XML; leaving the file as it is");
        return None;
    }
    Some(formatted)
}

/// Whether two documents have the same tags, attributes, texts and comments, the
/// whitespace around each line aside, on the same lines.
fn says_the_same(a: &XmlDocument, b: &XmlDocument) -> bool {
    fn content(doc: &XmlDocument) -> Vec<String> {
        let lines = |span: Span| doc.slice(span).lines().map(str::trim).collect::<Vec<_>>().join("\n");
        let mut kept: Option<usize> = None;
        let mut said = Vec::new();
        for token in &doc.tokens {
            match token.kind {
                TokenKind::Open(element) if kept.is_none() && has_multiline_string(doc, element) => kept = Some(element),
                TokenKind::Close(element) if element == kept => kept = None,
                // All of it counts here, but for the indentation of the closing tag.
                _ if kept.is_some() => {
                    said.push(doc.slice(token.span).trim_end_matches([' ', '\t']).to_string());
                    continue;
                }
                TokenKind::Text if doc.slice(token.span).trim().is_empty() => continue,
                _ => {}
            }
            said.push(match token.kind {
                TokenKind::Open(e) => {
                    let element = &doc.elements[e];
                    let attributes: Vec<String> = element.attributes.iter()
                        .map(|a| format!("{}={}", doc.slice(a.name), a.value.map_or("", |v| doc.slice(v))))
                        .collect();
                    format!("<{} {} {}", doc.name(e), attributes.join(" "), element.self_closing)
                }
                TokenKind::Close(_) => doc.slice(token.span).split_whitespace().collect(),
                TokenKind::CData | TokenKind::Declaration => doc.slice(token.span).to_string(),
                _ => lines(token.span).trim_end().to_string(),
            });
        }
        said
    }
    // A line break may be added at the end.
    let lines = |doc: &XmlDocument| doc.text.trim_end().matches('\n').count();
    lines(a) == lines(b) && b.errors.is_empty() && content(a) == content(b)
}

struct Formatter<'a> {
    doc: &'a XmlDocument,
    options: FormatOptions,
    /// Whether the file writes `<Size x="1" />`, with a space, more often than without.
    spaced_close: bool,
    out: String,
}

impl<'a> Formatter<'a> {
    fn new(doc: &'a XmlDocument, options: FormatOptions) -> Self {
        let self_closing = || doc.elements.iter().filter(|e| e.self_closing && !doc.slice(e.open).contains('\n'));
        let spaced = self_closing().filter(|e| doc.slice(e.open).ends_with(" />")).count();
        Formatter { doc, options, spaced_close: spaced * 2 > self_closing().count(), out: String::new() }
    }

    fn run(mut self) -> String {
        let mut depth = 0usize;
        // The script whose text stays as it is, until it is closed.
        let mut kept: Option<usize> = None;
        for token in &self.doc.tokens {
            let text = self.doc.slice(token.span);
            if kept.is_some() && token.kind != TokenKind::Close(kept) {
                self.out.push_str(text);
                continue;
            }
            kept = None;
            match token.kind {
                TokenKind::Open(element) => {
                    self.start_line(depth);
                    self.tag(element);
                    depth += usize::from(!self.doc.elements[element].self_closing);
                    kept = has_multiline_string(self.doc, element).then_some(element);
                }
                TokenKind::Close(_) => {
                    depth = depth.saturating_sub(1);
                    self.start_line(depth);
                    let name = text.trim_start_matches("</").trim_end_matches('>').trim();
                    self.out.push_str("</");
                    self.out.push_str(name);
                    self.out.push('>');
                }
                TokenKind::Text if text.trim().is_empty() => self.blank(text),
                TokenKind::Text => self.block(text, depth),
                TokenKind::Comment => {
                    let moved = self.start_line(depth);
                    self.comment(text, token.span.start, moved);
                }
                TokenKind::CData | TokenKind::Declaration => {
                    self.start_line(depth);
                    self.out.push_str(text);
                }
            }
        }
        // Nothing follows the last line but its line break.
        let end = self.out.trim_end_matches([' ', '\t']).len();
        self.out.truncate(end);
        if self.options.insert_final_newline && !self.out.ends_with('\n') {
            self.out.push_str(if self.doc.text.contains("\r\n") { "\r\n" } else { "\n" });
        }
        self.out
    }

    fn indent(&self, depth: usize) -> String {
        if self.options.insert_spaces { " ".repeat(depth * self.options.tab_size) } else { "\t".repeat(depth) }
    }

    /// Indents a line nothing but whitespace has been written on, to `depth`. Whether
    /// it was one.
    fn start_line(&mut self, depth: usize) -> bool {
        let line = self.out.rfind('\n').map_or(0, |i| i + 1);
        let before = self.out[line..].trim_start_matches('\u{feff}');
        if !before.trim().is_empty() {
            return false;
        }
        // A byte order mark stays first.
        let start = self.out.len() - before.len();
        self.out.truncate(start);
        let indent = self.indent(depth);
        self.out.push_str(&indent);
        true
    }

    /// Whitespace between tags: the line breaks in it, or what is between two tags of a
    /// line.
    fn blank(&mut self, text: &str) {
        if !text.contains('\n') {
            self.out.push_str(text);
            return;
        }
        let end = self.out.trim_end_matches([' ', '\t']).len();
        self.out.truncate(end);
        self.line_breaks(text);
    }

    /// The line breaks of `text`, as they are written there.
    fn line_breaks(&mut self, text: &str) {
        for (i, c) in text.char_indices() {
            if c == '\n' {
                self.out.push_str(if text[..i].ends_with('\r') { "\r\n" } else { "\n" });
            }
        }
    }

    fn tag(&mut self, index: usize) {
        let element = &self.doc.elements[index];
        let tag_line = self.out.rfind('\n').map_or(0, |i| i + 1);
        let tag_column = self.out.len();
        self.out.push('<');
        self.out.push_str(self.doc.name(index));
        // Where the attributes on lines of their own go: under the first one, or one
        // level in, if that's how the author has this tag.
        let first = element.attributes.first();
        let aligned = first.filter(|first| !self.doc.slice(Span::new(element.name.end, first.span.start)).contains('\n'))
            .is_some_and(|first| !self.is_indented_one_level(element.open.start, first.span.start, &element.attributes));
        let indent: String = self.out[tag_line..tag_column].chars().take_while(|c| c.is_whitespace()).collect();
        let continuation = if aligned {
            // Level with the first attribute. Only the indentation may be tabs: how wide
            // one is depends on the editor.
            let written = self.out[tag_line..].chars().count() + 1 - indent.chars().count();
            indent.clone() + &" ".repeat(written)
        } else {
            indent.clone() + &self.indent(1)
        };
        let mut end = element.name.end;
        for attribute in &element.attributes {
            let gap = self.doc.slice(Span::new(end, attribute.span.start));
            if gap.contains('\n') {
                self.line_breaks(gap);
                self.out.push_str(&continuation);
            } else {
                self.out.push(' ');
            }
            self.out.push_str(self.doc.slice(attribute.name));
            if let Some(value) = attribute.value {
                // The quotes are the author's.
                self.out.push('=');
                self.out.push_str(self.doc.slice(Span::new(value.start - 1, value.end + 1)));
            }
            end = attribute.span.end;
        }
        let closing = if element.self_closing { "/>" } else { ">" };
        let gap = self.doc.slice(Span::new(end, element.open.end - closing.len()));
        if gap.contains('\n') {
            self.line_breaks(gap);
            self.out.push_str(&indent);
        } else if element.self_closing && self.spaced_close {
            self.out.push(' ');
        }
        self.out.push_str(closing);
    }

    /// Whether the first attribute the author put on a line of its own is nearer to one
    /// level in from the tag than to the tag's first attribute.
    fn is_indented_one_level(&self, tag: usize, first: usize, attributes: &[super::parse::Attribute]) -> bool {
        let wrapped = attributes.iter().map(|a| a.span.start)
            .find(|&start| self.doc.text[..start].trim_end_matches([' ', '\t']).ends_with('\n'));
        let Some(wrapped) = wrapped else { return false };
        let (tag, first, wrapped) = (self.column(tag), self.column(first), self.column(wrapped));
        wrapped.abs_diff(tag + self.options.tab_size) < wrapped.abs_diff(first)
    }

    /// The column of `offset` in the document, a tab being as wide as a level.
    fn column(&self, offset: usize) -> usize {
        let line = self.doc.text[..offset].rfind('\n').map_or(0, |i| i + 1);
        width(&self.doc.text[line..offset], self.options.tab_size)
    }

    /// A text that isn't blank: the Lua of a script. Its lines move together, so that
    /// the leftmost is one level inside its element.
    fn block(&mut self, text: &str, depth: usize) {
        let tab = self.options.tab_size;
        let mut lines = text.split('\n');
        let first = lines.next().unwrap_or_default();
        let rest: Vec<&str> = lines.collect();
        let indent_of = |line: &str| width(&line[..line.len() - line.trim_start().len()], tab);
        // What is between the last line break and the next tag is that tag's indentation.
        let last = rest.len().wrapping_sub(1);
        let leftmost = rest.iter().filter(|line| !line.trim().is_empty()).map(|line| indent_of(line)).min();
        self.out.push_str(if rest.is_empty() { first } else { first.trim_end_matches([' ', '\t']) });
        for (i, line) in rest.iter().enumerate() {
            self.out.push('\n');
            let content = line.trim_start_matches([' ', '\t']);
            if content.trim().is_empty() {
                // A `\r` of the line break after it.
                self.out.push_str(content);
                continue;
            }
            let extra = indent_of(line) - leftmost.unwrap_or(0);
            self.out.push_str(&self.indent(depth));
            let extra = if self.options.insert_spaces { " ".repeat(extra) } else { "\t".repeat(extra / tab) + &" ".repeat(extra % tab) };
            self.out.push_str(&extra);
            // Spaces at the end of a line go, its `\r` stays.
            let (content, end) = content.strip_suffix('\r').map_or((content, ""), |content| (content, "\r"));
            self.out.push_str(if i == last { content } else { content.trim_end() });
            self.out.push_str(end);
        }
    }

    /// A comment. The lines after its first keep their place under it when it moves.
    fn comment(&mut self, text: &str, start: usize, moved: bool) {
        let line = self.out.rfind('\n').map_or(0, |i| i + 1);
        let (was, is) = (self.column(start), width(&self.out[line..], self.options.tab_size));
        if !moved || was == is {
            self.out.push_str(text);
            return;
        }
        for (i, line) in text.split('\n').enumerate() {
            if i == 0 {
                self.out.push_str(line);
                continue;
            }
            self.out.push('\n');
            let content = line.trim_start_matches([' ', '\t']);
            if content.trim().is_empty() {
                self.out.push_str(content);
                continue;
            }
            let column = (width(&line[..line.len() - content.len()], self.options.tab_size) + is).saturating_sub(was);
            let tab = self.options.tab_size;
            let indent = if self.options.insert_spaces { " ".repeat(column) } else { "\t".repeat(column / tab) + &" ".repeat(column % tab) };
            self.out.push_str(&indent);
            self.out.push_str(content);
        }
    }
}

/// How wide `text` is, a tab reaching the next multiple of `tab`.
fn width(text: &str, tab: usize) -> usize {
    text.chars().fold(0, |column, c| match c {
        '\t' => (column / tab + 1) * tab,
        '\r' | '\u{feff}' => column,
        _ => column + 1,
    })
}

/// Whether the Lua in `element` has a string over several lines, whose text the
/// indentation of its lines is part of.
fn has_multiline_string(doc: &XmlDocument, element: usize) -> bool {
    doc.content(element).into_iter().map(|span| doc.slice(span))
        .any(|text| text.contains("[[") || text.contains("[=") || text.lines().any(|line| line.ends_with('\\')))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACES: FormatOptions = FormatOptions { tab_size: 4, insert_spaces: true, insert_final_newline: true };
    const TABS: FormatOptions = FormatOptions { insert_spaces: false, ..SPACES };

    /// Formats `text` as `expected`, which formatting leaves alone.
    fn check(text: &str, expected: &str, options: FormatOptions) {
        assert_eq!(format_xml(text, options).as_deref(), Some(expected), "{text}");
        assert_eq!(format_xml(expected, options).as_deref(), Some(expected), "again");
        // Line endings are kept.
        let crlf = |text: &str| text.replace('\n', "\r\n");
        assert_eq!(format_xml(&crlf(text), options), Some(crlf(expected)), "CRLF");
    }

    #[test]
    fn indentation_and_spaces_in_tags() {
        let text = "<Ui>\n<Frame  name = \"A\"   hidden='true' >\n\t\t<Size x=\"1\"/>\n\n   <Layers><Layer/> </Layers >  \n</Frame>\n      </Ui>";
        check(text, "<Ui>\n    <Frame name=\"A\" hidden='true'>\n        <Size x=\"1\"/>\n\n        <Layers><Layer/> </Layers>\n    </Frame>\n</Ui>\n", SPACES);
        check(text, "<Ui>\n\t<Frame name=\"A\" hidden='true'>\n\t\t<Size x=\"1\"/>\n\n\t\t<Layers><Layer/> </Layers>\n\t</Frame>\n</Ui>\n", TABS);
    }

    #[test]
    fn the_file_decides_how_a_tag_closes() {
        check("<Ui>\n<A x=\"1\" />\n<B />\n<C/>\n</Ui>\n", "<Ui>\n    <A x=\"1\" />\n    <B />\n    <C />\n</Ui>\n", SPACES);
        check("<Ui>\n<A x=\"1\" />\n<B/>\n<C/>\n</Ui>\n", "<Ui>\n    <A x=\"1\"/>\n    <B/>\n    <C/>\n</Ui>\n", SPACES);
    }

    #[test]
    fn wrapped_attributes_keep_their_style() {
        check("<Ui>\n  <Frame name=\"A\"\n         hidden=\"true\"\n  mixin=\"B\"/>\n</Ui>\n",
            "<Ui>\n    <Frame name=\"A\"\n           hidden=\"true\"\n           mixin=\"B\"/>\n</Ui>\n", SPACES);
        check("<Ui>\n  <Frame name=\"A\"\n      hidden=\"true\"\n  >\n  </Frame>\n</Ui>\n",
            "<Ui>\n    <Frame name=\"A\"\n        hidden=\"true\"\n    >\n    </Frame>\n</Ui>\n", SPACES);
        check("<Ui>\n<Frame\nname=\"A\"\n\nhidden=\"true\"/>\n</Ui>\n",
            "<Ui>\n\t<Frame\n\t\tname=\"A\"\n\n\t\thidden=\"true\"/>\n</Ui>\n", TABS);
        // A value over two lines is left alone.
        check("<Ui a=\"b\n  ..\\UI.xsd\">\n<A/>\n</Ui>\n", "<Ui a=\"b\n  ..\\UI.xsd\">\n    <A/>\n</Ui>\n", SPACES);
    }

    #[test]
    fn scripts_move_as_a_block() {
        check("<Ui>\n<OnLoad>\n      if a then\n        b()  \n\n      end\n</OnLoad>\n<OnShow>c()</OnShow>\n</Ui>\n",
            "<Ui>\n    <OnLoad>\n        if a then\n          b()\n\n        end\n    </OnLoad>\n    <OnShow>c()</OnShow>\n</Ui>\n", SPACES);
        // A string over several lines holds its indentation.
        check("<Ui>\n<OnLoad>\n  x = [[\n a\n]]\n</OnLoad>\n</Ui>\n", "<Ui>\n    <OnLoad>\n  x = [[\n a\n]]\n    </OnLoad>\n</Ui>\n", SPACES);
        check("<Ui>\n<OnLoad><![CDATA[\n x()\n]]></OnLoad>\n</Ui>\n", "<Ui>\n    <OnLoad><![CDATA[\n x()\n]]></OnLoad>\n</Ui>\n", SPACES);
    }

    /// An XML comment splits a script's text; a string around it is one all the same.
    #[test]
    fn strings_around_a_comment_are_kept() {
        let script = "    x = [[\n  one <!-- c -->\n    two\n <!-- d -->\n]]\n";
        check(&format!("<Ui>\n<OnLoad>\n{script}</OnLoad>\n</Ui>\n"), &format!("<Ui>\n    <OnLoad>\n{script}    </OnLoad>\n</Ui>\n"), SPACES);
    }

    #[test]
    fn comments_move_whole() {
        check("<Ui>\n<!-- a\n     b\n-->\n<A/> <!--  c  -->\n</Ui>\n", "<Ui>\n    <!-- a\n         b\n    -->\n    <A/> <!--  c  -->\n</Ui>\n", SPACES);
    }

    #[test]
    fn indentation_of_a_document() {
        let of = |text: &str| {
            let options = indentation(&parse_xml(text));
            if options.insert_spaces { options.tab_size } else { 0 }
        };
        assert_eq!(of("<Ui>\n  <A>\n    <B/>\n  </A>\n</Ui>"), 2);
        assert_eq!(of("<Ui>\n\t<A>\n\t\t<B/>\n\t</A>\n</Ui>"), 0, "tabs");
        // Attributes lined up under the first one say nothing.
        assert_eq!(of("<Ui>\n    <A x=\"1\"\n       y=\"2\"/>\n    <A x=\"1\"\n       y=\"2\"/>\n</Ui>"), 4);
        assert_eq!(of("<Ui/>"), 4);
    }

    #[test]
    fn what_isnt_formatted() {
        assert_eq!(format_xml("<Ui>\n<A>\n</Ui>", SPACES), None, "errors");
        assert_eq!(format_xml("<manifest>\n<a/>\n</manifest>", SPACES), None, "not WoW's");
        check("\u{feff}<Ui>\n<A/>\n</Ui>\n", "\u{feff}<Ui>\n    <A/>\n</Ui>\n", SPACES);
    }
}
