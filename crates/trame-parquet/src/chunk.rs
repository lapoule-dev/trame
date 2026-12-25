//! The values of a chunk, from its pages.

use trame_codec::{Codec, decode};

use crate::Error;
use crate::schema::Leaf;
use crate::source::Source;
use crate::thrift::{self, Fields, bad, list, text};
use crate::values::{Values, hybrid, short};

/// The most bytes a page may hold once decompressed.
const MOST_PAGE: usize = 1 << 28;

const CODECS: [&str; 8] = [
    "UNCOMPRESSED",
    "SNAPPY",
    "GZIP",
    "LZO",
    "BROTLI",
    "LZ4",
    "ZSTD",
    "LZ4_RAW",
];
const ENCODINGS: [&str; 10] = [
    "PLAIN",
    "GROUP_VAR_INT",
    "PLAIN_DICTIONARY",
    "RLE",
    "BIT_PACKED",
    "DELTA_BINARY_PACKED",
    "DELTA_LENGTH_BYTE_ARRAY",
    "DELTA_BYTE_ARRAY",
    "RLE_DICTIONARY",
    "BYTE_STREAM_SPLIT",
];

fn refused(what: &str, names: &[&str], number: i64) -> Error {
    let name = usize::try_from(number).ok().and_then(|at| names.get(at));
    match name {
        Some(name) => bad(format!("refused: {what} {name}")),
        None => bad(format!("refused: {what} {number}")),
    }
}

/// A number of things, within what a chunk may hold.
fn count(number: i64, most: usize) -> Result<usize, Error> {
    let number = usize::try_from(number).ok().filter(|n| *n <= most);
    number.ok_or_else(|| bad("a page says more values than there are rows"))
}

/// The chunk of a column, which holds `rows` values: its metadata are
/// `column`, and its pages are read from the file, no other byte is.
pub fn read(
    file: &(impl Source + ?Sized),
    column: &Fields,
    leaf: &Leaf,
    rows: usize,
) -> Result<(Option<Vec<bool>>, Values), Error> {
    if column.has(1) {
        return Err(bad("refused: a chunk in another file"));
    }
    if column.has(8) || column.has(9) {
        return Err(bad("refused: an encrypted column"));
    }
    if leaf.repeated {
        return Err(bad("refused: a repeated column"));
    }
    let meta = column.structure(3)?;
    let path = list(meta.need(3)?)?.map(text);
    let path = path.collect::<Result<Vec<_>, Error>>()?.join(".");
    if path != leaf.name || meta.integer(1)? != leaf.physical {
        return Err(bad("its chunk is not of the column that the schema says"));
    }
    let codec = match meta.integer(4)? {
        0 => None,
        1 => Some(Codec::Snappy),
        2 => Some(Codec::Gzip),
        6 => Some(Codec::Zstd),
        other => return Err(refused("the codec", &CODECS, other)),
    };
    // The dictionary comes first. Some writers say it is at 0 when there is
    // none.
    let data = meta.integer(9)?;
    let dictionary = meta.number(11)?.unwrap_or(0);
    let start = match dictionary > 0 && dictionary < data {
        true => dictionary,
        false => data,
    };
    let pages = file.at(start, meta.integer(7)?)?;
    let mut chunk = Chunk {
        leaf,
        codec,
        left: rows,
        dictionary: None,
        present: (leaf.defined > 0).then(Vec::new),
        values: Values::none(leaf.physical)?,
        places: Vec::new(),
        unpacked: Vec::new(),
    };
    let mut pages = &pages[..];
    while !pages.is_empty() {
        let used = thrift::structure(pages, |header, end| {
            let size = usize::try_from(header.integer(3)?).map_err(|_| short())?;
            let data = pages[end..].get(..size).ok_or_else(short)?;
            chunk.page(&header, data)?;
            Ok(end + size)
        })?;
        pages = &pages[used..];
    }
    chunk.finish()
}

