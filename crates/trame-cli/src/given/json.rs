//! The values of a text that is JSON, in one pass over it.
//!
//! JSON is YAML, and [`super::values`] reads both: what is read here is what
//! it would be read as there, many times faster. A text that is not JSON as
//! RFC 8259 has it, that nests deeper than values do, or that writes a
//! character as the two halves that UTF-16 has of it, is left to that reader,
//! which reads it or says why it does not.

use trame_core::write::{DEEPEST, List, Put};

/// The values of a text, or nothing when it is left to the reader of YAML.
pub(super) fn values(text: &str) -> Option<Put> {
    let mut reader = Reader { text, at: 0 };
    let value = reader.value(DEEPEST)?;
    reader.space();
    (reader.at == text.len()).then_some(value)
}

struct Reader<'t> {
    text: &'t str,
    at: usize,
}

/// The most digits of a whole number that is kept with others: 64 bits have
/// all that have as many.
const DIGITS: usize = 18;

impl Reader<'_> {
    fn next(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while let Some(b' ' | b'\n' | b'\r' | b'\t') = self.next() {
            self.at += 1;
        }
    }

    /// Whether this comes next, after white space: it is then passed.
    fn takes(&mut self, byte: u8) -> bool {
        self.space();
        let is_it = self.next() == Some(byte);
        self.at += usize::from(is_it);
        is_it
    }

    /// The next value, which holds so many levels of others at most.
    fn value(&mut self, deep: usize) -> Option<Put> {
        self.space();
        match self.next()? {
            b'{' => {
                let deep = deep.checked_sub(1)?;
                self.at += 1;
                let mut items = Vec::new();
                if self.takes(b'}') {
                    return Some(Put::Map(items));
                }
                loop {
                    self.space();
                    let name = self.string()?;
                    if !self.takes(b':') {
                        return None;
                    }
                    items.push((name, self.value(deep)?));
                    match self.takes(b',') {
                        true => {}
                        false if self.takes(b'}') => return Some(Put::Map(items)),
                        false => return None,
                    }
                }
            }
            b'[' => {
                let deep = deep.checked_sub(1)?;
                self.at += 1;
                if let Some(numbers) = self.wholes() {
                    return Some(Put::List(numbers));
                }
                let mut items = Vec::new();
                if self.takes(b']') {
                    return Some(Put::List(items.into()));
                }
                loop {
                    items.push(self.value(deep)?);
                    match self.takes(b',') {
                        true => {}
                        false if self.takes(b']') => return Some(Put::List(items.into())),
                        false => return None,
                    }
                }
            }
            b'"' => self.string().map(Put::Said),
            b'-' | b'0'..=b'9' => self.number().map(|number| Put::Word(number.into())),
            _ => {
                let words = [
                    ("true", Some("true")),
                    ("false", Some("false")),
                    ("null", None),
                ];
                let left = &self.text.as_bytes()[self.at..];
                let is_it = |(word, _): &&(&str, _)| left.starts_with(word.as_bytes());
                let (word, value) = words.iter().find(is_it)?;
                self.at += word.len();
                Some(value.map_or(Put::Null, |value| Put::Word(value.into())))
            }
        }
    }

    /// What is left of a list, when it has only whole numbers, one at least,
    /// that are each written as they are printed: nothing is passed when it
    /// has something else.
    fn wholes(&mut self) -> Option<List> {
        let start = self.at;
        let mut numbers = Vec::new();
        loop {
            let Some(number) = self.whole() else {
                self.at = start;
                return None;
            };
            numbers.push(number);
            if !self.takes(b',') {
                break;
            }
        }
        if !self.takes(b']') {
            self.at = start;
            return None;
        }
        Some(List::of_digits(&numbers))
    }

    /// A whole number of at most [`DIGITS`] digits.
    fn whole(&mut self) -> Option<i64> {
        self.space();
        let is_below = self.next() == Some(b'-');
        self.at += usize::from(is_below);
        let left = &self.text.as_bytes()[self.at..];
        let (mut number, mut count) = (0, 0);
        // Where there are more, what follows is not the end of a number.
        for byte in left.iter().take(DIGITS) {
            let digit = byte.wrapping_sub(b'0');
            if digit > 9 {
                break;
            }
            number = number * 10 + i64::from(digit);
            count += 1;
        }
        self.at += count;
        // Zero is one digit, and has no sign; no other starts with one.
        let is_so = match left.first()? {
            b'0' => count == 1 && !is_below,
            _ => count > 0,
        };
        is_so.then_some(if is_below { -number } else { number })
    }

    fn digits(&mut self) -> Option<()> {
        let left = &self.text.as_bytes()[self.at..];
        let count = left.iter().take_while(|byte| byte.is_ascii_digit()).count();
        self.at += count;
        (count > 0).then_some(())
    }

    /// A number, as it is written.
    fn number(&mut self) -> Option<&str> {
        let start = self.at;
        self.at += usize::from(self.next() == Some(b'-'));
        match self.next()? {
            b'0' => self.at += 1,
            _ => self.digits()?,
        }
        if self.next() == Some(b'.') {
            self.at += 1;
            self.digits()?;
        }
        if let Some(b'e' | b'E') = self.next() {
            self.at += 1;
            self.at += usize::from(matches!(self.next(), Some(b'+' | b'-')));
            self.digits()?;
        }
        Some(&self.text[start..self.at])
    }

    /// A text between quotes, which comes next.
    fn string(&mut self) -> Option<String> {
        if self.next()? != b'"' {
            return None;
        }
        self.at += 1;
        let mut all = String::new();
        loop {
            let left = &self.text[self.at..];
            let is_end = |byte: u8| byte == b'"' || byte == b'\\' || byte < b' ';
            let plain = left.bytes().position(is_end)?;
            all.push_str(&left[..plain]);
            self.at += plain + 1;
            match left.as_bytes()[plain] {
                b'"' => return Some(all),
                b'\\' => all.push(self.escaped()?),
                _ => return None,
            }
        }
    }

    /// What comes after a backslash.
    fn escaped(&mut self) -> Option<char> {
        let byte = self.next()?;
        self.at += 1;
        Some(match byte {
            b'"' | b'\\' | b'/' => byte.into(),
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            // Half of one is no character.
            b'u' => char::from_u32(self.unit()?)?,
            _ => return None,
        })
    }

    /// Four digits of base 16.
    fn unit(&mut self) -> Option<u32> {
        let digits = self.text.get(self.at..self.at + 4)?;
        let is_so = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        self.at += 4;
        is_so
            .then(|| u32::from_str_radix(digits, 16).ok())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use trame_testing::drawn::{Choices, drawn};
    use trame_testing::tag;

    use super::*;

    /// What the reader of YAML makes of a text.
    fn by_yaml(text: &str) -> Option<Put> {
        super::super::by_yaml(text).ok()
    }

    /// A text that is JSON, or nearly.
    fn text(c: &mut Choices, deep: usize) -> String {
        let space = |c: &mut Choices| c.pick(&["", "", "", " ", "\n", "\t "]);
        let one = match c.below(if deep == 0 { 6 } else { 9 }) {
            0 => c
                .pick(&["true", "false", "null", "nul", "True", "~", ""])
                .to_string(),
            1 | 2 => {
                let whole = c
                    .pick(&[
                        "0",
                        "7",
                        "-1",
                        "-0",
                        "01",
                        "123456789012345678",
                        "9".repeat(19).as_str(),
                    ])
                    .to_string();
                let more = c.pick(&["", "", "", ".5", ".", "e3", "E-07", "e", " 1", "x"]);
                format!("{whole}{more}")
            }
            3..=5 => {
                let part = |c: &mut Choices| {
                    c.pick(&[
                        "a",
                        "é",
                        "\u{10348}",
                        " ",
                        "#",
                        ": ",
                        "\\n",
                        "\\u00e9",
                        "\\ud800\\udf48",
                        "\\ud800",
                        "\\udf48",
                        "\\x",
                        "\\/",
                        "\\\"",
                        "\u{7f}",
                        "\u{85}",
                        "\u{2028}",
                        "\u{80}",
                        "\u{feff}",
                        "\u{ffff}",
                        "\n",
                        "\t",
                        "'",
                    ])
                };
                let parts: String = (0..c.below(4)).map(|_| part(c)).collect();
                format!("\"{parts}\"")
            }
            6 | 7 => {
                let items: Vec<String> = (0..c.below(4)).map(|_| text(c, deep - 1)).collect();
                format!("[{}{}]", items.join(","), c.pick(&["", "", "", ","]))
            }
            _ => {
                let item = |c: &mut Choices| {
                    let name = c.pick(&["\"a\"", "\"b\"", "\"\"", "\"c d\"", "a", "1"]);
                    format!("{name}{}:{}", space(c), text(c, deep - 1))
                };
                let items: Vec<String> = (0..c.below(4)).map(|_| item(c)).collect();
                format!("{{{}}}", items.join(","))
            }
        };
        format!("{}{one}{}", space(c), space(c))
    }

    /// What it reads is what the reader of YAML does: nothing is another
    /// value.
    #[tag(drawn)]
    #[test]
    fn a_text_that_is_json_is_read_as_yaml_is() {
        let (read, left) = (Cell::new(0), Cell::new(0));
        drawn(4000, 80, |c| {
            let text = text(c, 3);
            match values(&text) {
                Some(is) => {
                    assert_eq!(Some(&is), by_yaml(&text).as_ref(), "{text}");
                    read.set(read.get() + 1);
                }
                None => {
                    let is = serde_json::from_str::<serde_json::Value>(&text);
                    let has_halves = text.contains(r"\ud800\udf48");
                    assert!(is.is_err() || has_halves, "{text}: it is JSON");
                    left.set(left.get() + 1);
                }
            }
        });
        assert!(read.get() > 1000 && left.get() > 500, "{read:?} {left:?}");
    }

    /// A list of whole numbers is kept as one, and nothing else is.
    #[test]
    fn whole_numbers_are_kept_together() {
        let most = "9".repeat(18);
        for (text, is) in [
            ("[1, -2 ,\n0]", true),
            (&format!("[{most},-{most}]"), true),
            (&format!("[{most}0]"), false),
            ("[]", false),
            ("[1,2.5]", false),
            ("[1,-0]", false),
            ("[1,\"2\"]", false),
            ("[1,null]", false),
            ("[1,[2]]", false),
        ] {
            let Some(Put::List(list)) = values(text) else {
                panic!("{text}: it is a list");
            };
            assert_eq!(list.is_numbers(), is, "{text}");
            assert_eq!(Some(Put::List(list)), by_yaml(text), "{text}");
        }
        for text in [
            "[01]", "[1,]", "[,1]", "[1 2]", "[1", "[+1]", "[1]]", "[0x1]", "[1_0]",
        ] {
            assert_eq!(values(text), None, "{text}");
        }
    }

    /// It nests as deep as values do, and no deeper.
    #[test]
    fn a_text_that_nests_too_deep_is_left() {
        let nested = |deep: usize| format!("{}{}", "[".repeat(deep), "]".repeat(deep));
        assert!(values(&nested(DEEPEST)).is_some());
        for deep in [DEEPEST + 1, 1 << 20] {
            assert_eq!(values(&nested(deep)), None);
        }
    }
}
