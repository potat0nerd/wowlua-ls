//! An error-tolerant XML parser that keeps every position.
//!
//! The workspace scan reads XML with `quick_xml`, which stops at the first mistake
//! and doesn't say where an attribute is. An editor needs the opposite: a tree for
//! text that is being typed, in which a half-written tag costs that tag alone.

use crate::collections::HashSet;

/// A byte range of the document's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Span {
        Span { start, end }
    }

    /// Whether `offset` is in the range or right after it, where a cursor that has
    /// just typed its last character is.
    pub fn touches(&self, offset: usize) -> bool {
        self.start <= offset && offset <= self.end
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: Span,
    /// What is between the quotes, or an unquoted value.
    pub value: Option<Span>,
    /// The whole attribute, quotes included.
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub name: Span,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub attributes: Vec<Attribute>,
    /// The opening tag, from `<` to `>` (or to where the tag was given up on).
    pub open: Span,
    pub self_closing: bool,
    /// The closing tag.
    pub close: Option<Span>,
    /// Whether the opening tag has its `>`.
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// The opening (or self-closing) tag of this element.
    Open(usize),
    /// A closing tag, of this element if it closes one.
    Close(Option<usize>),
    Text,
    Comment,
    CData,
    /// `<?xml … ?>` or `<!DOCTYPE …>`.
    Declaration,
}

/// The tokens of a document follow one another without a gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlError {
    pub message: String,
    pub span: Span,
}

/// A parsed XML document.
#[derive(Clone, Debug)]
pub struct XmlDocument {
    pub text: String,
    pub elements: Vec<Element>,
    pub tokens: Vec<Token>,
    pub errors: Vec<XmlError>,
}

/// What a WoW addon's XML file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentKind {
    /// `<Ui>`: frames, templates and the files to load.
    Ui,
    /// `<Bindings>`: key bindings.
    Bindings,
}

impl XmlDocument {
    pub fn slice(&self, span: Span) -> &str {
        &self.text[span.start..span.end]
    }

    pub fn name(&self, element: usize) -> &str {
        self.slice(self.elements[element].name)
    }

    /// The elements outside every other.
    pub fn roots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.elements.len()).filter(|&e| self.elements[e].parent.is_none())
    }

    /// What the document is, by its root element. `None` for XML that isn't a WoW
    /// addon's (an Android manifest, a Maven project), which the server leaves alone.
    pub fn kind(&self) -> Option<DocumentKind> {
        let name = self.name(self.roots().next()?);
        if name.eq_ignore_ascii_case("Ui") {
            Some(DocumentKind::Ui)
        } else if name.eq_ignore_ascii_case("Bindings") {
            Some(DocumentKind::Bindings)
        } else {
            None
        }
    }

    /// The attribute `name` of `element`. The client ignores the case of names.
    pub fn attribute(&self, element: usize, name: &str) -> Option<&Attribute> {
        self.elements[element].attributes.iter().find(|a| self.slice(a.name).eq_ignore_ascii_case(name))
    }

    /// The text of `element`'s attribute `name`, as written.
    pub fn value(&self, element: usize, name: &str) -> Option<&str> {
        Some(self.slice(self.attribute(element, name)?.value?))
    }

    /// `element`'s ancestors, nearest first.
    pub fn ancestors(&self, element: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.elements[element].parent, |&e| self.elements[e].parent)
    }

    /// The element whose content `offset` is in, tags aside.
    pub fn enclosing(&self, offset: usize) -> Option<usize> {
        let mut found = None;
        for (i, element) in self.elements.iter().enumerate() {
            if element.open.start >= offset {
                break;
            }
            let content_end = match element.close {
                Some(close) => close.start,
                None if element.self_closing || !element.complete => element.open.end,
                // Left open, it ends with the first of those around it that is closed.
                None => self.ancestors(i).find_map(|e| self.elements[e].close).map_or(usize::MAX, |close| close.start),
            };
            if element.open.end <= offset && offset <= content_end && !element.self_closing && element.complete {
                found = Some(i);
            }
        }
        found
    }

    /// The spans of `element`'s own text and CDATA content, in order.
    pub fn content(&self, element: usize) -> Vec<Span> {
        let Some(close) = self.elements[element].close else { return Vec::new() };
        let start = self.elements[element].open.end;
        let mut depth = 0usize;
        let first = self.tokens.partition_point(|t| t.span.start < start);
        self.tokens[first..].iter()
            .take_while(|t| t.span.start < close.start)
            .filter_map(|t| {
                match t.kind {
                    TokenKind::Open(e) if !self.elements[e].self_closing => depth += 1,
                    TokenKind::Close(_) => depth = depth.saturating_sub(1),
                    TokenKind::Text if depth == 0 => return Some(t.span),
                    TokenKind::CData if depth == 0 => {
                        let end = if self.slice(t.span).ends_with("]]>") { t.span.end - 3 } else { t.span.end };
                        return Some(Span::new(t.span.start + "<![CDATA[".len(), end));
                    }
                    _ => {}
                }
                None
            })
            .collect()
    }
}

