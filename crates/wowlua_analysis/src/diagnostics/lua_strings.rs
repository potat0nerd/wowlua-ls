//! Validators for the two mini-languages Lua passes around in strings, patterns
//! and `string.format` formats, as WoW's Lua 5.1 implements them (checked in the
//! 12.x client): it adds positional arguments (`%2$s`) and `%F` to `format`, and
//! has no `%a` or `%p`.

/// The bytes a quoted string literal's `text` (without its quotes) stands for.
pub fn unescape(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        i += 1;
        if byte != b'\\' || i == bytes.len() {
            out.push(byte);
            continue;
        }
        let escaped = bytes[i];
        i += 1;
        out.push(match escaped {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            b'0'..=b'9' => {
                let mut value = u32::from(escaped - b'0');
                for _ in 0..2 {
                    let Some(digit) = bytes.get(i).filter(|b| b.is_ascii_digit()) else { break };
                    value = value * 10 + u32::from(digit - b'0');
                    i += 1;
                }
                u8::try_from(value).unwrap_or(b'?')
            }
            // `\"`, `\\`, and any other character stand for themselves.
            other => other,
        });
    }
    out
}

/// The most captures a pattern may have (`LUA_MAXCAPTURES`).
const MAX_CAPTURES: usize = 32;

/// Check a Lua pattern, returning how many captures it has, or why matching
/// with it errors.
pub(super) fn check_pattern(pattern: &[u8]) -> Result<usize, String> {
    // Whether each capture so far is closed.
    let mut closed: Vec<bool> = Vec::new();
    let mut i = usize::from(pattern.first() == Some(&b'^'));
    while i < pattern.len() {
        match pattern[i] {
            b'(' => {
                if closed.len() == MAX_CAPTURES {
                    return Err(format!("it has more than {MAX_CAPTURES} captures"));
                }
                closed.push(false);
                i += 1;
            }
            b')' => {
                let Some(open) = closed.iter().rposition(|c| !c) else {
                    return Err("')' closes no capture; write '%)' to match a parenthesis".to_string());
                };
                closed[open] = true;
                i += 1;
            }
            b'[' => i = class_end(pattern, i + 1)?,
            b'%' => match pattern.get(i + 1) {
                None => return Err("it ends with '%'; write '%%' to match a percent sign".to_string()),
                Some(b'b') => {
                    if i + 3 >= pattern.len() {
                        return Err("'%b' needs two characters after it, as in '%b()'".to_string());
                    }
                    i += 4;
                }
                Some(b'f') => {
                    if pattern.get(i + 2) != Some(&b'[') {
                        return Err("'%f' needs a '[set]' after it".to_string());
                    }
                    i = class_end(pattern, i + 3)?;
                }
                Some(digit @ b'0'..=b'9') => {
                    let index = usize::from(digit - b'0');
                    if index == 0 || !closed.get(index - 1).copied().unwrap_or(false) {
                        return Err(format!("'%{index}' refers to a capture that isn't complete there"));
                    }
                    i += 2;
                }
                Some(_) => i += 2,
            },
            _ => i += 1,
        }
    }
    if closed.contains(&false) {
        return Err("a '(' has no matching ')'; write '%(' to match a parenthesis".to_string());
    }
    Ok(closed.len())
}

/// The index past a `[set]` whose content starts at `i`.
fn class_end(pattern: &[u8], mut i: usize) -> Result<usize, String> {
    let missing = || "a '[' has no matching ']'; write '%[' to match a bracket".to_string();
    if pattern.get(i) == Some(&b'^') {
        i += 1;
    }
    // A `]` right after the opening is part of the set.
    let mut first = true;
    loop {
        match pattern.get(i) {
            None => return Err(missing()),
            Some(b']') if !first => return Ok(i + 1),
            Some(b'%') if i + 1 >= pattern.len() => return Err(missing()),
            Some(b'%') => i += 2,
            Some(_) => i += 1,
        }
        first = false;
    }
}

/// Whether `string.find` takes `pattern` as plain text: it has no character
/// that is special at the start of a pattern item.
pub(super) fn is_plain(pattern: &[u8]) -> bool {
    !pattern.iter().any(|b| b"^$*+?.([%-".contains(b))
}

/// Check a `string.gsub` replacement for a pattern with `captures` captures.
pub(super) fn check_replacement(replacement: &[u8], captures: usize) -> Result<(), String> {
    let mut i = 0;
    while i < replacement.len() {
        if replacement[i] != b'%' {
            i += 1;
            continue;
        }
        match replacement.get(i + 1) {
            None => return Err("it ends with '%'; write '%%' for a percent sign".to_string()),
            // `%1` without captures is the whole match.
            Some(digit @ b'1'..=b'9') if usize::from(digit - b'0') > captures.max(1) => {
                return Err(format!("'%{}' refers to a capture the pattern doesn't have", digit - b'0'));
            }
            Some(_) => i += 2,
        }
    }
    Ok(())
}