/// What the pages read so far hold.
struct Chunk<'a> {
    leaf: &'a Leaf,
    codec: Option<Codec>,
    /// How many values are still to come.
    left: usize,
    dictionary: Option<Values>,
    present: Option<Vec<bool>>,
    values: Values,
    /// Room that one page leaves to the next.
    places: Vec<u32>,
    unpacked: Vec<u8>,
}

impl Chunk<'_> {
    fn page(&mut self, header: &Fields, data: &[u8]) -> Result<(), Error> {
        let size = usize::try_from(header.integer(2)?).ok();
        let size = size.filter(|size| *size <= MOST_PAGE);
        let size = size.ok_or_else(|| bad("a page of a size that cannot be"))?;
        // Taken from here while it is read, and given back.
        let mut unpacked = std::mem::take(&mut self.unpacked);
        match header.integer(1)? {
            // A data page of version 1: the levels are compressed with the
            // values.
            0 => {
                let head = header.structure(5)?;
                let mut data = unpack(self.codec, data, size, &mut unpacked)?;
                let mut levels = &[][..];
                if self.leaf.defined > 0 {
                    let how = head.integer(3)?;
                    if how != 3 {
                        return Err(refused("levels in", &ENCODINGS, how));
                    }
                    (levels, data) = prefixed(data)?;
                }
                let count = count(head.integer(1)?, self.left)?;
                self.data(count, levels, head.integer(2)?, data)?;
            }
            // A dictionary.
            2 => {
                let head = header.structure(7)?;
                let encoding = head.integer(2)?;
                if !matches!(encoding, 0 | 2) {
                    return Err(refused("a dictionary in", &ENCODINGS, encoding));
                }
                let data = unpack(self.codec, data, size, &mut unpacked)?;
                let count = count(head.integer(1)?, data.len().saturating_mul(8))?;
                let mut dictionary = Values::none(self.leaf.physical)?;
                dictionary.plain(data, count, self.leaf.width()?)?;
                self.dictionary = Some(dictionary);
            }
            // A data page of version 2: the levels are never compressed, and
            // the values may not be either.
            3 => {
                let head = header.structure(8)?;
                if head.integer(6)? != 0 {
                    return Err(bad("repetition levels in a column that does not repeat"));
                }
                let length = usize::try_from(head.integer(5)?).map_err(|_| short())?;
                let (levels, data) = data.split_at_checked(length).ok_or_else(short)?;
                let size = size.checked_sub(length).ok_or_else(short)?;
                let codec = self.codec.filter(|_| head.flag(7) != Some(false));
                let data = unpack(codec, data, size, &mut unpacked)?;
                let count = count(head.integer(1)?, self.left)?;
                self.data(count, levels, head.integer(4)?, data)?;
            }
            // An index page holds no value.
            1 => {}
            other => return Err(bad(format!("refused: a page of type {other}"))),
        }
        self.unpacked = unpacked;
        Ok(())
    }

    /// Adds the values of a data page: `count` of them, nulls included.
    fn data(
        &mut self,
        count: usize,
        levels: &[u8],
        encoding: i64,
        data: &[u8],
    ) -> Result<(), Error> {
        let mut there = count;
        if let Some(present) = &mut self.present {
            let from = present.len();
            let defined = self.leaf.defined;
            let mut most = 0;
            hybrid(
                levels,
                32 - defined.leading_zeros(),
                count,
                present,
                |level| {
                    most = most.max(level);
                    level == defined
                },
            )?;
            if most > defined {
                return Err(bad("a level above that of the column"));
            }
            there = present[from..]
                .iter()
                .map(|there| usize::from(*there))
                .sum();
        }
        match encoding {
            0 => self.values.plain(data, there, self.leaf.width()?)?,
            2 | 8 => {
                let dictionary = self.dictionary.as_ref();
                let dictionary = dictionary.ok_or_else(|| bad("no dictionary"))?;
                if there > 0 {
                    let (&width, data) = data.split_first().ok_or_else(short)?;
                    self.places.clear();
                    hybrid(data, width.into(), there, &mut self.places, |place| place)?;
                    self.values.picked(dictionary, &self.places)?;
                }
            }
            // RLE is a way to write booleans.
            3 if let Values::Boolean(out) = &mut self.values => {
                hybrid(prefixed(data)?.0, 1, there, out, |bit| bit == 1)?;
            }
            other => return Err(refused("the encoding", &ENCODINGS, other)),
        }
        self.left -= count;
        Ok(())
    }

    fn finish(self) -> Result<(Option<Vec<bool>>, Values), Error> {
        if self.left > 0 {
            return Err(bad("fewer values than the row group has rows"));
        }
        let values = match self.leaf.text {
            true => self.values.into_text()?,
            false => self.values,
        };
        Ok((self.present, values))
    }
}

