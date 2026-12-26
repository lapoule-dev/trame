//! The structures of Thrift, read by the parser that `thrift_compact.ksy`
//! gives.

use std::sync::LazyLock;

use crate::{Engine, Item, Parser};

use super::{Error, METADATA, metadata};

pub fn bad(why: impl Into<String>) -> Error {
    Error(why.into())
}

pub fn missing() -> Error {
    bad("metadata of another shape than the format says")
}

/// Made once for the whole process, from the formats that this program
/// carries where they are there. The format is known: it runs compiled.
static PARSER: LazyLock<Parser> = LazyLock::new(|| {
    Parser::known(METADATA)
        .or_else(|_| Parser::new(&metadata(), Engine::Compiled))
        .expect("the description beside this file")
});

/// Gives `to` the structure that `bytes` start with, and its length.
pub fn structure<T>(
    bytes: &[u8],
    to: impl FnOnce(Fields, usize) -> Result<T, Error>,
) -> Result<T, Error> {
    let fields = PARSER
        .fields(bytes)
        .map_err(|error| bad(error.to_string()))?;
    let fields = fields.ok_or_else(|| bad("metadata that cannot be read"))?;
    let values = PARSER.values(bytes, &fields);
    let values = values.map_err(|error| bad(error.to_string()))?;
    to(Fields::of(values.contents.root())?, fields.end)
}

/// A number, from its groups of seven bits.
pub fn int(item: Item) -> Result<i64, Error> {
    let groups = item.get("groups").and_then(Item::as_list);
    let mut number = 0;
    for (at, group) in groups.ok_or_else(missing)?.enumerate() {
        let group = group.as_int().and_then(|group| u64::try_from(group).ok());
        let group = group.ok_or_else(missing)?;
        // Ten groups: the last holds the highest bit alone.
        if at > 9 || (at == 9 && group > 1) {
            return Err(bad("a number of more than 64 bits"));
        }
        number |= (group & 127) << (7 * at);
    }
    Ok((number >> 1) as i64 ^ -((number & 1) as i64))
}

/// The elements of a list.
pub fn list<'c>(item: Item<'c>) -> Result<impl ExactSizeIterator<Item = Item<'c>>, Error> {
    let items = item.get("items").and_then(Item::as_list);
    items.ok_or_else(missing)
}

pub fn text<'c>(item: Item<'c>) -> Result<&'c str, Error> {
    let bytes = item.get("bytes").and_then(Item::as_bytes);
    str::from_utf8(bytes.ok_or_else(missing)?).map_err(|_| missing())
}

/// The fields of a structure: the number of each, its type and its value.
pub struct Fields<'c>(Vec<(i64, u8, Option<Item<'c>>)>);

impl<'c> Fields<'c> {
    pub fn of(item: Item<'c>) -> Result<Fields<'c>, Error> {
        let fields = item.get("fields").and_then(Item::as_list);
        let mut all = Vec::new();
        let mut id = 0i64;
        for field in fields.ok_or_else(missing)? {
            let header = field.get("header").and_then(Item::as_int);
            let header = header.and_then(|header| u8::try_from(header).ok());
            let header = header.ok_or_else(missing)?;
            if header == 0 {
                break;
            }
            id = match header >> 4 {
                0 => int(field.get("number").ok_or_else(missing)?)?,
                delta => id.checked_add(delta.into()).ok_or_else(missing)?,
            };
            all.push((id, header & 15, field.get("value")));
        }
        Ok(Fields(all))
    }

    /// The number of each field, its type and its value: a boolean has none
    /// but its type.
    pub fn all(&self) -> impl Iterator<Item = (i64, u8, Option<Item<'c>>)> {
        self.0.iter().copied()
    }

    pub fn has(&self, id: i64) -> bool {
        self.0.iter().any(|field| field.0 == id)
    }

    pub fn get(&self, id: i64) -> Option<Item<'c>> {
        self.0.iter().find(|field| field.0 == id)?.2
    }

    pub fn need(&self, id: i64) -> Result<Item<'c>, Error> {
        self.get(id).ok_or_else(missing)
    }

    /// An integer, when it is there.
    pub fn number(&self, id: i64) -> Result<Option<i64>, Error> {
        self.get(id).map(int).transpose()
    }

    pub fn integer(&self, id: i64) -> Result<i64, Error> {
        int(self.need(id)?)
    }

    /// A boolean, when it is there: its type is its value.
    pub fn flag(&self, id: i64) -> Option<bool> {
        let field = self.0.iter().find(|field| field.0 == id)?;
        Some(field.1 == 1)
    }

    pub fn structure(&self, id: i64) -> Result<Fields<'c>, Error> {
        Fields::of(self.need(id)?)
    }

    /// The number of the only field of a union.
    pub fn first(&self) -> Option<i64> {
        self.0.first().map(|field| field.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number of the field 1 of a structure that says it in these bytes.
    fn said(number: &[u8]) -> Result<i64, Error> {
        let bytes = [&[0x16], number, &[0]].concat();
        structure(&bytes, |fields, end| {
            assert_eq!(end, bytes.len());
            fields.integer(1)
        })
    }

    #[test]
    fn a_number_has_64_bits_at_most() {
        assert_eq!(said(&[0]), Ok(0));
        assert_eq!(said(&[1]), Ok(-1));
        assert_eq!(said(&[0x80, 1]), Ok(64));
        let nines = |last: &[u8]| [&[0xff; 9], last].concat();
        assert_eq!(said(&nines(&[1])), Ok(i64::MIN));
        assert!(said(&nines(&[2])).is_err());
        assert!(said(&nines(&[0x81, 0])).is_err());
    }

    /// A length takes up to four bytes.
    #[test]
    fn what_has_a_length_is_read_to_it() {
        for length in [0, 1, 127, 128, 16_383, 16_384, 2_097_151, 2_097_152] {
            let mut bytes = vec![0x18];
            let mut left = length;
            while left > 127 {
                bytes.push(left as u8 | 128);
                left >>= 7;
            }
            bytes.push(left as u8);
            bytes.resize(bytes.len() + length, b'x');
            // Field 2: true.
            bytes.extend([0x11, 0]);
            let read = structure(&bytes, |fields, _| {
                Ok((text(fields.need(1)?)?.len(), fields.flag(2)))
            });
            assert_eq!(read, Ok((length, Some(true))));
        }
    }
}
