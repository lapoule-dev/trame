//! Structures of Thrift that are kept, changed and written.
//!
//! What a footer says is kept whole, with the fields that nothing here knows:
//! what is not changed is written as it was read.

use crate::Item;

use super::Error;
use super::thrift::{Fields, int, missing};

/// The types of the compact protocol.
pub const I16: u8 = 4;
pub const I32: u8 = 5;
pub const I64: u8 = 6;
pub const BINARY: u8 = 8;
const TRUE: u8 = 1;
const FALSE: u8 = 2;
pub const LIST: u8 = 9;
const MAP: u8 = 11;
pub const STRUCT: u8 = 12;

/// The most structures, lists and maps that hold one another in what is
/// kept: a schema is a list, and nothing that the format has is as deep.
const MOST_DEPTH: usize = 64;

/// A value.
#[derive(Clone, Debug, PartialEq)]
pub enum Tree {
    /// A boolean field, or a byte, or an element of a list of either: the
    /// type of a boolean field is its value, and it has no other.
    Byte(u8),
    Int(i64),
    /// Those of a length that the type says: a float, a UUID.
    Fixed(Vec<u8>),
    Binary(Vec<u8>),
    /// A list or a set, and the type of its elements.
    List(u8, Vec<Tree>),
    /// The types of the keys and of the values, on four bits each.
    Map(u8, Vec<(Tree, Tree)>),
    Struct(Struct),
}

/// The fields of a structure, in their order: the number of each, its type
/// and its value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Struct(Vec<(i64, u8, Tree)>);

fn number(item: Item) -> Result<u8, Error> {
    let number = item.as_int().and_then(|number| u8::try_from(number).ok());
    number.ok_or_else(missing)
}

impl Tree {
    fn of(kind: u8, item: Item, depth: usize) -> Result<Tree, Error> {
        let deeper = || depth.checked_sub(1).ok_or_else(missing);
        let bytes = |item: Item| {
            let bytes = item.get("bytes").and_then(Item::as_bytes);
            bytes.map(<[u8]>::to_vec).ok_or_else(missing)
        };
        Ok(match kind {
            1..=3 => Tree::Byte(number(item)?),
            I16..=I64 => Tree::Int(int(item)?),
            BINARY => Tree::Binary(bytes(item)?),
            7 | 13 => Tree::Fixed(bytes(item)?),
            LIST | 10 => {
                let depth = deeper()?;
                let kind = number(item.get("header").ok_or_else(missing)?)? & 15;
                let items = super::thrift::list(item)?;
                let items = items.map(|item| Tree::of(kind, item, depth));
                Tree::List(kind, items.collect::<Result<_, Error>>()?)
            }
            MAP => {
                let depth = deeper()?;
                let kinds = item.get("kinds").filter(|kinds| !kinds.is_null());
                let Some(kinds) = kinds.map(number).transpose()? else {
                    return Ok(Tree::Map(0, Vec::new()));
                };
                let entries = item.get("entries").and_then(Item::as_list);
                let entries = entries.ok_or_else(missing)?.map(|entry| {
                    let one = |name, kind| {
                        let held = entry.get(name).and_then(|held| held.get("value"));
                        Tree::of(kind, held.ok_or_else(missing)?, depth)
                    };
                    Ok((one("key", kinds >> 4)?, one("value", kinds & 15)?))
                });
                Tree::Map(kinds, entries.collect::<Result<_, Error>>()?)
            }
            STRUCT => Tree::Struct(Struct::within(&Fields::of(item)?, deeper()?)?),
            _ => return Err(missing()),
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Tree::Byte(byte) => out.push(*byte),
            Tree::Int(number) => zigzag(*number, out),
            Tree::Fixed(bytes) => out.extend(bytes),
            Tree::Binary(bytes) => {
                varint(bytes.len() as u64, out);
                out.extend(bytes);
            }
            Tree::List(kind, items) => {
                match u8::try_from(items.len()) {
                    Ok(few @ 0..15) => out.push(few << 4 | kind),
                    _ => {
                        out.push(0xf0 | kind);
                        varint(items.len() as u64, out);
                    }
                }
                items.iter().for_each(|item| item.write(out));
            }
            Tree::Map(kinds, entries) => {
                varint(entries.len() as u64, out);
                if !entries.is_empty() {
                    out.push(*kinds);
                }
                for (key, value) in entries {
                    key.write(out);
                    value.write(out);
                }
            }
            Tree::Struct(fields) => fields.write(out),
        }
    }

    pub fn as_struct(&self) -> Option<&Struct> {
        match self {
            Tree::Struct(fields) => Some(fields),
            _ => None,
        }
    }
}

impl Struct {
    /// Everything that a structure holds.
    pub fn of(fields: &Fields) -> Result<Struct, Error> {
        Struct::within(fields, MOST_DEPTH)
    }

