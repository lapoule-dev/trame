//! The values of a file as text, on one line.

use std::borrow::Cow;
use std::fmt::{Result, Write};

use super::{Item, Node};

/// How values are written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// As [`crate::json`] says.
    Json,
    /// So that no two kinds of values look the same.
    Debug,
}

/// A list or a map being written.
struct Open<'c> {
    /// What comes next in it, and how many are left.
    next: Item<'c>,
    left: usize,
    map: bool,
    empty: bool,
}

pub(super) fn print(out: &mut impl Write, item: Item, style: Style) -> Result {
    let mut open: Vec<Open> = Vec::new();
    let mut item = item;
    loop {
        let held = match item.of.node(item.at) {
            Node::List(held) => Some((held, false)),
            Node::Map(held) => Some((held, true)),
            _ => None,
        };
        match held {
            Some((held, map)) => {
                out.write_char(if map { '{' } else { '[' })?;
                open.push(Open {
                    next: Item {
                        at: item.at + 1,
                        ..item
                    },
                    left: held.count,
                    map,
                    empty: true,
                });
            }
            None => leaf(out, item, style)?,
        }
        while let Some(done) = open.pop_if(|last| last.left == 0) {
            out.write_char(if done.map { '}' } else { ']' })?;
        }
        let Some(last) = open.last_mut() else {
            return Ok(());
        };
        if !last.empty {
            out.write_char(',')?;
        }
        last.empty = false;
        last.left -= 1;
        item = last.next;
        if last.map {
            key(out, item, style)?;
            out.write_char(':')?;
            item = item.after();
        }
        last.next = item.after();
    }
}

/// The key of a map.
fn key(out: &mut impl Write, item: Item, style: Style) -> Result {
    match style {
        Style::Json => string(out, &name(item)),
        Style::Debug => leaf(out, item, style),
    }
}

/// The key of a map as text. JSON has none but strings: a number, a truth or
/// a null is the text it is written as.
pub(super) fn name(item: Item<'_>) -> Cow<'_, str> {
    if let Some(text) = item.as_str() {
        return text.into();
    }
    let mut written = String::new();
    leaf(&mut written, item, Style::Json).expect("a string takes it all");
    // Bytes and a float that is not finite are strings there too.
    let quoted = written.strip_prefix('"');
    match quoted.and_then(|rest| rest.strip_suffix('"')) {
        Some(text) => text.to_string().into(),
        None => written.into(),
    }
}

/// A value that holds no other.
fn leaf(out: &mut impl Write, Item { of, at }: Item, style: Style) -> Result {
    let json = style == Style::Json;
    match of.node(at) {
        Node::Null => out.write_str("null"),
        Node::Bool(value) => write!(out, "{value}"),
        Node::Int(value) => write!(out, "{value}"),
        Node::Unsigned(value) => write!(out, "{value}"),
        Node::Wide(at) => write!(out, "{}", of.wide[at]),
        // With the digits that give it back and no more.
        Node::Float(value) if json => match name_of(value) {
            Some(name) => string(out, name),
            None => write!(out, "{value}"),
        },
        Node::Single(value) if json => match name_of(value.into()) {
            Some(name) => string(out, name),
            None => write!(out, "{value}"),
        },
        Node::Float(value) => write!(out, "{value:?}"),
        Node::Single(value) => write!(out, "{value:?}f32"),
        Node::Str(_) | Node::MadeStr(..) => string(out, of.text_at(at)),
        Node::Bytes(_) | Node::MadeBytes(..) => hex(out, of.bytes_at(at), style),
        Node::Named if json => {
            out.write_str("{\"name\":")?;
            string(out, of.text_at(at + 1))?;
            write!(out, ",\"value\":{}}}", of.int_at(at + 2))
        }
        Node::Named => write!(out, "{}={}", of.text_at(at + 1), of.int_at(at + 2)),
        Node::Undecoded => {
            out.write_str("{\"encoding\":")?;
            leaf(out, Item { of, at: at + 1 }, style)?;
            out.write_str(",\"bytes\":")?;
            hex(out, of.bytes_at(at + 2), style)?;
            out.write_char('}')
        }
        Node::Path if json => {
            out.write_str("{\"path\":")?;
            string(out, of.text_at(at + 1))?;
            out.write_char('}')
        }
        Node::Path => {
            out.write_char('@')?;
            string(out, of.text_at(at + 1))
        }
        // Written by what goes through them.
        Node::List(_) | Node::Map(_) => Ok(()),
    }
}

/// What JSON is given for a float that is not finite.
fn name_of(value: f64) -> Option<&'static str> {
    match value {
        value if value.is_finite() => None,
        value if value.is_nan() => Some("NaN"),
        f64::INFINITY => Some("Infinity"),
        _ => Some("-Infinity"),
    }
}

/// Two digits for each byte.
fn hex(out: &mut impl Write, bytes: &[u8], style: Style) -> Result {
    out.write_str(if style == Style::Json { "\"" } else { "x\"" })?;
    for byte in bytes {
        for digit in [byte >> 4, byte & 15] {
            out.write_char(char::from(b"0123456789abcdef"[usize::from(digit)]))?;
        }
    }
    out.write_char('"')
}

/// A string of JSON: quotes, backslashes and control characters escaped.
fn string(out: &mut impl Write, text: &str) -> Result {
    out.write_char('"')?;
    let mut start = 0;
    for (at, byte) in text.bytes().enumerate() {
        if byte >= b' ' && byte != b'"' && byte != b'\\' {
            continue;
        }
        out.write_str(&text[start..at])?;
        start = at + 1;
        match byte {
            b'"' => out.write_str("\\\"")?,
            b'\\' => out.write_str("\\\\")?,
            b'\n' => out.write_str("\\n")?,
            b'\r' => out.write_str("\\r")?,
            b'\t' => out.write_str("\\t")?,
            byte => write!(out, "\\u{byte:04x}")?,
        }
    }
    out.write_str(&text[start..])?;
    out.write_char('"')
}

/// How many bytes were written.
struct Count(usize);

impl Write for Count {
    fn write_str(&mut self, text: &str) -> Result {
        self.0 += text.len();
        Ok(())
    }
}

impl Item<'_> {
    /// How many bytes it is written with, as JSON.
    pub(crate) fn written(self) -> usize {
        if let super::Kind::Int(number) = self.kind() {
            let digits = 1 + number.unsigned_abs().checked_ilog10().unwrap_or(0);
            return digits as usize + usize::from(number < 0);
        }
        let mut count = Count(0);
        print(&mut count, self, Style::Json).expect("counting takes it all");
        count.0
    }
}

#[cfg(test)]
mod tests {
    use crate::contents::{Builder, Item};

    #[test]
    fn a_number_is_as_long_as_it_is_written() {
        let powers = (0..38).map(|power| 10i128.pow(power));
        let edges = [0, i128::MAX, i128::MIN, i64::MAX.into(), i64::MIN.into()];
        for number in powers.flat_map(|one| [one, one - 1, -one]).chain(edges) {
            let mut to = Builder::default();
            to.int(number);
            let values = to.finish();
            let item: Item = values.root();
            assert_eq!(item.written(), number.to_string().len(), "{number}");
        }
    }
}
