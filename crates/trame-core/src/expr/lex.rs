use super::parse::ParseError;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tok {
    Int(i128),
    Float(f64),
    Str(String),
    Ident(String),
    Op(&'static str),
}

/// Longest operators first.
const OPS: [&str; 29] = [
    "::", "<<", ">>", "<=", ">=", "==", "!=", "+", "-", "*", "/", "%", "&", "|", "^", "~", "<",
    ">", "?", ":", ".", ",", "(", ")", "[", "]", "{", "}", "!",
];

fn err(pos: usize, msg: impl Into<String>) -> ParseError {
    ParseError {
        pos,
        msg: msg.into(),
    }
}

/// Returns the tokens with the byte offset where each one starts.
pub(super) fn lex(src: &str) -> Result<Vec<(usize, Tok)>, ParseError> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'\'' {
            // Raw string: no escapes.
            let end = src[i + 1..]
                .find('\'')
                .ok_or_else(|| err(start, "unterminated string"))?;
            out.push((start, Tok::Str(src[i + 1..i + 1 + end].to_string())));
            i += end + 2;
        } else if c == b'"' {
            let (s, next) = lex_escaped(src, i + 1)?;
            out.push((start, Tok::Str(s)));
            i = next;
        } else if c.is_ascii_digit() {
            let (tok, next) = lex_number(src, i)?;
            out.push((start, tok));
            i = next;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push((start, Tok::Ident(src[start..i].to_string())));
        } else {
            let op = OPS
                .iter()
                .find(|op| src[i..].starts_with(**op))
                .ok_or_else(|| err(start, "unexpected character"))?;
            out.push((start, Tok::Op(op)));
            i += op.len();
        }
    }
    Ok(out)
}

fn lex_number(src: &str, start: usize) -> Result<(Tok, usize), ParseError> {
    let b = src.as_bytes();
    let radix = match (b[start], b.get(start + 1)) {
        (b'0', Some(b'x' | b'X')) => 16,
        (b'0', Some(b'b' | b'B')) => 2,
        (b'0', Some(b'o' | b'O')) => 8,
        _ => 10,
    };
    let mut i = if radix == 10 { start } else { start + 2 };
    let digits_from = i;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        // In base 10 an `e` starts an exponent, handled below.
        if radix == 10 && !(b[i].is_ascii_digit() || b[i] == b'_') {
            break;
        }
        i += 1;
    }
    if radix == 10 {
        let mut float = false;
        // `1.5` and `1.` are floats; `1.to_s` is a method call on an integer.
        let names_a_member = |c: &u8| c.is_ascii_alphabetic() || *c == b'_';
        if b.get(i) == Some(&b'.') && !b.get(i + 1).is_some_and(names_a_member) {
            float = true;
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            let mut j = i + 1;
            if matches!(b.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            if b.get(j).is_some_and(u8::is_ascii_digit) {
                float = true;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                i = j;
            }
        }
        if b.get(i)
            .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
        {
            return Err(err(start, "malformed number"));
        }
        if float {
            let text: String = src[start..i].chars().filter(|c| *c != '_').collect();
            let v: f64 = text.parse().map_err(|_| err(start, "malformed float"))?;
            if !v.is_finite() {
                return Err(err(start, "float out of range"));
            }
            return Ok((Tok::Float(v), i));
        }
    }
    let text: String = src[digits_from..i].chars().filter(|c| *c != '_').collect();
    let v = i128::from_str_radix(&text, radix).map_err(|_| err(start, "malformed integer"))?;
    Ok((Tok::Int(v), i))
}

/// Reads a double-quoted string whose opening quote is just before `i`.
fn lex_escaped(src: &str, mut i: usize) -> Result<(String, usize), ParseError> {
    let open = i - 1;
    let mut s = String::new();
    while let Some(c) = src[i..].chars().next() {
        i += c.len_utf8();
        match c {
            '"' => return Ok((s, i)),
            '\\' => {
                let (escaped, next) = escape(src, i, open)?;
                s.push(escaped);
                i = next;
            }
            c => s.push(c),
        }
    }
    Err(err(open, "unterminated string"))
}

/// The highest octal escape: the last character of ASCII.
const MAX_OCTAL: u32 = 0o177;

/// Reads an escape whose backslash is just before `i`, in a string opened
/// at `open`: the character it stands for, and where it ends.
///
/// The escapes are those the user guide of Kaitai Struct gives: `\a` `\b`
/// `\t` `\n` `\v` `\f` `\r` `\e`, a quote of either kind, a backslash, an
/// octal number of one to three digits, and `\u` with exactly four
/// hexadecimal digits. An octal number takes as many digits as it can, up
/// to three: `\02` is one character, and `\0` is the character zero only
/// when no octal digit follows.
///
/// The guide gives the octal escape for a character of ASCII: a number
/// above `\177` is refused. A `\u` that names half of a surrogate pair
/// names no character, and is refused too.
fn escape(src: &str, i: usize, open: usize) -> Result<(char, usize), ParseError> {
    let backslash = i - 1;
    let Some(e) = src[i..].chars().next() else {
        return Err(err(open, "unterminated string"));
    };
    let escaped = match e {
        'a' => '\x07',
        'b' => '\x08',
        't' => '\t',
        'n' => '\n',
        'v' => '\x0b',
        'f' => '\x0c',
        'r' => '\r',
        'e' => '\x1b',
        '\\' | '"' | '\'' => e,
        '0'..='7' => {
            let octal = |d: &&u8| (b'0'..=b'7').contains(*d);
            let digits = src.as_bytes()[i..].iter().take(3).take_while(octal).count();
            let code = u32::from_str_radix(&src[i..i + digits], 8).expect("octal digits");
            if code > MAX_OCTAL {
                return Err(err(backslash, "octal escape above \\177"));
            }
            let escaped = char::from_u32(code).expect("a character of ASCII");
            return Ok((escaped, i + digits));
        }
        'u' => {
            let bad = || err(backslash, "bad \\u escape");
            let hex = src.get(i + 1..i + 5).ok_or_else(bad)?;
            // A sign is no digit, though a number may be written with one.
            if !hex.bytes().all(|d| d.is_ascii_hexdigit()) {
                return Err(bad());
            }
            let code = u32::from_str_radix(hex, 16).expect("hexadecimal digits");
            return Ok((char::from_u32(code).ok_or_else(bad)?, i + 5));
        }
        _ => return Err(err(backslash, "unknown escape")),
    };
    Ok((escaped, i + e.len_utf8()))
}
