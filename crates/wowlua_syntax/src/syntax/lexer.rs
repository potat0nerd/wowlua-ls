use crate::syntax::SyntaxKind as SK;

/// A lexer error attached to a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexError {
    InvalidNumber,
    UnterminatedString,
    UnterminatedComment,
    /// A `\ddd` escape above 255.
    EscapeTooLarge,
    /// `[[` inside a `[[…]]` string or comment, which Lua 5.1 refuses.
    NestedLongBracket,
    /// A non-ASCII name or space: outside strings and comments Lua takes ASCII.
    NonAscii,
}

/// A token produced by the lexer.
#[derive(Debug, Clone, Copy)]
pub struct Token {
    pub kind: SK,
    pub start: u32,
    pub end: u32,
    pub error: Option<LexError>,
}

impl Token {
    #[inline]
    fn new(kind: SK, start: u32, end: u32) -> Self {
        Self { kind, start, end, error: None }
    }

    #[inline]
    fn with_error(kind: SK, start: u32, end: u32, error: LexError) -> Self {
        Self { kind, start, end, error: Some(error) }
    }
}

/// Byte-based lexer for Lua source code.
/// Produces `SyntaxKind` tokens directly (including keyword resolution).
///
/// `Clone` is derived so the parser can take a throwaway snapshot to look one
/// token ahead without consuming (see `Parser::peek_after_current`).
#[derive(Clone)]
pub struct Lexer<'a> {
    source: &'a [u8],
    pos: u32,
}

