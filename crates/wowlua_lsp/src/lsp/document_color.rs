//! Colors written in strings, shown by the editor as swatches with a picker:
//! WoW's `|cAARRGGBB` escapes, and strings that are a hex color on their own.

use crate::syntax::SyntaxKind;
use crate::syntax::tree::SyntaxTree;

/// A color's hex digits at the byte range `start..end`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorSpan {
    pub start: usize,
    pub end: usize,
    /// Red, green, blue and alpha, from 0 to 1.
    pub rgba: [f32; 4],
}

/// The colors in a Lua file's string literals.
pub fn colors_in_lua(tree: &SyntaxTree) -> Vec<ColorSpan> {
    let mut colors = Vec::new();
    for token in tree.all_tokens().iter().filter(|t| t.kind == SyntaxKind::String) {
        let start = token.start as usize;
        let text = &tree.source()[start..token.end as usize];
        if let Some(digits) = text.get(1..text.len().saturating_sub(1)).filter(|_| text.starts_with(['"', '\'']))
            && let Some(span) = whole_string(digits, start + 1)
        {
            colors.push(span);
        } else {
            push_escapes(text, start, &mut colors);
        }
    }
    colors
}

/// The colors in plain text, such as a `.toc` file's `## Title`.
pub fn colors_in_text(text: &str) -> Vec<ColorSpan> {
    let mut colors = Vec::new();
    push_escapes(text, 0, &mut colors);
    colors
}

/// `|cAARRGGBB`. The game ignores the alpha digits, so the swatch is opaque.
fn push_escapes(text: &str, offset: usize, colors: &mut Vec<ColorSpan>) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while let Some(found) = text[i..].find('|') {
        let at = i + found;
        // `||c` is an escaped bar, not a color.
        if bytes.get(at + 1) == Some(&b'|') {
            i = at + 2;
            continue;
        }
        i = at + 1;
        if bytes.get(at + 1) == Some(&b'c') && let Some([_, red, green, blue]) = text.get(at + 2..at + 10).and_then(hex_bytes) {
            colors.push(ColorSpan { start: offset + at + 2, end: offset + at + 10, rgba: [red, green, blue, 1.0] });
            i = at + 10;
        }
    }
}

/// `"AARRGGBB"`, `"RRGGBB"` or `"#RRGGBB"` as a string's whole content.
fn whole_string(text: &str, start: usize) -> Option<ColorSpan> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    // An id (`"123456"`) or a word (`"facade"`) is more likely than a color.
    if digits.len() == text.len() {
        let has_digit = digits.bytes().any(|b| b.is_ascii_digit());
        let has_letter = digits.bytes().any(|b| b.is_ascii_alphabetic());
        let in_pairs = digits.as_bytes().chunks(2).all(|pair| pair[0] == pair[pair.len() - 1]);
        if !has_letter || !(has_digit || in_pairs) { return None; }
    }
    let rgba = match digits.len() {
        6 => {
            let [red, green, blue] = hex_bytes(digits)?;
            [red, green, blue, 1.0]
        }
        8 if digits.len() == text.len() => {
            let [alpha, red, green, blue] = hex_bytes(digits)?;
            [red, green, blue, alpha]
        }
        _ => return None,
    };
    Some(ColorSpan { start, end: start + text.len(), rgba })
}

fn hex_bytes<const N: usize>(digits: &str) -> Option<[f32; N]> {
    if digits.len() != N * 2 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let mut out = [0.0; N];
    for (i, value) in out.iter_mut().enumerate() {
        *value = f32::from(u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok()?) / 255.0;
    }
    Some(out)
}

/// `rgba` written the way `existing`, the color it replaces, is. `escape` says it
/// belongs to a `|c`, whose alpha digits stay, as the game ignores them.
pub fn color_text(existing: &str, escape: bool, rgba: [f32; 4]) -> String {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let [red, green, blue, alpha] = rgba.map(byte);
    let color = format!("{red:02x}{green:02x}{blue:02x}");
    let text = if existing.starts_with('#') {
        format!("#{color}")
    } else if existing.len() == 8 {
        let kept = existing.get(..2).filter(|_| escape).map(str::to_string);
        format!("{}{color}", kept.unwrap_or_else(|| format!("{alpha:02x}")))
    } else {
        color
    };
    if existing.bytes().any(|b| b.is_ascii_lowercase()) { text } else { text.to_ascii_uppercase() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::parser::parse;

    fn found(source: &str) -> Vec<(&str, [u8; 4])> {
        colors_in_lua(&parse(source)).into_iter()
            .map(|c| (&source[c.start..c.end], c.rgba.map(|v| (v * 255.0).round() as u8)))
            .collect()
    }

    #[test]
    fn finds_escapes() {
        assert_eq!(
            found(r#"print("|cffff0000red|r |cFF00ff00green|r", [[|c000000ffblue]])"#),
            [("ffff0000", [255, 0, 0, 255]), ("FF00ff00", [0, 255, 0, 255]), ("000000ff", [0, 0, 255, 255])],
        );
        assert_eq!(found(r#"local s = "||cffff0000 |cnRED: |cffff00""#), []);
        assert_eq!(found("-- |cffff0000\nlocal é = \"é|cff1\""), []);
    }

    #[test]
    fn finds_whole_strings() {
        assert_eq!(found(r##"f("80ff0000", 'ff8000', "#112233", "ffffff")"##), [
            ("80ff0000", [255, 0, 0, 128]),
            ("ff8000", [255, 128, 0, 255]),
            ("#112233", [17, 34, 51, 255]),
            ("ffffff", [255, 255, 255, 255]),
        ]);
        assert_eq!(found(r#"f("123456", "facade", "12345678", "ff800", "x", "", "é")"#), []);
    }

    #[test]
    fn finds_colors_in_toc_text() {
        let text = "## Title: My|cff00ccffAddon|r\n";
        let spans = colors_in_text(text);
        assert_eq!(spans.iter().map(|c| &text[c.start..c.end]).collect::<Vec<_>>(), ["ff00ccff"]);
    }

    #[test]
    fn writes_colors_in_the_same_form() {
        let orange = [1.0, 0.5, 0.0, 0.5];
        assert_eq!(color_text("ffff0000", true, orange), "ffff8000");
        assert_eq!(color_text("FFFF0000", false, orange), "80FF8000");
        assert_eq!(color_text("#aabbcc", false, orange), "#ff8000");
        assert_eq!(color_text("112233", false, orange), "FF8000");
    }
}
