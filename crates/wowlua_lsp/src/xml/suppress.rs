//! Where a comment that turns a diagnostic off goes in a UI XML file: outside any tag,
//! and after the declaration, so the file stays well-formed.

use super::parse::{Span, TokenKind, XmlDocument};
use super::target::element_tag_at;

/// What a suppression is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suppress {
    /// The line, in a comment at its end.
    Line,
    /// The line, in a comment above.
    Above,
    File,
}

/// The edit that turns `code` off for the diagnostic at `offset`: what to replace, and
/// by what. `None` where no comment can go, such as the middle of another tag.
pub fn suppression(doc: &XmlDocument, offset: usize, code: &str, suppress: Suppress) -> Option<(Span, String)> {
    let text = &doc.text;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let at = |offset: usize| Span::new(offset, offset);
    // A tag's comment is for all of its lines.
    let tag = element_tag_at(doc, offset).map(|e| doc.elements[e].open);
    match suppress {
        Suppress::Line => {
            let last = tag.map_or(offset, |tag| tag.end.saturating_sub(1));
            let end = text[last..].find('\n').map_or(text.len(), |i| last + i);
            let end = end - usize::from(text[..end].ends_with('\r'));
            takes_comment(doc, end).then(|| (at(end), format!(" <!-- @diagnostic disable-line: {code} -->")))
        }
        Suppress::Above => {
            let first = tag.map_or(offset, |tag| tag.start);
            let line = text[..first].rfind('\n').map_or(0, |i| i + 1);
            // The declaration stays first, also where the tag is on its line.
            let start = line.max(after_declaration(doc).min(first));
            if !takes_comment(doc, start) {
                return None;
            }
            // A second comment would come between the one that is there and its line.
            if let Some(codes_end) = codes_end_above(doc, line) {
                return Some((at(codes_end), format!(", {code}")));
            }
            let indent: String = text[start..first].chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
            let comment = format!("{indent}<!-- @diagnostic disable-next-line: {code} -->{newline}");
            Some((at(start), if begins_line(text, start) { comment } else { format!("{newline}{comment}") }))
        }
        Suppress::File => {
            let after = after_declaration(doc);
            let start = text[after..].strip_prefix("\r\n").or_else(|| text[after..].strip_prefix('\n'))
                .filter(|_| after > 0).map_or(after, |rest| text.len() - rest.len());
            let comment = format!("<!-- @diagnostic disable: {code} -->{newline}");
            Some((at(start), if begins_line(text, start) { comment } else { format!("{newline}{comment}") }))
        }
    }
}

fn begins_line(text: &str, offset: usize) -> bool {
    let before = text[..offset].trim_start_matches('\u{feff}');
    before.is_empty() || before.ends_with('\n')
}

/// The end of the byte order mark, `<?xml … ?>` and `<!DOCTYPE …>` a document starts
/// with.
fn after_declaration(doc: &XmlDocument) -> usize {
    doc.tokens.iter()
        .take_while(|t| t.kind == TokenKind::Declaration || (t.kind == TokenKind::Text && doc.slice(t.span).trim().is_empty()))
        .filter(|t| t.kind == TokenKind::Declaration)
        .last().map_or(0, |t| t.span.end)
}

/// Whether a comment can go at `offset`: between tags, or in text.
fn takes_comment(doc: &XmlDocument, offset: usize) -> bool {
    !doc.tokens.iter().any(|t| t.kind != TokenKind::Text && t.span.start < offset && offset < t.span.end)
}

/// Where another code goes in the `disable-next-line` comment on the line above the one
/// that starts at `line`, if there is one.
fn codes_end_above(doc: &XmlDocument, line: usize) -> Option<usize> {
    let above = doc.text[..line].trim_end_matches(['\r', '\n']);
    let comment = doc.tokens.iter().find(|t| t.kind == TokenKind::Comment && t.span.end == above.trim_end().len())?;
    let inside = doc.slice(comment.span).strip_suffix("-->")?.trim_end();
    inside.contains("@diagnostic disable-next-line:").then_some(comment.span.start + inside.len())
}