impl<'a> Lexer<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { source: text.as_bytes(), pos: 0 }
    }

    #[inline]
    fn len(&self) -> u32 {
        self.source.len() as u32
    }

    #[inline]
    fn byte(&self, pos: u32) -> u8 {
        self.source[pos as usize]
    }

    #[inline]
    fn peek_byte(&self) -> Option<u8> {
        if self.pos < self.len() { Some(self.byte(self.pos)) } else { None }
    }

    #[inline]
    fn advance(&mut self) -> u8 {
        let b = self.byte(self.pos);
        self.pos += 1;
        b
    }

    pub fn next_token(&mut self) -> Option<Token> {
        let b = *self.source.get(self.pos as usize)?;
        let start = self.pos;
        self.pos += 1;

        Some(match b {
            b'(' => Token::new(SK::LeftBracket, start, self.pos),
            b')' => Token::new(SK::RightBracket, start, self.pos),
            b'{' => Token::new(SK::LeftCurlyBracket, start, self.pos),
            b'}' => Token::new(SK::RightCurlyBracket, start, self.pos),
            b']' => Token::new(SK::RightSquareBracket, start, self.pos),
            b'+' => Token::new(SK::Plus, start, self.pos),
            b'*' => Token::new(SK::Asterisk, start, self.pos),
            b'/' => Token::new(SK::Slash, start, self.pos),
            b'%' => Token::new(SK::Modulo, start, self.pos),
            b';' => Token::new(SK::Semicolon, start, self.pos),
            b':' => Token::new(SK::Colon, start, self.pos),
            b',' => Token::new(SK::Comma, start, self.pos),
            b'#' => Token::new(SK::Hash, start, self.pos),
            b'^' => Token::new(SK::Hat, start, self.pos),
            b'\n' => Token::new(SK::Newline, start, self.pos),
            b'.' => self.scan_dot(start),
            b'[' => self.scan_open_square_bracket(start),
            b'-' => self.scan_minus(start),
            b'=' => self.scan_two_char(start, b'=', SK::EqualsBoolean, SK::Assign),
            b'<' => self.scan_two_char(start, b'=', SK::LessThanOrEquals, SK::LessThan),
            b'>' => self.scan_two_char(start, b'=', SK::GreaterThanOrEquals, SK::GreaterThan),
            b'~' => self.scan_two_char(start, b'=', SK::NotEqualsBoolean, SK::Invalid),
            b'0'..=b'9' => self.scan_number(start),
            b'"' | b'\'' => self.scan_string(start, b),
            b'\r' => {
                // \r\n → single Newline
                if self.peek_byte() == Some(b'\n') { self.pos += 1; }
                Token::new(SK::Newline, start, self.pos)
            }
            b' ' | b'\t' | 0x0B | 0x0C => self.scan_whitespace(start),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.scan_identifier(start),
            _ => {
                // Non-ASCII: could be a UTF-8 identifier start or whitespace
                if b >= 0x80 {
                    self.scan_non_ascii(start)
                } else {
                    Token::new(SK::Invalid, start, self.pos)
                }
            }
        })
    }

    // ── Two-character operators ──

    #[inline]
    fn scan_two_char(&mut self, start: u32, second: u8, matched: SK, unmatched: SK) -> Token {
        if self.peek_byte() == Some(second) {
            self.pos += 1;
            Token::new(matched, start, self.pos)
        } else {
            Token::new(unmatched, start, self.pos)
        }
    }

    // ── Dot / DoubleDot / TripleDot ──

    fn scan_dot(&mut self, start: u32) -> Token {
        match self.peek_byte() {
            Some(b'.') => {
                self.pos += 1;
                if self.peek_byte() == Some(b'.') {
                    self.pos += 1;
                    Token::new(SK::TripleDot, start, self.pos)
                } else {
                    Token::new(SK::DoubleDot, start, self.pos)
                }
            }
            Some(b'0'..=b'9') => self.scan_number(start),
            _ => Token::new(SK::Dot, start, self.pos),
        }
    }

    // ── Square bracket / long bracket string ──

    fn scan_open_square_bracket(&mut self, start: u32) -> Token {
        match self.peek_byte() {
            Some(b'[') | Some(b'=') => {
                match self.scan_long_bracket_string(start) {
                    Some(tok) => tok,
                    None => Token::new(SK::LeftSquareBracket, start, start + 1),
                }
            }
            _ => Token::new(SK::LeftSquareBracket, start, self.pos),
        }
    }

    /// Try to scan a long bracket string `[[...]]` or `[=[...]=]`.
    /// Returns None if the opening bracket sequence is invalid (not a long string).
    fn scan_long_bracket_string(&mut self, start: u32) -> Option<Token> {
        let saved_pos = self.pos;
        if self.pos >= self.len() {
            return None;
        }
        let first = self.advance();
        let mut level = 0u32;
        if first == b'=' {
            level += 1;
            while self.pos < self.len() && self.byte(self.pos) == b'=' {
                level += 1;
                self.pos += 1;
            }
            if self.pos >= self.len() || self.byte(self.pos) != b'[' {
                // Not a valid long bracket — restore position
                self.pos = saved_pos;
                return None;
            }
            self.pos += 1; // consume the second `[`
        } else if first == b'[' {
            // level 0: `[[`
        } else {
            self.pos = saved_pos;
            return None;
        }

        let mut nested = false;
        // Scan until matching closing bracket
        while self.pos < self.len() {
            if self.byte(self.pos) == b']' {
                self.pos += 1;
                let mut closing_level = 0u32;
                while self.pos < self.len() && self.byte(self.pos) == b'=' {
                    closing_level += 1;
                    self.pos += 1;
                }
                if closing_level == level && self.pos < self.len() && self.byte(self.pos) == b']' {
                    self.pos += 1;
                    return Some(if nested {
                        Token::with_error(SK::String, start, self.pos, LexError::NestedLongBracket)
                    } else {
                        Token::new(SK::String, start, self.pos)
                    });
                }
                // Not matching — continue scanning
            } else {
                nested |= level == 0 && self.source[self.pos as usize..].starts_with(b"[[");
                self.pos += 1;
            }
        }
        // Unterminated
        Some(Token::with_error(SK::String, start, self.pos, LexError::UnterminatedString))
    }

    // ── Minus / Comment ──

    fn scan_minus(&mut self, start: u32) -> Token {
        if self.peek_byte() != Some(b'-') {
            return Token::new(SK::Minus, start, self.pos);
        }
        self.pos += 1; // second `-`

        // Check for long bracket comment `--[[...]]`
        if self.peek_byte() == Some(b'[') {
            let bracket_start = self.pos;
            self.pos += 1; // consume `[`
            if let Some(tok) = self.scan_long_bracket_string(bracket_start) {
                return match tok.error {
                    Some(LexError::UnterminatedString) => Token::with_error(SK::Comment, start, tok.end, LexError::UnterminatedComment),
                    Some(error) => Token::with_error(SK::Comment, start, tok.end, error),
                    None => Token::new(SK::Comment, start, tok.end),
                };
            }
            // Not a valid long bracket — fall through to single-line comment
            self.pos = bracket_start;
        }

        // Single-line comment: consume until newline
        while self.pos < self.len() {
            let b = self.byte(self.pos);
            if b == b'\n' || b == b'\r' { break; }
            self.pos += 1;
        }
        Token::new(SK::Comment, start, self.pos)
    }

    // ── Numbers ──

    /// Scan a numeric literal. Called from two entry points:
    /// - `next_token` for `0-9` — `start` is the first digit, `self.pos` is one past it
    /// - `scan_dot` for `.5` — `start` is the `.` position, `self.pos` is one past the `.`
    ///   In this case, the digit-scanning loop below consumes the fractional digits,
    ///   and the decimal-point check at line ~270 is a no-op because `self.pos` is
    ///   already past the `.`.
    ///
    /// Takes the characters Lua's own `read_numeral` does, then checks them: digits
    /// and dots, an exponent's sign, then letters, digits and `_`. So `1..x` is one
    /// malformed number (write `1 ..x`), and `5.`, `5.e3` and `0x1P4` are numbers.
    fn scan_number(&mut self, start: u32) -> Token {
        self.pos = start;
        self.advance_while(|b| b.is_ascii_digit() || b == b'.');
        if matches!(self.peek_byte(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek_byte(), Some(b'+' | b'-')) { self.pos += 1; }
        }
        self.advance_while(|b| b.is_ascii_alphanumeric() || b == b'_');
        if is_number(&self.source[start as usize..self.pos as usize]) {
            Token::new(SK::Number, start, self.pos)
        } else {
            Token::with_error(SK::Number, start, self.pos, LexError::InvalidNumber)
        }
    }

    fn advance_while(&mut self, take: impl Fn(u8) -> bool) {
        while self.peek_byte().is_some_and(&take) {
            self.pos += 1;
        }
    }

    // ── Strings ──

    fn scan_string(&mut self, start: u32, quote: u8) -> Token {
        let mut escaped = false;
        let mut too_large = false;
        while self.pos < self.len() {
            let b = self.byte(self.pos);
            if escaped {
                escaped = false;
                self.pos += 1;
                if b.is_ascii_digit() {
                    let mut value = u32::from(b - b'0');
                    for _ in 0..2 {
                        let Some(digit) = self.peek_byte().filter(u8::is_ascii_digit) else { break };
                        value = value * 10 + u32::from(digit - b'0');
                        self.pos += 1;
                    }
                    too_large |= value > 255;
                }
                continue;
            }
            if b == b'\\' {
                escaped = true;
                self.pos += 1;
                continue;
            }
            if b == quote {
                self.pos += 1;
                return if too_large {
                    Token::with_error(SK::String, start, self.pos, LexError::EscapeTooLarge)
                } else {
                    Token::new(SK::String, start, self.pos)
                };
            }
            if b == b'\n' || b == b'\r' {
                return Token::with_error(SK::String, start, self.pos, LexError::UnterminatedString);
            }
            self.pos += 1;
        }
        Token::with_error(SK::String, start, self.pos, LexError::UnterminatedString)
    }

    // ── Whitespace (excludes newlines) ──

    fn scan_whitespace(&mut self, start: u32) -> Token {
        while self.pos < self.len() {
            match self.byte(self.pos) {
                b' ' | b'\t' | 0x0B | 0x0C => self.pos += 1,
                _ => break,
            }
        }
        Token::new(SK::Whitespace, start, self.pos)
    }

    // ── Identifiers + keywords ──

    fn scan_identifier(&mut self, start: u32) -> Token {
        while self.pos < self.len() {
            let b = self.byte(self.pos);
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text = &self.source[start as usize..self.pos as usize];
        let kind = match text {
            b"and" => SK::AndKeyword,
            b"break" => SK::BreakKeyword,
            b"do" => SK::DoKeyword,
            b"else" => SK::ElseKeyword,
            b"elseif" => SK::ElseIfKeyword,
            b"end" => SK::EndKeyword,
            b"false" => SK::FalseKeyword,
            b"for" => SK::ForKeyword,
            b"function" => SK::FunctionKeyword,
            b"if" => SK::IfKeyword,
            b"in" => SK::InKeyword,
            b"local" => SK::LocalKeyword,
            b"nil" => SK::NilKeyword,
            b"not" => SK::NotKeyword,
            b"or" => SK::OrKeyword,
            b"repeat" => SK::RepeatKeyword,
            b"return" => SK::ReturnKeyword,
            b"then" => SK::ThenKeyword,
            b"true" => SK::TrueKeyword,
            b"until" => SK::UntilKeyword,
            b"while" => SK::WhileKeyword,
            _ => SK::Name,
        };
        Token::new(kind, start, self.pos)
    }

    // ── Non-ASCII handling ──

    /// Decode the character starting at byte `pos`, or `None` if the bytes there
    /// aren't valid UTF-8. Validates at most the 4 bytes one character can span:
    /// validating the rest of the source at every non-ASCII character made
    /// lexing quadratic in the size of a file with non-ASCII identifiers.
    fn char_at(&self, pos: u32) -> Option<char> {
        let start = pos as usize;
        let window = &self.source[start..(start + 4).min(self.source.len())];
        let valid = match std::str::from_utf8(window) {
            Ok(s) => s,
            // The window can end inside the character after this one.
            Err(e) => std::str::from_utf8(&window[..e.valid_up_to()]).unwrap_or_default(),
        };
        valid.chars().next()
    }

    fn scan_non_ascii(&mut self, start: u32) -> Token {
        // Decode the first UTF-8 character starting at `start`.
        // If the bytes are invalid UTF-8, emit an Invalid token.
        let Some(ch) = self.char_at(start) else {
            // First byte is invalid UTF-8 — already consumed by caller
            return Token::new(SK::Invalid, start, self.pos);
        };
        // A leading UTF-8 BOM (U+FEFF) isn't classified as Unicode whitespace,
        // so without this it would lex to an Invalid token and the parser would
        // report a spurious "unexpected token" at offset 0. Skip it as trivia,
        // matching Lua's own `skipBOM`. Both editors (before `didOpen`) and our
        // disk reads (`read_source_file`) normally strip the BOM first; this is
        // the fallback for text that reaches the lexer unstripped. Keeping it as
        // a position-occupying token preserves byte offsets.
        if start == 0 && ch == '\u{FEFF}' {
            self.pos = start + ch.len_utf8() as u32;
            Token::new(SK::Whitespace, start, self.pos)
        } else if ch.is_alphabetic() {
            // Non-ASCII identifier — scan remaining alphanumeric/underscore chars
            self.pos = start + ch.len_utf8() as u32;
            while self.pos < self.len() {
                let b = self.byte(self.pos);
                if b.is_ascii_alphanumeric() || b == b'_' {
                    self.pos += 1;
                } else if b >= 0x80 {
                    // Try to decode another UTF-8 char
                    if let Some(c) = self.char_at(self.pos)
                        && c.is_alphanumeric() {
                            self.pos += c.len_utf8() as u32;
                            continue;
                        }
                    break;
                } else {
                    break;
                }
            }
            Token::with_error(SK::Name, start, self.pos, LexError::NonAscii)
        } else if ch.is_whitespace() {
            self.pos = start + ch.len_utf8() as u32;
            Token::with_error(SK::Whitespace, start, self.pos, LexError::NonAscii)
        } else {
            self.pos = start + ch.len_utf8() as u32;
            Token::new(SK::Invalid, start, self.pos)
        }
    }
}

