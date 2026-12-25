//! The values of a file as text, on one line.

use std::borrow::Cow;
use std::fmt::{Result, Write};

use super::{Event, Item, Kind};

/// How values are written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// As [`crate::json`] says.
    Json,
    /// So that no two kinds of values look the same.
    Debug,
}

/// What writes a value as what it holds is told ([`Item::tell`]).
struct Printer<W> {
    out: W,
    style: Style,
    /// The lists and the maps that are open.
    open: Vec<Open>,
    /// The key of what comes next was just written.
    keyed: bool,
    /// Nothing more is written once something could not be.
    written: Result,
}

struct Open {
    map: bool,
    empty: bool,
}

impl<W: Write> Printer<W> {
    fn new(out: W, style: Style) -> Printer<W> {
        Printer {
            out,
            style,
            open: Vec::new(),
            keyed: false,
            written: Ok(()),
        }
    }

    #[inline]
    fn write(&mut self, event: Event) {
        if self.written.is_ok() {
            self.written = self.event(event);
        }
    }

    fn event(&mut self, event: Event) -> Result {
        if event == Event::Close {
            let map = self.open.pop().is_some_and(|last| last.map);
            return self.out.write_char(if map { '}' } else { ']' });
        }
        let first = match self.open.last_mut() {
            Some(last) => std::mem::take(&mut last.empty),
            None => true,
        };
        if !(std::mem::take(&mut self.keyed) || first) {
            self.out.write_char(',')?;
        }
        let map = event == Event::Map;
        match event {
            Event::Map | Event::List => {
                self.open.push(Open { map, empty: true });
                self.out.write_char(if map { '{' } else { '[' })
            }
            Event::Key(key) => {
                self.keyed = true;
                match self.style {
                    Style::Json => string(&mut self.out, &name(key))?,
                    Style::Debug => leaf(&mut self.out, key, self.style)?,
                }
                self.out.write_char(':')
            }
            Event::Column(column) => {
                self.out.write_char('[')?;
                for index in 0..column.len() {
                    if index > 0 {
                        self.out.write_char(',')?;
                    }
                    leaf(&mut self.out, column.kind(index), self.style)?;
                }
                self.out.write_char(']')
            }
            Event::Value(kind) => leaf(&mut self.out, kind, self.style),
            Event::Close => Ok(()),
        }
    }
}

/// The values of a file as JSON, on one line, from what is told of them: see
/// [`crate::json`].
pub struct Json(Printer<String>);

impl Default for Json {
    fn default() -> Json {
        Json(Printer::new(String::new(), Style::Json))
    }
}

impl Json {
    #[inline]
    pub fn write(&mut self, event: Event) {
        self.0.write(event);
    }

    pub fn finish(self) -> String {
        self.0.written.expect("a string takes it all");
        self.0.out
    }
}

pub(super) fn print(out: &mut impl Write, item: Item, style: Style) -> Result {
    let mut printer = Printer::new(out, style);
    item.tell(|event| printer.write(event));
    printer.written
}

/// The key of a map as text. JSON has none but strings: a number, a truth or
/// a null is the text it is written as.
pub(super) fn name(key: Kind<'_>) -> Cow<'_, str> {
    if let Kind::Str(text) = key {
        return text.into();
    }
    let mut written = String::new();
    leaf(&mut written, key, Style::Json).expect("a string takes it all");
    // Bytes and a float that is not finite are strings there too.
    let quoted = written.strip_prefix('"');
    match quoted.and_then(|rest| rest.strip_suffix('"')) {
        Some(text) => text.to_string().into(),
        None => written.into(),
    }
}

/// A value that holds no other.
fn leaf(out: &mut impl Write, kind: Kind, style: Style) -> Result {
    let json = style == Style::Json;
    match kind {
        Kind::Null => out.write_str("null"),
        Kind::Bool(value) => write!(out, "{value}"),
        // Most are written many times faster as what they fit in.
        Kind::Int(value) => match i64::try_from(value) {
            Ok(value) => write!(out, "{value}"),
            Err(_) => write!(out, "{value}"),
        },
        // With the digits that give it back and no more.
        Kind::Float(value) if json => match name_of(value) {
            Some(name) => string(out, name),
            None => write!(out, "{value}"),
        },
        Kind::Single(value) if json => match name_of(value.into()) {
            Some(name) => string(out, name),
            None => write!(out, "{value}"),
        },
        Kind::Float(value) => write!(out, "{value:?}"),
        Kind::Single(value) => write!(out, "{value:?}f32"),
        Kind::Str(text) => string(out, text),
        Kind::Bytes(bytes) => hex(out, bytes, style),
        Kind::Named { name, value } if json => {
            out.write_str("{\"name\":")?;
            string(out, name)?;
            write!(out, ",\"value\":{value}}}")
        }
        Kind::Named { name, value } => write!(out, "{name}={value}"),
        Kind::Undecoded { encoding, bytes } => {
            out.write_str("{\"encoding\":")?;
            leaf(out, encoding.map_or(Kind::Null, Kind::Str), style)?;
            out.write_str(",\"bytes\":")?;
            hex(out, bytes, style)?;
            out.write_char('}')
        }
        Kind::Path(path) if json => {
            out.write_str("{\"path\":")?;
            string(out, path)?;
            out.write_char('}')
        }
        Kind::Path(path) => {
            out.write_char('@')?;
            string(out, path)
        }
        // Told by what is in them.
        Kind::List(_) | Kind::Map(_) => Ok(()),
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
        if let super::Node::Int(number) = self.node() {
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