/// A conversion in a `string.format` format.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Conversion {
    /// The 0-based argument it formats, not counting the format.
    pub argument: usize,
    /// Its letter: `s` in `%5s`.
    pub kind: char,
}

/// The conversions of a `string.format` format, or why formatting with it errors.
pub(super) fn parse_format(format: &[u8]) -> Result<Vec<Conversion>, String> {
    let digits = |from: usize| format[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut conversions = Vec::new();
    let mut next = 0;
    let mut i = 0;
    while i < format.len() {
        if format[i] != b'%' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        if format.get(i) == Some(&b'%') {
            i += 1;
            continue;
        }
        let position = digits(i);
        if position > 0 && format.get(i + position) == Some(&b'$') {
            let number: usize = std::str::from_utf8(&format[i..i + position]).ok().and_then(|n| n.parse().ok()).unwrap_or(0);
            next = number.checked_sub(1).ok_or_else(|| "arguments are numbered from '%1$'".to_string())?;
            i += position + 1;
        }
        while format.get(i).is_some_and(|b| b"-+ #0".contains(b)) {
            i += 1;
        }
        let width = digits(i);
        i += width;
        let mut precision = 0;
        if format.get(i) == Some(&b'.') {
            precision = digits(i + 1);
            i += 1 + precision;
        }
        if width > 2 || precision > 2 {
            return Err("a width or precision has at most two digits".to_string());
        }
        let shown = |end: usize| String::from_utf8_lossy(&format[start..end.min(format.len())]).into_owned();
        match format.get(i) {
            None => return Err(format!("'{}' has no conversion letter; write '%%' for a percent sign", shown(i))),
            Some(kind) if b"cdiuoxXeEfFgGqs".contains(kind) => {
                conversions.push(Conversion { argument: next, kind: char::from(*kind) });
                next += 1;
                i += 1;
            }
            Some(_) => {
                return Err(format!("'{}' isn't a conversion; write '%%' for a percent sign", shown(i + 1)));
            }
        }
    }
    Ok(conversions)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each outcome is the client's.
    #[test]
    fn patterns() {
        for pattern in ["%", "[", "[a", "[]", "[^]", "(a", "%b", "%bx", "%f", "%fa", "%1", "[%", "[%]", "(%1)", "%0", "(a))"] {
            assert!(check_pattern(pattern.as_bytes()).is_err(), "{pattern}");
        }
        for (pattern, captures) in [
            ("", 0), ("[]]", 0), ("%f[a]", 0), ("(a)%1", 1), ("()", 1), ("%z", 0), ("%Q", 0), ("[a-]", 0), ("^*", 0),
            ("a**", 0), ("((a)(b))", 3), ("%b()", 0), ("^%s*(.-)%s*$", 1), ("[%]]", 0), ("%(%)", 0),
        ] {
            assert_eq!(check_pattern(pattern.as_bytes()), Ok(captures), "{pattern}");
        }
        assert_eq!(check_pattern("(a?)".repeat(32).as_bytes()), Ok(32));
        assert!(check_pattern("(a?)".repeat(33).as_bytes()).is_err());
        assert!(is_plain(b"a)"));
        assert!(!is_plain(b"a("));
    }

    #[test]
    fn replacements() {
        for (replacement, captures, ok) in [
            ("%1", 0, true), ("%2", 0, false), ("%0", 0, true), ("%%", 0, true), ("%x", 0, true), ("a%", 0, false),
            ("%2", 2, true), ("%3", 2, false),
        ] {
            assert_eq!(check_replacement(replacement.as_bytes(), captures).is_ok(), ok, "{replacement}");
        }
    }

    #[test]
    fn formats() {
        let parsed = |format: &str| {
            parse_format(format.as_bytes()).map(|all| all.into_iter().map(|c| (c.argument, c.kind)).collect::<Vec<_>>())
        };
        assert_eq!(parsed("%d %s"), Ok(vec![(0, 'd'), (1, 's')]));
        assert_eq!(parsed("%2$s %1$s"), Ok(vec![(1, 's'), (0, 's')]));
        assert_eq!(parsed("%1$s %s"), Ok(vec![(0, 's'), (1, 's')]));
        assert_eq!(parsed("100%%"), Ok(vec![]));
        // `% o` is an octal conversion with the space flag.
        assert_eq!(parsed("50% off"), Ok(vec![(0, 'o')]));
        assert_eq!(parsed("%-+ #05d|%5.2f|%--------d|%F"), Ok(vec![(0, 'd'), (1, 'f'), (2, 'd'), (3, 'F')]));
        for format in ["%y", "%", "50% yes", "%100d", "%.100f", "%a", "%p", "%n", "%ld", "%*d", "%0$s", "%5%"] {
            assert!(parsed(format).is_err(), "{format}");
        }
    }

    #[test]
    fn escapes() {
        assert_eq!(unescape(r#"a\n\"\\%\065\65x"#), b"a\n\"\\%AAx");
    }
}