/// Whether Lua converts `text`, the characters of a number token, to a number:
/// `12`, `.5`, `5.`, `1e-3`, `0x1F`, or `0x1P4` (C's `strtod` reads those).
fn is_number(text: &[u8]) -> bool {
    let digits = |text: &[u8]| !text.is_empty() && text.iter().all(u8::is_ascii_digit);
    if let [b'0', b'x' | b'X', hex @ ..] = text {
        let end = hex.iter().position(|b| !b.is_ascii_hexdigit()).unwrap_or(hex.len());
        return end > 0 && match &hex[end..] {
            [] => true,
            [b'p' | b'P', exponent @ ..] => digits(exponent),
            _ => false,
        };
    }
    let (mantissa, exponent) = match text.iter().position(|b| matches!(b, b'e' | b'E')) {
        Some(e) => (&text[..e], Some(&text[e + 1..])),
        None => (text, None),
    };
    let dots = mantissa.iter().filter(|b| **b == b'.').count();
    dots <= 1
        && mantissa.len() > dots
        && mantissa.iter().all(|b| b.is_ascii_digit() || *b == b'.')
        && exponent.is_none_or(|e| digits(e.strip_prefix(b"+").or_else(|| e.strip_prefix(b"-")).unwrap_or(e)))
}

/// Exhaust all tokens from `text`. Used by fuzz targets to exercise the lexer
/// in isolation without going through the parser.
pub fn lex_all(text: &str) {
    let mut lexer = Lexer::new(text);
    while lexer.next_token().is_some() {}
}