/// The entity `text` starts with: what it stands for, and its length. XML has five, and
/// characters by number.
pub fn entity(text: &str) -> Option<(char, usize)> {
    let name = text.strip_prefix('&')?.split(';').next().filter(|name| text.as_bytes().get(name.len() + 1) == Some(&b';'))?;
    let character = match name {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)?
        }
    };
    Some((character, name.len() + 2))
}

fn is_name_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b':' || c >= 0x80
}

fn is_name_char(c: u8) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == b'-' || c == b'.'
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    elements: Vec<Element>,
    tokens: Vec<Token>,
    errors: Vec<XmlError>,
    /// The elements still open, outermost first.
    open: Vec<usize>,
}

pub fn parse_xml(text: &str) -> XmlDocument {
    let mut parser = Parser {
        text, bytes: text.as_bytes(), at: 0,
        elements: Vec::new(), tokens: Vec::new(), errors: Vec::new(), open: Vec::new(),
    };
    parser.document();
    let Parser { elements, tokens, mut errors, .. } = parser;
    errors.sort_by_key(|e| (e.span.start, e.span.end));
    XmlDocument { text: text.to_string(), elements, tokens, errors }
}

impl Parser<'_> {
    fn document(&mut self) {
        // A byte order mark isn't content.
        if self.text.starts_with('\u{feff}') {
            self.at = '\u{feff}'.len_utf8();
            self.token(TokenKind::Declaration, 0);
        }
        while self.at < self.bytes.len() {
            let start = self.at;
            let rest = &self.text[start..];
            if rest.starts_with("<!--") {
                self.delimited(4, "-->", "This comment has no closing `-->`.");
                let inside = Span::new(start + 4, self.at - if self.text[start + 4..self.at].ends_with("-->") { 3 } else { 0 });
                let text = &self.text[inside.start..inside.end];
                let found = text.find("--").map(|i| (i, 2)).or_else(|| text.ends_with('-').then(|| (text.len() - 1, 1)));
                if let Some((i, length)) = found {
                    self.error("A comment can't hold `--`.", Span::new(inside.start + i, inside.start + i + length));
                }
                self.token(TokenKind::Comment, start);
            } else if rest.starts_with("<![CDATA[") {
                self.delimited(9, "]]>", "This CDATA section has no closing `]]>`.");
                self.token(TokenKind::CData, start);
            } else if rest.starts_with("<?") {
                self.delimited(2, "?>", "This declaration has no closing `?>`.");
                self.token(TokenKind::Declaration, start);
            } else if rest.starts_with("<!") {
                self.delimited(2, ">", "This declaration has no closing `>`.");
                self.token(TokenKind::Declaration, start);
            } else if rest.starts_with("</") {
                self.closing_tag();
            } else if self.bytes[start] == b'<' && self.bytes.get(start + 1).is_some_and(|&c| is_name_start(c)) {
                self.opening_tag();
            } else {
                self.character_data();
            }
        }
        for element in std::mem::take(&mut self.open) {
            self.unclosed(element);
        }
    }

    fn token(&mut self, kind: TokenKind, start: usize) {
        self.tokens.push(Token { kind, span: Span::new(start, self.at) });
    }

    fn error(&mut self, message: impl Into<String>, span: Span) {
        self.errors.push(XmlError { message: message.into(), span });
    }

    fn unclosed(&mut self, element: usize) {
        let span = self.elements[element].name;
        let name = &self.text[span.start..span.end];
        self.error(format!("`<{name}>` is never closed: `</{name}>` is missing."), span);
    }

    /// Moves past a construct whose opening is `skip` bytes long and ends with `end`.
    fn delimited(&mut self, skip: usize, end: &str, missing: &str) {
        let start = self.at;
        match self.text[start + skip..].find(end) {
            Some(i) => self.at = start + skip + i + end.len(),
            None => {
                self.at = self.bytes.len();
                self.error(missing, Span::new(start, start + skip));
            }
        }
    }

    fn character_data(&mut self) {
        let start = self.at;
        loop {
            // A `<` that starts no tag is text.
            if self.bytes[self.at] == b'<' {
                self.error("A `<` in text has to be written `&lt;`.", Span::new(self.at, self.at + 1));
            }
            self.at += self.text[self.at..].chars().next().map_or(1, char::len_utf8);
            self.at = self.text[self.at..].find('<').map_or(self.bytes.len(), |i| self.at + i);
            match self.bytes.get(self.at + 1) {
                Some(&c) if is_name_start(c) || matches!(c, b'/' | b'!' | b'?') => break,
                _ if self.at >= self.bytes.len() => break,
                _ => {}
            }
        }
        self.entities(Span::new(start, self.at));
        self.token(TokenKind::Text, start);
    }

    /// A `&` that starts no entity. The client reads none of a file with one.
    fn entities(&mut self, span: Span) {
        let text = self.text;
        for (i, _) in text[span.start..span.end].match_indices('&') {
            let at = span.start + i;
            let rest = &text[at..span.end];
            if entity(rest).is_some() {
                continue;
            }
            let name = rest[1..].bytes().take_while(|c| c.is_ascii_alphanumeric()).count();
            if name > 0 && rest.as_bytes().get(name + 1) == Some(&b';') {
                let written = &rest[..name + 2];
                self.error(format!("`{written}` isn't an entity XML has. Write a `&` as `&amp;`."), Span::new(at, at + written.len()));
            } else {
                self.error("A `&` has to be written `&amp;`.", Span::new(at, at + 1));
            }
        }
    }

    fn whitespace(&mut self) {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn name(&mut self) -> Span {
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(|&c| is_name_char(c)) {
            self.at += 1;
        }
        Span::new(start, self.at)
    }

    fn closing_tag(&mut self) {
        let start = self.at;
        self.at += 2;
        let name = self.name();
        self.whitespace();
        if self.bytes.get(self.at) == Some(&b'>') {
            self.at += 1;
        } else {
            self.at = name.end;
            self.error("This closing tag has no `>`.", Span::new(start, name.end));
        }
        let text = self.text;
        let written = &text[name.start..name.end];
        let span = Span::new(start, self.at);
        let name_of = |parser: &Self, element: usize| {
            let name = parser.elements[element].name;
            &text[name.start..name.end]
        };
        let mut closes = self.open.iter().rposition(|&e| name_of(self, e) == written);
        // `</frame>` after `<Frame>` is that element's closing tag, misspelled.
        if closes.is_none()
            && let Some(&last) = self.open.last()
            && name_of(self, last).eq_ignore_ascii_case(written)
        {
            let name = name_of(self, last);
            self.error(format!("`</{written}>` doesn't close `<{name}>`: closing tags are case-sensitive."), span);
            closes = Some(self.open.len() - 1);
        }
        let Some(position) = closes else {
            self.error(format!("`</{written}>` closes nothing: there is no open `<{written}>`."), span);
            self.token(TokenKind::Close(None), start);
            return;
        };
        for element in self.open.split_off(position + 1) {
            self.unclosed(element);
        }
        let element = self.open.pop();
        if let Some(element) = element {
            self.elements[element].close = Some(span);
        }
        self.token(TokenKind::Close(element), start);
    }

    fn opening_tag(&mut self) {
        let start = self.at;
        self.at += 1;
        let index = self.elements.len();
        let parent = self.open.last().copied();
        let mut element = Element { name: self.name(), parent, ..Element::default() };
        let mut seen: HashSet<String> = HashSet::default();
        loop {
            // Where the tag ends if nothing more of it follows.
            let end = self.at;
            self.whitespace();
            match self.bytes.get(self.at) {
                Some(b'>') => {
                    self.at += 1;
                    element.complete = true;
                    break;
                }
                Some(b'/') if self.bytes.get(self.at + 1) == Some(&b'>') => {
                    self.at += 2;
                    element.complete = true;
                    element.self_closing = true;
                    break;
                }
                // The next tag begins: this one is still being typed.
                None | Some(b'<') => {
                    self.at = end;
                    self.error("This tag has no closing `>`.", Span::new(start, element.name.end));
                    break;
                }
                Some(&c) if is_name_start(c) => {
                    if self.at == end {
                        self.error("Attributes have to be separated by a space.", Span::new(self.at, self.at + 1));
                    }
                    let attribute = self.attribute();
                    let name = self.text[attribute.name.start..attribute.name.end].to_ascii_lowercase();
                    if !seen.insert(name) {
                        let written = &self.text[attribute.name.start..attribute.name.end];
                        self.error(format!("`{written}` is given twice."), attribute.name);
                    }
                    element.attributes.push(attribute);
                }
                Some(_) => {
                    let unexpected = self.text[self.at..].chars().next().unwrap_or(' ');
                    let span = Span::new(self.at, self.at + unexpected.len_utf8());
                    self.error(format!("Unexpected `{unexpected}` in a tag."), span);
                    self.at = span.end;
                }
            }
        }
        element.open = Span::new(start, self.at);
        if element.complete && !element.self_closing {
            self.open.push(index);
        }
        self.elements.push(element);
        if let Some(parent) = parent {
            self.elements[parent].children.push(index);
        }
        self.token(TokenKind::Open(index), start);
    }

    fn attribute(&mut self) -> Attribute {
        let name = self.name();
        let without_value = Attribute { name, value: None, span: name };
        let written = &self.text[name.start..name.end];
        self.whitespace();
        if self.bytes.get(self.at) != Some(&b'=') {
            self.at = name.end;
            self.error(format!("`{written}` has no value: write `{written}=\"…\"`."), name);
            return without_value;
        }
        self.at += 1;
        let after_equals = self.at;
        self.whitespace();
        match self.bytes.get(self.at) {
            Some(&quote @ (b'"' | b'\'')) => {
                let start = self.at + 1;
                let quote = quote as char;
                let rest = &self.text[start..];
                let end = start + rest.find(['<', quote]).unwrap_or(rest.len());
                let closing = if self.text[end..].starts_with(quote) {
                    Some(end)
                } else {
                    // A value holds no `<`: one that seems to has lost its closing
                    // quote, unless that comes later on the line.
                    let line = rest.split(['\r', '\n']).next().unwrap_or(rest);
                    let closing = line.find(quote).map(|i| start + i);
                    if closing.is_some() {
                        self.error("A `<` in a value has to be written `&lt;`.", Span::new(end, end + 1));
                    }
                    closing
                };
                let value = match closing {
                    Some(closing) => {
                        self.entities(Span::new(start, closing));
                        self.at = closing + 1;
                        Span::new(start, closing)
                    }
                    // Its line ends it, not the quote of the next attribute or tag.
                    None => {
                        let line = self.text[start..end].split(['\r', '\n']).next().unwrap_or_default();
                        self.at = start + line.trim_end_matches(['>', '/']).trim_end().len();
                        self.error(format!("The value of `{written}` has no closing quote."), Span::new(start - 1, self.at));
                        Span::new(start, self.at)
                    }
                };
                Attribute { name, value: Some(value), span: Span::new(name.start, self.at) }
            }
            Some(&c) if !c.is_ascii_whitespace() && !matches!(c, b'<' | b'>' | b'/') => {
                let start = self.at;
                while self.bytes.get(self.at).is_some_and(|&c| !c.is_ascii_whitespace() && !matches!(c, b'<' | b'>' | b'/' | b'"' | b'\'')) {
                    self.at += 1;
                }
                let value = Span::new(start, self.at);
                self.error(format!("The value of `{written}` has to be in quotes."), value);
                Attribute { name, value: Some(value), span: Span::new(name.start, self.at) }
            }
            _ => {
                self.at = after_equals;
                self.error(format!("`{written}` has no value: write `{written}=\"…\"`."), name);
                Attribute { span: Span::new(name.start, after_equals), ..without_value }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The errors of `text`, each with the text it is on.
    fn errors(text: &str) -> Vec<(String, String)> {
        let doc = parse_xml(text);
        doc.errors.iter().map(|e| (e.message.clone(), doc.slice(e.span).to_string())).collect()
    }

    /// The elements of `text` as `name(children)`.
    fn tree(text: &str) -> String {
        fn show(doc: &XmlDocument, element: usize) -> String {
            let children: Vec<String> = doc.elements[element].children.iter().map(|&c| show(doc, c)).collect();
            if children.is_empty() { doc.name(element).to_string() } else { format!("{}({})", doc.name(element), children.join(" ")) }
        }
        let doc = parse_xml(text);
        doc.roots().map(|r| show(&doc, r)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn positions_are_exact() {
        let text = "\u{feff}<?xml version=\"1.0\"?>\r\n<!-- é <Frame> -->\r\n<Ui>\r\n\t<Frame name = 'Über'\r\n\thidden=\"true\"/>\r\n</Ui>\r\n";
        let doc = parse_xml(text);
        assert_eq!(doc.errors, vec![]);
        assert_eq!(tree(text), "Ui(Frame)");
        let frame = &doc.elements[1];
        assert_eq!(doc.slice(frame.name), "Frame");
        assert_eq!(doc.slice(frame.attributes[0].span), "name = 'Über'");
        assert_eq!(doc.value(1, "NAME"), Some("Über"));
        assert_eq!(doc.value(1, "hidden"), Some("true"));
        assert!(frame.self_closing && frame.complete);
        assert_eq!(doc.slice(doc.elements[0].close.unwrap()), "</Ui>");
        // Nothing is left out between tokens.
        let covered: String = doc.tokens.iter().map(|t| doc.slice(t.span)).collect();
        assert_eq!(covered, text);
    }

    #[test]
    fn a_half_typed_tag_keeps_what_follows() {
        for text in [
            "<Ui><Frame><Size x=\"1\"/><Anc\n<Layers/></Frame></Ui>",
            "<Ui><Frame><Size x=\"1\"/><Anc point\n<Layers/></Frame></Ui>",
            "<Ui><Frame><Size x=\"1\"/><Anc point=\n<Layers/></Frame></Ui>",
            "<Ui><Frame><Size x=\"1\"/><Anc point=\"TOP\n<Layers level=\"a\"/></Frame></Ui>",
            "<Ui><Frame><Size x=\"1\"/><Anc point=\"TOP\"\n<Layers/></Frame></Ui>",
        ] {
            assert_eq!(tree(text), "Ui(Frame(Size Anc Layers))", "{text}");
            assert!(!parse_xml(text).errors.is_empty(), "{text}");
        }
    }

    #[test]
    fn mistakes_are_named() {
        let one = |text: &str| {
            let found = errors(text);
            assert_eq!(found.len(), 1, "{text}: {found:?}");
            found.into_iter().next().unwrap()
        };
        let error = |message: &str, on: &str| (message.to_string(), on.to_string());
        assert_eq!(one("<Ui><Layers></Ui>"), error("`<Layers>` is never closed: `</Layers>` is missing.", "Layers"));
        assert_eq!(one("<Ui>"), error("`<Ui>` is never closed: `</Ui>` is missing.", "Ui"));
        assert_eq!(one("<Ui></Frame></Ui>"), error("`</Frame>` closes nothing: there is no open `<Frame>`.", "</Frame>"));
        assert_eq!(one("<Ui a=\"1\" A=\"2\"/>"), error("`A` is given twice.", "A"));
        assert_eq!(one("<Ui a=1/>"), error("The value of `a` has to be in quotes.", "1"));
        assert_eq!(one("<Ui a/>"), error("`a` has no value: write `a=\"…\"`.", "a"));
        assert_eq!(one("<Ui a=\"1\"b=\"2\"/>"), error("Attributes have to be separated by a space.", "b"));
        assert_eq!(one("<Ui a=\"1\",/>"), error("Unexpected `,` in a tag.", ","));
        assert_eq!(one("<Ui a=\"1 < 2\"/>"), error("A `<` in a value has to be written `&lt;`.", "<"));
        assert_eq!(one("<Ui>if a < b then</Ui>"), error("A `<` in text has to be written `&lt;`.", "<"));
        assert_eq!(one("<Ui/><!-- x"), error("This comment has no closing `-->`.", "<!--"));
        assert_eq!(one("<Ui>a & b</Ui>"), error("A `&` has to be written `&amp;`.", "&"));
        assert_eq!(one("<Ui a=\"b&c;\"/>"), error("`&c;` isn't an entity XML has. Write a `&` as `&amp;`.", "&c;"));
        assert_eq!(one("<Ui/><!-- a -- b -->"), error("A comment can't hold `--`.", "--"));
        assert_eq!(one("<Ui/><!-- a --->"), error("A comment can't hold `--`.", "-"));
        assert_eq!(errors("<Ui a=\"&lt;&#65;&#x1F;\">&amp;<![CDATA[a & b]]><!-- & - --></Ui>"), vec![]);
        assert_eq!(errors("<Frame></frame>")[0], error("`</frame>` doesn't close `<Frame>`: closing tags are case-sensitive.", "</frame>"));
    }

    #[test]
    fn content_is_an_elements_own_text() {
        let doc = parse_xml("<Ui><OnLoad>a()<B>no</B><![CDATA[b()]]> c()</OnLoad></Ui>");
        let content: Vec<&str> = doc.content(1).into_iter().map(|s| doc.slice(s)).collect();
        assert_eq!(content, ["a()", "b()", " c()"]);
    }

    #[test]
    fn enclosing_element() {
        let text = "<Ui>1<Frame a=\"2\">3</Frame>4<Size/>5</Ui>6";
        let doc = parse_xml(text);
        let at = |mark: char| doc.enclosing(text.find(mark).unwrap()).map(|e| doc.name(e));
        assert_eq!([at('1'), at('3'), at('4'), at('5'), at('6')], [Some("Ui"), Some("Frame"), Some("Ui"), Some("Ui"), None]);
        assert_eq!(doc.enclosing(text.len()), None);
    }

    /// An element left open ends with the one it is in.
    #[test]
    fn enclosing_an_unclosed_element() {
        let text = "<Ui><Frame><Layers>1</Frame>2</Ui>";
        let doc = parse_xml(text);
        let at = |mark: char| doc.enclosing(text.find(mark).unwrap()).map(|e| doc.name(e));
        assert_eq!([at('1'), at('2')], [Some("Layers"), Some("Ui")]);
        let doc = parse_xml("<Ui><Frame>3");
        assert_eq!(doc.enclosing(doc.text.len()).map(|e| doc.name(e)), Some("Frame"), "being typed");
    }

    #[test]
    fn kind_is_the_roots() {
        assert_eq!(parse_xml("<!-- x --><Ui/>").kind(), Some(DocumentKind::Ui));
        assert_eq!(parse_xml("<Bindings></Bindings>").kind(), Some(DocumentKind::Bindings));
        assert_eq!(parse_xml("<manifest/>").kind(), None);
        assert_eq!(parse_xml("").kind(), None);
    }

    /// No text makes the parser panic, loop or leave a gap.
    #[test]
    fn any_prefix_parses() {
        let text = "<?xml ?><!DOCTYPE a><Ui a='1' b=\"é\"><!-- -- --><Frame n=x y><OnLoad><![CDATA[x]]>&lt; < 1</OnLoad></Frame ></Ui> t";
        for (i, _) in text.char_indices() {
            for text in [&text[..i], &text[i..]] {
                let doc = parse_xml(text);
                assert_eq!(doc.tokens.iter().map(|t| doc.slice(t.span)).collect::<String>(), text);
            }
        }
    }
}
