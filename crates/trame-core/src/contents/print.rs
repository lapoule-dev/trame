//! The values of a file as text, on one line.

use std::borrow::Cow;
use std::fmt::{Display, Error, Result, Write};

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
    /// What closes the lists and the maps that are open.
    open: Vec<char>,
    /// What comes next is the first of a list or of a map, or has its key
    /// before it.
    first: bool,
    /// Nothing more is written once something could not be.
    written: Result,
}

impl<W: Write> Printer<W> {
    fn new(out: W, style: Style) -> Printer<W> {
        Printer {
            out,
            style,
            open: Vec::new(),
            first: true,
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
        let first = std::mem::replace(&mut self.first, false);
        if event == Event::Close {
            return self
                .open
                .pop()
                .map_or(Ok(()), |end| self.out.write_char(end));
        }
        if !first {
            self.out.write_char(',')?;
        }
        match event {
            Event::Map => self.begin('{', '}'),
            Event::List => self.begin('[', ']'),
            Event::Key(key) => {
                self.first = true;
                match (self.style, key) {
                    (Style::Json, Kind::Str(name)) => string(&mut self.out, name)?,
                    (Style::Json, key) => string(&mut self.out, &name(key))?,
                    (Style::Debug, key) => leaf(&mut self.out, key, self.style)?,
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

    fn begin(&mut self, begin: char, end: char) -> Result {
        self.first = true;
        self.open.push(end);
        self.out.write_char(begin)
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
pub(crate) fn name(key: Kind<'_>) -> Cow<'_, str> {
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
        Kind::Int(value) => int(out, value),
        Kind::Float(value) if json => match name_of(value) {
            Some(name) => string(out, name),
            None => float(out, value),
        },
        Kind::Single(value) if json => match name_of(value.into()) {
            Some(name) => string(out, name),
            None => float(out, value),
        },
        Kind::Float(value) => write!(out, "{value:?}"),
        Kind::Single(value) => write!(out, "{value:?}f32"),
        Kind::Str(text) => string(out, text),
        Kind::Bytes(bytes) => hex(out, bytes, style),
        Kind::Named { name, value } if json => {
            out.write_str("{\"name\":")?;
            string(out, name)?;
            out.write_str(",\"value\":")?;
            int(out, value)?;
            out.write_char('}')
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
pub(crate) fn name_of(value: f64) -> Option<&'static str> {
    match value {
        value if value.is_finite() => None,
        value if value.is_nan() => Some("NaN"),
        f64::INFINITY => Some("Infinity"),
        _ => Some("-Infinity"),
    }
}

pub(crate) fn int(out: &mut impl Write, value: i128) -> Result {
    let mut digits = itoa::Buffer::new();
    // Most are written many times faster as what they fit in.
    out.write_str(match i64::try_from(value) {
        Ok(value) => digits.format(value),
        Err(_) => digits.format(value),
    })
}

/// A float that is finite, with the digits that give it back and no more.
pub(crate) fn float(out: &mut impl Write, value: impl zmij::Float + Display) -> Result {
    let mut digits = zmij::Buffer::new();
    let text = digits.format_finite(value);
    match text.contains('e') {
        // Powers of ten are written out.
        true => write!(out, "{value}"),
        false => out.write_str(text.strip_suffix(".0").unwrap_or(text)),
    }
}

/// Two digits for each byte.
fn hex(out: &mut impl Write, bytes: &[u8], style: Style) -> Result {
    out.write_str(if style == Style::Json { "\"" } else { "x\"" })?;
    let mut digits = [0; 512];
    for bytes in bytes.chunks(digits.len() / 2) {
        out.write_str(faster_hex::hex_encode(bytes, &mut digits).map_err(|_| Error)?)?;
    }
    out.write_char('"')
}

/// A text as a string of JSON, between quotes.
pub fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    // Nothing fails to be put in a string.
    let _ = string(&mut out, text);
    out
}

/// A string of JSON: quotes, backslashes and control characters escaped.
fn string(out: &mut impl Write, text: &str) -> Result {
    out.write_char('"')?;
    let mut left = text;
    while let Some(at) = escaped(left.as_bytes()) {
        out.write_str(&left[..at])?;
        match left.as_bytes()[at] {
            b'"' => out.write_str("\\\"")?,
            b'\\' => out.write_str("\\\\")?,
            b'\n' => out.write_str("\\n")?,
            b'\r' => out.write_str("\\r")?,
            b'\t' => out.write_str("\\t")?,
            byte => write!(out, "\\u{byte:04x}")?,
        }
        left = &left[at + 1..];
    }
    out.write_str(left)?;
    out.write_char('"')
}

/// The first byte that a string of JSON does not hold as it is.
fn escaped(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < BLOCK {
        return escaped_in_words(bytes);
    }
    let past = plain(bytes);
    escaped_in_words(&bytes[past..]).map(|at| past + at)
}

/// The same, eight bytes at a time.
fn escaped_in_words(bytes: &[u8]) -> Option<usize> {
    let (words, last) = bytes.as_chunks();
    let mut words = words.iter().map(|word| u64::from_le_bytes(*word));
    let last = last
        .iter()
        .fold(0, |word, byte| word << 8 | u64::from(!byte));
    if !words.any(some_escaped) && !some_escaped(!last) {
        return None;
    }
    bytes.iter().position(is_escaped)
}

fn is_escaped(byte: &u8) -> bool {
    (*byte < b' ') | (*byte == b'"') | (*byte == b'\\')
}

const BLOCK: usize = 64;

/// How many bytes come before the first block of a long string that has
/// something to escape, or before what is left past its last block.
#[multiversion::multiversion(targets("x86_64+avx2"))]
fn plain(bytes: &[u8]) -> usize {
    let blocks = bytes.as_chunks::<BLOCK>().0.iter();
    // Every byte of a block is looked at, so that many are at once.
    let is_plain =
        |block: &&[u8; BLOCK]| !block.iter().fold(false, |any, one| any | is_escaped(one));
    BLOCK * blocks.take_while(is_plain).count()
}

/// Whether one of eight bytes is such a byte.
fn some_escaped(word: u64) -> bool {
    const EACH: u64 = u64::MAX / 255;
    let below = |word: u64, least: u8| word.wrapping_sub(EACH * u64::from(least)) & !word;
    let same = |byte: u8| below(word ^ (EACH * u64::from(byte)), 1);
    (below(word, b' ') | same(b'"') | same(b'\\')) & (EACH << 7) != 0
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
    use trame_testing::drawn::{Choices, drawn};

    use super::{Kind, Style, leaf};
    use crate::contents::{Builder, Item};

    fn json(kind: Kind) -> String {
        let mut written = String::new();
        leaf(&mut written, kind, Style::Json).unwrap();
        written
    }

    /// What a string escapes, what stands next to it, and characters whose
    /// bytes are those with their high bit set.
    #[test]
    fn a_string_is_read_back_as_it_was() {
        let edges = "\0\u{1}\t\n\r\u{1f} !\"#[\\]az\u{7f}\u{80}\u{a0}\u{a2}\u{dc}é€😀";
        let edges: Vec<char> = edges.chars().collect();
        drawn(2000, 61, |c: &mut Choices| {
            let plain = c.below(12);
            let text = (0..c.below(40)).map(|_| match c.below(12) < plain {
                true => 'a',
                false => c.pick(&edges),
            });
            let text: String = text.collect();
            // After more of what is written as it is than a block holds.
            let text = "é".repeat(c.below(80)) + &text;
            let written = json(Kind::Str(&text));
            let read: String = serde_json::from_str(&written).expect(&written);
            assert_eq!(read, text, "{written}");
        });
    }

    /// Any float, and those that people write: no power of ten, no point
    /// where nothing follows it, and the shortest of the texts that give the
    /// float back.
    #[test]
    fn a_float_is_read_back_as_it_was() {
        drawn(20_000, 8, |c: &mut Choices| {
            let bits = (0..8).fold(0, |bits, _| bits << 8 | u64::from(c.byte()));
            let written = (bits >> 40) as f64 / 10f64.powi((bits % 12) as i32);
            for value in [f64::from_bits(bits), written, -written.trunc()] {
                if value.is_finite() {
                    let text = json(Kind::Float(value));
                    assert_eq!(text.parse::<f64>().unwrap().to_bits(), value.to_bits());
                    assert_eq!(text.len(), value.to_string().len(), "{text} {value}");
                    assert!(!text.contains('e') && !text.ends_with(".0"), "{text}");
                }
                let single = value as f32;
                if single.is_finite() {
                    let text = json(Kind::Single(single));
                    assert_eq!(text.parse::<f32>().unwrap().to_bits(), single.to_bits());
                    assert_eq!(text.len(), single.to_string().len(), "{text} {single}");
                }
            }
        });
    }

    #[test]
    fn bytes_are_written_with_two_digits_each() {
        let bytes: Vec<u8> = (0..=255).chain(0..=255).collect();
        for len in 0..bytes.len() {
            let digits: String = bytes[..len].iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(json(Kind::Bytes(&bytes[..len])), format!("\"{digits}\""));
        }
    }

    #[test]
    fn a_number_is_written_as_it_is_and_its_length_is_known_before() {
        let powers = (0..38).map(|power| 10i128.pow(power));
        let edges = [0, i128::MAX, i128::MIN, i64::MAX.into(), i64::MIN.into()];
        for number in powers.flat_map(|one| [one, one - 1, -one]).chain(edges) {
            let mut to = Builder::default();
            to.int(number);
            let values = to.finish();
            let item: Item = values.root();
            assert_eq!(item.written(), number.to_string().len(), "{number}");
            assert_eq!(json(item.kind()), number.to_string());
        }
    }
}