#[cfg(test)]
mod tests {
    use super::{lex_all, Lexer, SK};

    /// Regression: `--[` at EOF must not panic. The lexer consumed `--[` then
    /// called `scan_long_bracket_string` which tried to read a character past
    /// EOF without first checking bounds.
    #[test]
    fn lex_truncated_long_comment_bracket() {
        lex_all("--[");
        lex_all("--[=");
        lex_all("--[=[");
    }

    fn tokens(text: &str) -> Vec<(SK, &str)> {
        let mut lexer = Lexer::new(text);
        std::iter::from_fn(|| lexer.next_token())
            .filter(|t| !matches!(t.kind, SK::Whitespace | SK::Newline))
            .map(|t| (t.kind, &text[t.start as usize..t.end as usize]))
            .collect()
    }

    /// A non-ASCII identifier runs through letters of any width, up to the end
    /// of the file, and stops at a non-alphanumeric character.
    #[test]
    fn lex_non_ascii_identifiers() {
        assert_eq!(
            tokens("local Окно_2 = 名前𝔸x"),
            [(SK::LocalKeyword, "local"), (SK::Name, "Окно_2"), (SK::Assign, "="), (SK::Name, "名前𝔸x")],
        );
        // `—` (U+2014) is neither alphanumeric nor whitespace.
        assert_eq!(tokens("Ж—Ж"), [(SK::Name, "Ж"), (SK::Invalid, "—"), (SK::Name, "Ж")]);
        assert_eq!(tokens("𝔸"), [(SK::Name, "𝔸")]);
        assert_eq!(tokens("\u{3000}Ж"), [(SK::Name, "Ж")]);
    }

    /// Lexing a file of non-ASCII identifiers is linear in its size: each
    /// character is decoded on its own, not by validating the rest of the file.
    #[test]
    fn lex_many_non_ascii_identifiers() {
        let text = "local переменная = значение\n".repeat(20_000);
        assert_eq!(tokens(&text).len(), 4 * 20_000);
    }
}