    fn within(fields: &Fields, depth: usize) -> Result<Struct, Error> {
        let fields = fields.all().map(|(id, kind, value)| {
            let value = match (kind, value) {
                (TRUE | FALSE, _) => Tree::Byte(kind),
                (_, Some(value)) => Tree::of(kind, value, depth)?,
                (_, None) => return Err(missing()),
            };
            Ok((id, kind, value))
        });
        Ok(Struct(fields.collect::<Result<_, Error>>()?))
    }

    pub fn get(&self, id: i64) -> Option<&Tree> {
        let field = self.0.iter().find(|field| field.0 == id)?;
        Some(&field.2)
    }

    pub fn has(&self, id: i64) -> bool {
        self.get(id).is_some()
    }

    pub fn int(&self, id: i64) -> Option<i64> {
        match self.get(id)? {
            Tree::Int(number) => Some(*number),
            _ => None,
        }
    }

    pub fn structure(&self, id: i64) -> Option<&Struct> {
        self.get(id)?.as_struct()
    }

    /// The numbers of the fields that are there.
    pub fn ids(&self) -> impl Iterator<Item = i64> {
        self.0.iter().map(|field| field.0)
    }

    /// The structures of a list of them: none when it is not there.
    pub fn list(&self, id: i64) -> impl ExactSizeIterator<Item = &Struct> {
        const NONE: &Struct = &Struct(Vec::new());
        let items = match self.get(id) {
            Some(Tree::List(STRUCT, items)) => &items[..],
            _ => &[],
        };
        items.iter().map(|item| item.as_struct().unwrap_or(NONE))
    }

    /// The number of the first field, the only one of a union.
    pub fn first(&self) -> Option<i64> {
        self.0.first().map(|field| field.0)
    }

    /// Keeps the fields whose numbers are these.
    pub fn keep(&mut self, ids: impl Fn(i64) -> bool) {
        self.0.retain(|field| ids(field.0));
    }

    /// Gives a field its value, in the place that it has or in that of its
    /// number.
    pub fn set(&mut self, id: i64, kind: u8, value: Tree) {
        match self.0.iter_mut().find(|field| field.0 == id) {
            Some(field) => *field = (id, kind, value),
            None => {
                let after = self.0.iter().position(|field| field.0 > id);
                let at = after.unwrap_or(self.0.len());
                self.0.insert(at, (id, kind, value));
            }
        }
    }

    /// The same, as the end of a structure that is being made.
    pub fn with(mut self, id: i64, kind: u8, value: Tree) -> Struct {
        self.set(id, kind, value);
        self
    }

    pub fn with_int(self, id: i64, number: i64) -> Struct {
        self.with(id, I32, Tree::Int(number))
    }

    pub fn with_long(self, id: i64, number: i64) -> Struct {
        self.with(id, I64, Tree::Int(number))
    }

    pub fn with_flag(self, id: i64, flag: bool) -> Struct {
        let kind = if flag { TRUE } else { FALSE };
        self.with(id, kind, Tree::Byte(kind))
    }

    pub fn with_bytes(self, id: i64, bytes: impl Into<Vec<u8>>) -> Struct {
        self.with(id, BINARY, Tree::Binary(bytes.into()))
    }

    pub fn with_struct(self, id: i64, held: Struct) -> Struct {
        self.with(id, STRUCT, Tree::Struct(held))
    }

    pub fn with_list(self, id: i64, kind: u8, items: Vec<Tree>) -> Struct {
        self.with(id, LIST, Tree::List(kind, items))
    }

    pub fn with_structs(self, id: i64, items: Vec<Struct>) -> Struct {
        let items = items.into_iter().map(Tree::Struct);
        self.with_list(id, STRUCT, items.collect())
    }

    pub fn with_longs(self, id: i64, numbers: impl IntoIterator<Item = i64>) -> Struct {
        self.with_list(id, I64, numbers.into_iter().map(Tree::Int).collect())
    }

