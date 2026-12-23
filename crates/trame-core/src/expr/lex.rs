//! The characters of an expression, taken one word at a time.
//!
//! What a character starts depends on what is expected where it stands:
//! `>>` is a shift between two numbers, and the end of a cast before a
//! comparison in `x.as<u1>>2`; `.5` is a number where a value is expected
//! and two things after a value. So nothing is cut into words ahead: each
//! reader asks here for the word it expects. What is no word of any
//! expression is refused first, wherever it stands: a string that never
//! ends is what is wrong, not what is missing after it.
//!
//! Between two words stand spaces, ends of line, and a backslash at the end
//! of a line. Around the whole expression any character up to the space is
//! passed over, a tab included.

use super::ast::Expr;
use super::parse::ParseError;

pub(super) fn err(pos: usize, msg: impl Into<String>) -> ParseError {
    ParseError {
        pos,
        msg: msg.into(),
    }
}

/// Where the next word starts in the text of an expression. It never stands
/// at a space, except inside a string with values.
#[derive(Clone, Copy)]
pub(super) struct Words<'a> {
    src: &'a str,
    at: usize,
    /// Where the last word ended, before the spaces after it.
    ended: usize,
}

fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn starts_name(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

/// The characters of the signs. An `=` is one only beside another, or after
/// one of the last three.
const SIGNS: &[u8] = b"+-*/%&|^~?:.,()[]{}<>!";

impl<'a> Words<'a> {
    /// The words of an expression, when each is one.
    pub fn new(src: &'a str) -> Result<Words<'a>, ParseError> {
        let words = Words::all(src);
        words.check()?;
        Ok(words)
    }

    fn all(src: &'a str) -> Words<'a> {
        let end = src.trim_end_matches(|c| c <= ' ').len();
        let at = end - src[..end].trim_start_matches(|c| c <= ' ').len();
        Words {
            src: &src[..end],
            at,
            ended: at,
        }
    }

    /// Goes over every word, without a thought for what may follow what.
    /// Nothing recurses, however deep strings are in the values of one
    /// another: the reader bounds that.
    fn check(mut self) -> Result<(), ParseError> {
        // Where each string started whose value is being read, the
        // innermost last.
        let mut open = Vec::new();
        while !self.is_done() {
            let start = self.at;
            let mut string = None;
            if self.is_number() {
                self.number()?;
            } else if self.strings()?.is_some() {
            } else if self.eat_values_string() {
                string = Some(start);
            } else if self.next() == Some(b'}') && !open.is_empty() {
                self.at += 1;
                string = open.pop();
            } else if self.eat_name().is_none() && !self.eat_sign() {
                return Err(err(start, "unexpected character"));
            }
            if let Some(string) = string
                && self.values_text(string, &mut String::new())?
            {
                open.push(string);
            }
        }
        match open.last() {
            Some(&string) => Err(err(string, "unterminated string")),
            None => Ok(()),
        }
    }

    /// Takes a sign, of one character or two, when one comes next.
    fn eat_sign(&mut self) -> bool {
        let after = |ahead: usize| self.byte(self.at + ahead) == Some(b'=');
        let long = match self.next() {
            Some(b'=') if after(1) => true,
            // `x.as<u1>==2`: the first ends the cast.
            Some(b'<' | b'>' | b'!') => after(1) && !after(2),
            Some(c) if SIGNS.contains(&c) => false,
            _ => return false,
        };
        self.pass(self.at + 1 + usize::from(long));
        true
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn is_done(&self) -> bool {
        self.at == self.src.len()
    }

    /// Whether the last word and the next have nothing between them.
    pub fn touch(&self) -> bool {
        self.ended == self.at
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.src.as_bytes().get(at).copied()
    }

    /// The next byte.
    pub fn next(&self) -> Option<u8> {
        self.byte(self.at)
    }

    fn follows(&self, text: &str) -> bool {
        self.src[self.at..].starts_with(text)
    }

    /// Where the spaces from a place end.
    fn spaces(&self, mut at: usize) -> usize {
        loop {
            at += match (self.byte(at), self.byte(at + 1)) {
                (Some(b' ' | b'\n'), _) => 1,
                (Some(b'\\'), Some(b'\n')) => 2,
                _ => return at,
            };
        }
    }

    /// Goes past a word that ends at a place, and the spaces after it.
    fn pass(&mut self, end: usize) {
        self.ended = end;
        self.at = self.spaces(end);
    }

    /// Takes this sign when it comes next.
    pub fn eat(&mut self, sign: &str) -> bool {
        let found = self.follows(sign);
        if found {
            self.pass(self.at + sign.len());
        }
        found
    }

    /// The name that comes next, left where it is.
    pub fn name(&self) -> Option<&'a str> {
        self.next().filter(|c| starts_name(*c))?;
        let rest = &self.src[self.at..];
        let end = rest.bytes().position(|c| !is_name(c));
        Some(&rest[..end.unwrap_or(rest.len())])
    }

    /// Takes the name that comes next.
    pub fn eat_name(&mut self) -> Option<&'a str> {
        let name = self.name()?;
        self.pass(self.at + name.len());
        Some(name)
    }

    /// Takes this word when it comes next and is the whole of a name.
    pub fn eat_word(&mut self, word: &str) -> bool {
        let found = self.name() == Some(word);
        if found {
            self.pass(self.at + word.len());
        }
        found
    }

    /// Whether a number comes next where a value is expected.
    pub fn is_number(&self) -> bool {
        let digit = |at| self.byte(at).is_some_and(|c| c.is_ascii_digit());
        digit(self.at) || (self.next() == Some(b'.') && digit(self.at + 1))
    }

    /// Takes the number that comes next.
    ///
    /// An integer is written in base 10 without a zero before it, or after
    /// `0x`, `0o` or `0b`, and may have underscores after its first digit,
    /// or anywhere after such a mark. A float has a dot or an exponent and
    /// no underscore, and may start or end with its dot; a dot that a name
    /// follows is that of a member: `1.to_s`, `4.E2`. No letter, digit or
    /// underscore stands against a number, but those of `and` and `or`.
    pub fn number(&mut self) -> Result<Expr, ParseError> {
        let start = self.at;
        let run = |from: usize, is: fn(u8) -> bool| {
            let rest = &self.src.as_bytes()[from..];
            from + rest.iter().take_while(|c| is(**c)).count()
        };
        let digits = |from| run(from, |c| c.is_ascii_digit());
        // The end of an exponent at a place, when one is there.
        let exponent = |at: usize| {
            self.byte(at).filter(|c| matches!(c, b'e' | b'E'))?;
            let sign = matches!(self.byte(at + 1), Some(b'+' | b'-'));
            let from = at + 1 + usize::from(sign);
            Some(digits(from)).filter(|end| *end > from)
        };
        let whole = digits(start);
        let member = |dot: usize| {
            let next = self.byte(self.spaces(dot + 1));
            next.is_some_and(starts_name)
        };
        let float = match self.byte(whole) {
            Some(b'.') if digits(whole + 1) > whole + 1 => {
                let end = digits(whole + 1);
                Some(exponent(end).unwrap_or(end))
            }
            Some(b'.') if !member(whole) => Some(whole + 1),
            _ => exponent(whole),
        };
        let (value, end) = match float {
            Some(end) => {
                let value: f64 = self.src[start..end].parse().expect("digits and a dot");
                if !value.is_finite() {
                    return Err(err(start, "float out of range"));
                }
                (Expr::Float(value), end)
            }
            None => {
                let (radix, from, end) = match (self.next(), self.byte(start + 1)) {
                    (Some(b'0'), Some(b'x' | b'X')) => {
                        let is = |c: u8| c.is_ascii_hexdigit() || c == b'_';
                        (16, start + 2, run(start + 2, is))
                    }
                    (Some(b'0'), Some(b'o' | b'O')) => {
                        let is = |c| matches!(c, b'0'..=b'7' | b'_');
                        (8, start + 2, run(start + 2, is))
                    }
                    (Some(b'0'), Some(b'b' | b'B')) => {
                        let is = |c| matches!(c, b'0' | b'1' | b'_');
                        (2, start + 2, run(start + 2, is))
                    }
                    (Some(b'0'), _) => (10, start, start + 1),
                    _ => {
                        let is = |c: u8| c.is_ascii_digit() || c == b'_';
                        (10, start, run(start, is))
                    }
                };
                let digits = self.src[from..end].replace('_', "");
                let value = i128::from_str_radix(&digits, radix);
                let value = value.map_err(|_| err(start, "malformed integer"))?;
                (Expr::Int(value), end)
            }
        };
        let mut after = *self;
        after.pass(end);
        let word = after.touch().then(|| after.name()).flatten();
        let against = after.touch() && after.next().is_some_and(is_name);
        if against && !matches!(word, Some("and" | "or")) {
            return Err(err(start, "malformed number"));
        }
        *self = after;
        Ok(value)
    }

    /// Takes the string that comes next, with those that stand beside it:
    /// strings side by side are one. `None` when no string comes next.
    pub fn strings(&mut self) -> Result<Option<String>, ParseError> {
        let mut whole = None;
        while let Some(quote @ (b'"' | b'\'')) = self.next() {
            let text = whole.get_or_insert_with(String::new);
            let open = self.at;
            if quote == b'\'' {
                // As it stands: no escapes.
                let rest = &self.src[open + 1..];
                let end = rest
                    .find('\'')
                    .ok_or_else(|| err(open, "unterminated string"))?;
                text.push_str(&rest[..end]);
                self.pass(open + end + 2);
                continue;
            }
            self.at += 1;
            let end = self.text(open, &['"'], text)?;
            debug_assert_eq!(end, '"');
            self.pass(self.at);
        }
        Ok(whole)
    }

    /// Takes the start of a string with values inside it when one comes
    /// next: an `f` against a double quote. What follows is its text.
    pub fn eat_values_string(&mut self) -> bool {
        let found = self.follows("f\"");
        if found {
            // No space is passed over: it is text.
            self.at += 2;
        }
        found
    }

    /// Takes text of a string with values inside it that started at `open`,
    /// as far as its next value or its end: whether a value comes next.
    ///
    /// The text is that of a string in double quotes, with the same
    /// escapes. A `{` starts a value: in the text it is written as an
    /// escape, `\u007b`. A `}` in the text is a character like another.
    pub fn values_text(&mut self, open: usize, text: &mut String) -> Result<bool, ParseError> {
        let end = self.text(open, &['"', '{'], text)?;
        self.pass(self.at);
        Ok(end == '{')
    }

    /// Goes back to the text of a string with values inside it once a value
    /// is read: whether its `}` comes next. No space is passed over.
    pub fn eat_value_end(&mut self) -> bool {
        let found = self.next() == Some(b'}');
        self.at += usize::from(found);
        found
    }

    /// Adds the characters from here on to `text`, escapes as what they
    /// stand for, up to one of the ends, which is taken and returned. The
    /// string started at `open`.
    fn text(&mut self, open: usize, ends: &[char], text: &mut String) -> Result<char, ParseError> {
        while let Some(c) = self.src[self.at..].chars().next() {
            let at = self.at;
            self.at += c.len_utf8();
            if ends.contains(&c) {
                return Ok(c);
            }
            match c {
                '\\' => {
                    let (escaped, end) = self.escape(at, open)?;
                    text.push(escaped);
                    self.at = end;
                }
                c => text.push(c),
            }
        }
        Err(err(open, "unterminated string"))
    }

    /// Four hexadecimal digits from a place. A sign is no digit, though a
    /// number may be written with one.
    fn four(&self, from: usize) -> Option<u32> {
        let digits = self.src.get(from..from + 4)?;
        let all = digits.bytes().all(|d| d.is_ascii_hexdigit());
        all.then(|| u32::from_str_radix(digits, 16).expect("hexadecimal digits"))
    }

    /// Reads the escape whose backslash is at a place, in a string that
    /// started at `open`: the character it stands for, and where it ends.
    ///
    /// The escapes are those the user guide of Kaitai Struct gives: `\a`
    /// `\b` `\t` `\n` `\v` `\f` `\r` `\e`, a quote of either kind, a
    /// backslash, an octal number of one to three digits, and `\u` with
    /// exactly four hexadecimal digits. An octal number takes as many
    /// digits as it can, up to three: `\02` is one character, and `\0` is
    /// the character zero only when no octal digit follows.
    ///
    /// A character that needs two `\u` is written with both halves of its
    /// surrogate pair. Half of a pair on its own is no character, and is
    /// refused.
    fn escape(&self, backslash: usize, open: usize) -> Result<(char, usize), ParseError> {
        let i = backslash + 1;
        let Some(e) = self.src[i..].chars().next() else {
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
                let digits = self.src.as_bytes()[i..].iter();
                let end = i + digits.take(3).take_while(octal).count();
                let code = u32::from_str_radix(&self.src[i..end], 8).expect("octal digits");
                let escaped = char::from_u32(code).expect("nine bits are a character");
                return Ok((escaped, end));
            }
            'u' => {
                let bad = || err(backslash, "bad \\u escape");
                let code = self.four(i + 1).ok_or_else(bad)?;
                let end = i + 5;
                if !(0xd800..0xdc00).contains(&code) {
                    return Ok((char::from_u32(code).ok_or_else(bad)?, end));
                }
                let marked = self.src[end..].starts_with("\\u");
                let low = marked.then(|| self.four(end + 2)).flatten();
                let low = low.filter(|low| (0xdc00..0xe000).contains(low));
                let low = low.ok_or_else(bad)?;
                let code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                return Ok((char::from_u32(code).ok_or_else(bad)?, end + 6));
            }
            _ => return Err(err(backslash, "unknown escape")),
        };
        Ok((escaped, i + e.len_utf8()))
    }
}