/// What stands after its length on four bytes, and what comes after.
fn prefixed(data: &[u8]) -> Result<(&[u8], &[u8]), Error> {
    let (length, data) = data.split_first_chunk().ok_or_else(short)?;
    let length = u32::from_le_bytes(*length) as usize;
    data.split_at_checked(length).ok_or_else(short)
}

/// The `size` bytes that `packed` stands for, in `room` if it is compressed.
fn unpack<'a>(
    codec: Option<Codec>,
    mut packed: &'a [u8],
    size: usize,
    room: &'a mut Vec<u8>,
) -> Result<&'a [u8], Error> {
    let Some(codec) = codec else {
        return match packed.len() == size {
            true => Ok(packed),
            false => Err(bad("a page of another size than it says")),
        };
    };
    let wrong = |error: trame_codec::Error| bad(error.to_string());
    room.clear();
    if !packed.is_empty() {
        packed = &packed[decode(codec, packed, size, room).map_err(wrong)?..];
    }
    // gzip and Zstandard may be several streams, one after the other.
    let mut part = Vec::new();
    while !packed.is_empty() {
        let used = decode(codec, packed, size - room.len(), &mut part).map_err(wrong)?;
        room.extend_from_slice(&part);
        packed = &packed[used..];
    }
    match room.len() == size {
        true => Ok(room),
        false => Err(bad("a page shorter than it says")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two bits hold a level up to 3, in a column where 2 is that of a value.
    #[test]
    fn a_level_above_that_of_the_column_is_an_error() {
        let leaf = Leaf {
            name: "a.b".into(),
            physical: 1,
            width: 0,
            defined: 2,
            repeated: false,
            text: false,
        };
        let read = |level| {
            let mut chunk = Chunk {
                leaf: &leaf,
                codec: None,
                left: 3,
                dictionary: None,
                present: Some(Vec::new()),
                values: Values::Int32(Vec::new()),
                places: Vec::new(),
                unpacked: Vec::new(),
            };
            // A run of three.
            chunk.data(3, &[3 << 1, level], 0, &[0; 12])?;
            Ok(chunk.present)
        };
        assert_eq!(read(2), Ok(Some(vec![true; 3])));
        assert_eq!(read(1), Ok(Some(vec![false; 3])));
        assert_eq!(read(3), Err(bad("a level above that of the column")));
    }

    #[test]
    fn a_page_of_several_streams_is_read_to_its_end() {
        let mut packed = Vec::new();
        for part in [&b"warp "[..], b"weft"] {
            let mut one = Vec::new();
            trame_codec::encode(Codec::Gzip, part, &Default::default(), &mut one).unwrap();
            packed.extend(one);
        }
        let unpacked = |codec, bytes: &[u8], size| {
            let mut room = b"what the page before left".to_vec();
            unpack(codec, bytes, size, &mut room).map(<[u8]>::to_vec)
        };
        let gzip = Some(Codec::Gzip);
        assert_eq!(unpacked(gzip, &packed, 9), Ok(b"warp weft".to_vec()));
        for size in [0, 4, 5, 8, 10] {
            assert!(unpacked(gzip, &packed, size).is_err(), "{size}");
        }
        assert_eq!(unpacked(gzip, b"", 0), Ok(Vec::new()));
        assert_eq!(unpacked(None, b"warp", 4), Ok(b"warp".to_vec()));
        assert!(unpacked(None, b"warp", 5).is_err());
    }
}