    /// A list of booleans: the type of its elements is that of one that is
    /// true, as most write it.
    pub fn with_flags(self, id: i64, flags: impl IntoIterator<Item = bool>) -> Struct {
        let flags = flags
            .into_iter()
            .map(|flag| if flag { TRUE } else { FALSE });
        self.with_list(id, TRUE, flags.map(Tree::Byte).collect())
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        let mut last = 0;
        for (id, kind, value) in &self.0 {
            match id - last {
                delta @ 1..=15 => out.push((delta as u8) << 4 | kind),
                _ => {
                    out.push(*kind);
                    zigzag(*id, out);
                }
            }
            if !matches!(*kind, TRUE | FALSE) {
                value.write(out);
            }
            last = *id;
        }
        out.push(0);
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }
}

/// A number in groups of seven bits, the lowest first.
pub fn varint(mut number: u64, out: &mut Vec<u8>) {
    while number > 127 {
        out.push(number as u8 | 128);
        number >>= 7;
    }
    out.push(number as u8);
}

/// The same for a number that may be negative: 0, -1, 1, -2 are 0, 1, 2, 3.
pub fn zigzag(number: i64, out: &mut Vec<u8>) {
    varint((number << 1 ^ number >> 63) as u64, out);
}

#[cfg(test)]
mod tests {
    use super::super::thrift;
    use super::*;
    use trame_testing::drawn::{Choices, drawn};

    fn tree(c: &mut Choices, depth: usize) -> (u8, Tree) {
        let deep = if depth == 0 { 7 } else { 11 };
        let int = |c: &mut Choices| {
            let bytes = std::array::from_fn(|_| c.byte());
            i64::from_le_bytes(bytes) >> c.below(64)
        };
        match c.below(deep) {
            0 => (I32, Tree::Int(int(c))),
            1 => (I64, Tree::Int(int(c))),
            2 => (I16, Tree::Int(int(c))),
            3 => (3, Tree::Byte(c.byte())),
            4 => (BINARY, Tree::Binary(c.bytes(200))),
            5 => (7, Tree::Fixed((0..8).map(|_| c.byte()).collect())),
            6 => (13, Tree::Fixed((0..16).map(|_| c.byte()).collect())),
            7 => (STRUCT, Tree::Struct(structure(c, depth - 1))),
            8 | 9 => {
                let (kind, one) = tree(c, depth - 1);
                let all = vec![one; c.pick(&[0, 1, 14, 15, 200])];
                (c.pick(&[LIST, 10]), Tree::List(kind, all))
            }
            _ => {
                let (key, value) = (tree(c, 0), tree(c, depth - 1));
                let all = vec![(key.1, value.1); c.below(3)];
                let kinds = if all.is_empty() {
                    0
                } else {
                    key.0 << 4 | value.0
                };
                (MAP, Tree::Map(kinds, all))
            }
        }
    }

    fn structure(c: &mut Choices, depth: usize) -> Struct {
        let (mut id, mut all) = (0, Struct::default());
        for _ in 0..c.below(4) {
            id += c.pick(&[1, 2, 15, 16, 32_000]);
            all = match c.one_in(4) {
                true => all.with_flag(id, c.one_in(2)),
                false => {
                    let (kind, value) = tree(c, depth);
                    all.with(id, kind, value)
                }
            };
        }
        all
    }

    #[test]
    fn what_is_written_is_what_is_read() {
        drawn(300, 400, |c| {
            let all = structure(c, 3);
            let mut bytes = all.bytes();
            let end = bytes.len();
            bytes.extend(b"weft");
            let read = thrift::structure(&bytes, |fields, end| Ok((Struct::of(&fields)?, end)));
            assert_eq!(read, Ok((all, end)));
        });
    }

    #[test]
    fn a_field_stands_where_its_number_says() {
        let mut all = Struct::default().with_int(3, 1).with_int(1, 2);
        all.set(2, I64, Tree::Int(5));
        assert_eq!(all.bytes(), [0x15, 4, 0x16, 10, 0x15, 2, 0]);
        all.set(3, I32, Tree::Int(-1));
        all.keep(|id| id != 1);
        assert_eq!(
            (all.int(3), all.int(1), all.first()),
            (Some(-1), None, Some(2))
        );
    }

    #[test]
    fn what_is_too_deep_is_an_error() {
        let nested = |depth| {
            (0..depth).fold(Struct::default(), |held, _| {
                Struct::default().with_struct(1, held)
            })
        };
        let read = |depth| {
            thrift::structure(&nested(depth).bytes(), |fields, _| Struct::of(&fields)).is_ok()
        };
        assert!(read(MOST_DEPTH));
        assert!(!read(MOST_DEPTH + 1));
    }
}
