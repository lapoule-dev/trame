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
    let mut chars = src[i..].chars();
    while let Some(c) = chars.next() {
        i += c.len_utf8();
        match c {
            '"' => return Ok((s, i)),
            '\\' => {
                let e = chars
                    .next()
                    .ok_or_else(|| err(open, "unterminated string"))?;
                i += e.len_utf8();
                s.push(match e {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    '0' => '\0',
                    'a' => '\x07',
                    'b' => '\x08',
                    'e' => '\x1b',
                    'f' => '\x0c',
                    'v' => '\x0b',
                    '\\' | '"' | '\'' => e,
                    'u' => {
                        let hex = src.get(i..i + 4).ok_or_else(|| err(i, "bad \\u escape"))?;
                        let code =
                            u32::from_str_radix(hex, 16).map_err(|_| err(i, "bad \\u escape"))?;
                        chars.nth(3);
                        i += 4;
                        char::from_u32(code).ok_or_else(|| err(i, "bad \\u escape"))?
                    }
                    _ => return Err(err(i - e.len_utf8() - 1, "unknown escape")),
                });
            }
            c => s.push(c),
        }
    }
    Err(err(open, "unterminated string"))
}
