//! Writing a value: each part after the one before it.

use std::collections::HashMap;

use super::{Event, Found, Item, Kind, tag};

/// Writes one value, a part at a time. What holds others is opened, filled
/// and closed; in a structure each value comes after its name.
#[derive(Default)]
pub(crate) struct Builder {
    names: Vec<u8>,
    /// Where each name is in `names`.
    known: HashMap<String, usize>,
    value: Vec<u8>,
    /// Where the length of each list and structure being filled goes.
    open: Vec<usize>,
    nested: usize,
}

/// A whole number of any size: seven bits to a byte, the lowest first, and
/// the highest bit of a byte says that another follows.
fn count(out: &mut Vec<u8>, mut value: u128) {
    loop {
        let low = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            return out.push(low);
        }
        out.push(low | 0x80);
    }
}

/// How many bytes [`count`] writes.
fn counted(value: u128) -> usize {
    (u128::BITS - value.leading_zeros()).div_ceil(7).max(1) as usize
}

/// How many bytes a whole number takes.
pub(crate) fn size_of_int(value: i128) -> usize {
    1 + counted(unsigned(value))
}

/// How many bytes text or bytes take that are so long.
pub(crate) fn size_of_chunk(len: usize) -> usize {
    1 + counted(len as u128) + len
}

/// A number with a sign as one without: those near 0 stay small.
fn unsigned(value: i128) -> u128 {
    ((value << 1) ^ (value >> 127)) as u128
}

impl Builder {
    /// Where a name is among the names, added there when it is new.
    fn name(&mut self, name: &str) -> u128 {
        if let Some(&at) = self.known.get(name) {
            return at as u128;
        }
        let at = self.names.len();
        self.known.insert(name.into(), at);
        count(&mut self.names, name.len() as u128);
        self.names.extend_from_slice(name.as_bytes());
        at as u128
    }

    fn chunk(&mut self, tag: u8, bytes: &[u8]) {
        self.value.push(tag);
        self.rest(bytes);
    }

    fn rest(&mut self, bytes: &[u8]) {
        count(&mut self.value, bytes.len() as u128);
        self.value.extend_from_slice(bytes);
    }

    pub fn null(&mut self) {
        self.value.push(tag::NULL);
    }

    pub fn bool(&mut self, value: bool) {
        self.value.push(if value { tag::TRUE } else { tag::FALSE });
    }

    pub fn int(&mut self, value: i128) {
        self.value.push(tag::INT);
        count(&mut self.value, unsigned(value));
    }

    pub fn float(&mut self, value: f64) {
        self.value.push(tag::FLOAT);
        self.value.extend_from_slice(&value.to_bits().to_le_bytes());
    }

    pub fn single(&mut self, value: f32) {
        self.value.push(tag::SINGLE);
        self.value.extend_from_slice(&value.to_bits().to_le_bytes());
    }

    pub fn text(&mut self, value: &str) {
        self.chunk(tag::TEXT, value.as_bytes());
    }

    pub fn bytes(&mut self, value: &[u8]) {
        self.chunk(tag::BYTES, value);
    }

    pub fn named(&mut self, name: &str, value: i128) {
        let name = self.name(name);
        self.value.push(tag::NAMED);
        count(&mut self.value, name);
        count(&mut self.value, unsigned(value));
    }

    pub fn undecoded(&mut self, encoding: Option<&str>, bytes: &[u8]) {
        // Nothing is 0, and a name is one more than where it is.
        let name = encoding.map_or(0, |name| self.name(name) + 1);
        self.value.push(tag::UNDECODED);
        count(&mut self.value, name);
        self.rest(bytes);
    }

    pub fn path(&mut self, path: &str) {
        self.chunk(tag::PATH, path.as_bytes());
    }

    /// The name of the member that comes next.
    pub fn key(&mut self, name: &str) {
        let name = self.name(name);
        count(&mut self.value, name);
    }

    pub fn list(&mut self) {
        self.opened(tag::LIST);
    }

    pub fn structure(&mut self) {
        self.opened(tag::STRUCTURE);
    }

    fn opened(&mut self, tag: u8) {
        self.value.push(tag);
        self.open.push(self.value.len());
        self.value.extend_from_slice(&[0; size_of::<u64>()]);
        self.nested = self.nested.max(self.open.len());
    }

    /// Ends the list or the structure opened last.
    pub fn close(&mut self) {
        if let Some(at) = self.open.pop() {
            let first = at + size_of::<u64>();
            let held = (self.value.len() - first) as u64;
            self.value[at..first].copy_from_slice(&held.to_le_bytes());
        }
    }

    /// A value that was found, as it is.
    pub fn found(&mut self, item: Item) {
        for event in item.events() {
            let kind = match event {
                Event::Key(name) => {
                    self.key(name);
                    continue;
                }
                Event::Close => {
                    self.close();
                    continue;
                }
                Event::Value(kind) => kind,
            };
            match kind {
                Kind::Null => self.null(),
                Kind::Bool(value) => self.bool(value),
                Kind::Int(value) => self.int(value),
                Kind::Named { name, value } => self.named(name, value),
                Kind::Float(value) => self.float(value),
                Kind::Single(value) => self.single(value),
                Kind::Text(text) => self.text(text),
                Kind::Bytes(bytes) => self.bytes(bytes),
                Kind::Undecoded { encoding, bytes } => self.undecoded(encoding, bytes),
                Kind::Path(path) => self.path(path),
                Kind::List(_) => self.list(),
                Kind::Structure(_) => self.structure(),
            }
        }
    }

    pub fn finish(self) -> Found {
        debug_assert!(self.open.is_empty(), "something is still open");
        Found {
            names: self.names,
            value: self.value,
            nested: self.nested,
        }
    }
}
