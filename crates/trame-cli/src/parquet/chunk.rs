//! The values of a chunk, from its pages.

use trame_codec::{Codec, decode};

use super::schema::Leaf;
use super::source::Source;
use super::thrift::{self, Fields, bad, list, text};
use super::values::{Delta, Values, hybrid, short};
use super::{Error, List, MOST_VALUES};

/// The most bytes a page may hold once decompressed.
pub const MOST_PAGE: usize = 1 << 28;

/// How pages are compressed.
#[derive(Clone, Copy, Debug)]
enum Packing {
    One(Codec),
    /// `LZ4`, which three ways of writing go under: see [`hadoop`].
    Lz4,
}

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
    number.ok_or_else(|| bad("a page says more values than there are"))
}

/// What a chunk holds: the lists of its rows, which of its values are there,
/// those, and the levels of [`Column::reached`](super::Column::reached).
pub type Read = (Vec<List>, Option<Vec<bool>>, Values, Vec<Vec<u8>>);

/// The chunk of a column, which holds `rows` rows: its metadata are
/// `column`, and its pages are read from the file, no other byte is.
pub fn read(
    file: &(impl Source + ?Sized),
    column: &Fields,
    leaf: &Leaf,
    rows: usize,
) -> Result<Read, Error> {
    if column.has(1) {
        return Err(bad("refused: a chunk in another file"));
    }
    if column.has(8) || column.has(9) {
        return Err(bad("refused: an encrypted column"));
    }
    let meta = column.structure(3)?;
    let path = list(meta.need(3)?)?.map(text);
    let path = path.collect::<Result<Vec<_>, Error>>()?.join(".");
    if path != leaf.name || meta.integer(1)? != leaf.physical {
        return Err(bad("its chunk is not of the column that the schema says"));
    }
    let codec = match meta.integer(4)? {
        0 => None,
        1 => Some(Packing::One(Codec::Snappy)),
        2 => Some(Packing::One(Codec::Gzip)),
        5 => Some(Packing::Lz4),
        6 => Some(Packing::One(Codec::Zstd)),
        7 => Some(Packing::One(Codec::Lz4Block)),
        other => return Err(refused("the codec", &CODECS, other)),
    };
    // Each level may stand for an element in every list.
    let left = match leaf.lists.len() {
        0 => rows,
        lists => count(meta.integer(5)?, MOST_VALUES / lists)
            .map_err(|_| bad("refused: a chunk of too many values"))?,
    };
    let start = first(meta.integer(9)?, meta.number(11)?);
    let pages = file.at(start, meta.integer(7)?)?;
    let mut chunk = Chunk {
        leaf,
        codec,
        left,
        dictionary: None,
        lists: vec![List::default(); leaf.lists.len()],
        open: 0,
        present: (leaf.defined > leaf.lists.last().copied().unwrap_or(0)).then(Vec::new),
        values: Values::none(leaf.physical)?,
        unsure: unsure(leaf),
        reached: vec![Vec::new(); leaf.lists.len() + 1],
        repeats: Vec::new(),
        levels: Vec::new(),
        places: Vec::new(),
        unpacked: Vec::new(),
    };
    let mut pages = &pages[..];
    // Some writers have no page that can be read where there is no row.
    while !pages.is_empty() && chunk.left > 0 {
        let used = thrift::structure(pages, |header, end| {
            let size = usize::try_from(header.integer(3)?).map_err(|_| short())?;
            let data = pages[end..].get(..size).ok_or_else(short)?;
            chunk.page(&header, data)?;
            Ok(end + size)
        })?;
        pages = &pages[used..];
    }
    chunk.finish(rows)
}

/// Whether what is missing may be so at several levels, for each list that
/// holds the values, then for the values.
fn unsure(leaf: &Leaf) -> Vec<bool> {
    leaf.depths().map(|(from, to)| to > from + 1).collect()
}

/// Where the pages of a chunk start, from where its first page of data and its
/// dictionary are. The dictionary comes first. Some writers say it is at 0
/// when there is none.
pub fn first(data: i64, dictionary: Option<i64>) -> i64 {
    let dictionary = dictionary.filter(|at| *at > 0 && *at < data);
    dictionary.unwrap_or(data)
}

/// What the pages read so far hold.
struct Chunk<'a> {
    leaf: &'a Leaf,
    codec: Option<Packing>,
    /// How many values are still to come, nulls and empty lists included.
    left: usize,
    dictionary: Option<Values>,
    lists: Vec<List>,
    /// How many of the lists the last value was in: those that the next one
    /// may be in too.
    open: usize,
    present: Option<Vec<bool>>,
    values: Values,
    unsure: Vec<bool>,
    /// The levels of the depths that are not sure.
    reached: Vec<Vec<u8>>,
    /// Room that one page leaves to the next.
    repeats: Vec<u32>,
    levels: Vec<u32>,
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
                let mut levels = [&[][..]; 2];
                let there = [(4, !self.leaf.lists.is_empty()), (3, self.leaf.defined > 0)];
                for (levels, (field, _)) in levels.iter_mut().zip(there).filter(|(_, of)| of.1) {
                    let how = head.integer(field)?;
                    if how != 3 {
                        return Err(refused("levels in", &ENCODINGS, how));
                    }
                    (*levels, data) = prefixed(data)?;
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
                let length = |field| usize::try_from(head.integer(field)?).map_err(|_| short());
                let (repeats, levels) = (length(6)?, length(5)?);
                // Some writers have levels of repetition where nothing repeats:
                // they are passed over.
                let size = size.checked_sub(repeats).ok_or_else(short)?;
                let size = size.checked_sub(levels).ok_or_else(short)?;
                let (repeats, data) = data.split_at_checked(repeats).ok_or_else(short)?;
                let (levels, data) = data.split_at_checked(levels).ok_or_else(short)?;
                let codec = self.codec.filter(|_| head.flag(7) != Some(false));
                let data = unpack(codec, data, size, &mut unpacked)?;
                let count = count(head.integer(1)?, self.left)?;
                self.data(count, [repeats, levels], head.integer(4)?, data)?;
            }
            // An index page holds no value.
            1 => {}
            other => return Err(bad(format!("refused: a page of type {other}"))),
        }
        self.unpacked = unpacked;
        Ok(())
    }

    /// Adds the lists that these levels say of `count` values, nulls and empty
    /// lists included. Gives how many values are there.
    fn lists(&mut self, count: usize, repeats: &[u8], levels: &[u8]) -> Result<usize, Error> {
        let (defined, starts) = (self.leaf.defined, &self.leaf.lists[..]);
        let bits = |most: u32| 32 - most.leading_zeros();
        self.repeats.clear();
        hybrid(
            repeats,
            bits(starts.len() as u32),
            count,
            &mut self.repeats,
            |level| level,
        )?;
        self.levels.clear();
        hybrid(levels, bits(defined), count, &mut self.levels, |level| {
            level
        })?;
        let mut there = 0;
        for (&repeat, &level) in self.repeats.iter().zip(&self.levels) {
            if level > defined {
                return Err(bad("a level above that of the column"));
            }
            let repeat = repeat as usize;
            // An element of a list has the level of that list, or more.
            let within = repeat.checked_sub(1).is_none_or(|of| level >= starts[of]);
            if repeat > self.open || !within {
                return Err(bad("a value that goes on with a list that is not there"));
            }
            // A new element where the first `repeat` lists go on: in it, the
            // others start, down to one that is null or empty.
            let mut depth = repeat;
            while let Some(start) = starts.get(depth) {
                let list = &mut self.lists[depth];
                list.present.push(level + 1 >= *start);
                if self.unsure[depth] {
                    self.reached[depth].push(level.min(start - 1) as u8);
                }
                list.ends.push(list.ends.last().copied().unwrap_or(0));
                if level < *start {
                    break;
                }
                depth += 1;
            }
            // One more in each list that got an element.
            for list in &mut self.lists[repeat.saturating_sub(1)..depth] {
                *list.ends.last_mut().expect("a list that is open") += 1;
            }
            self.open = depth;
            if depth == starts.len() {
                there += usize::from(level == defined);
                if let Some(present) = &mut self.present {
                    present.push(level == defined);
                }
                if self.unsure[depth] {
                    self.reached[depth].push(level as u8);
                }
            }
        }
        Ok(there)
    }

    /// Adds the values of a data page: `count` of them, nulls included, with
    /// their levels of repetition and of definition.
    fn data(
        &mut self,
        count: usize,
        [repeats, levels]: [&[u8]; 2],
        encoding: i64,
        data: &[u8],
    ) -> Result<(), Error> {
        let mut there = count;
        if !self.leaf.lists.is_empty() {
            there = self.lists(count, repeats, levels)?;
        } else if let Some(present) = &mut self.present {
            let from = present.len();
            let defined = self.leaf.defined;
            let mut most = 0;
            let width = 32 - defined.leading_zeros();
            if self.unsure[0] {
                self.levels.clear();
                hybrid(levels, width, count, &mut self.levels, |level| level)?;
                most = self.levels.iter().copied().max().unwrap_or(0);
                present.extend(self.levels.iter().map(|level| *level == defined));
                self.reached[0].extend(self.levels.iter().map(|level| *level as u8));
            } else {
                hybrid(levels, width, count, present, |level| {
                    most = most.max(level);
                    level == defined
                })?;
            }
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
            // Nothing may be written for no value.
            5..=7 | 9 if there == 0 => {}
            5 => self.values.delta(Delta::Numbers, data, there, None)?,
            6 => self.values.delta(Delta::Lengths, data, there, None)?,
            7 => {
                let width = self.leaf.width()?;
                self.values.delta(Delta::Prefixes, data, there, width)?;
            }
            9 => self.values.split(data, there, self.leaf.width()?)?,
            other => return Err(refused("the encoding", &ENCODINGS, other)),
        }
        self.left -= count;
        Ok(())
    }

    fn finish(self, rows: usize) -> Result<Read, Error> {
        if self.left > 0 {
            return Err(bad("fewer values than there should be"));
        }
        let outermost = self.lists.first();
        if outermost.is_some_and(|list| list.ends.len() != rows) {
            return Err(bad("another number of rows than the row group has"));
        }
        let values = match self.leaf.text {
            true => self.values.into_text()?,
            false => self.values,
        };
        let reached = match self.reached.iter().all(Vec::is_empty) {
            true => Vec::new(),
            false => self.reached,
        };
        Ok((self.lists, self.present, values, reached))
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
    codec: Option<Packing>,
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
    let codec = match codec {
        Packing::One(codec) => codec,
        Packing::Lz4 if hadoop(packed, size, room).is_some() => return Ok(room),
        Packing::Lz4 if packed.starts_with(&LZ4_FRAME) => Codec::Lz4,
        Packing::Lz4 => Codec::Lz4Block,
    };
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

/// What a frame of LZ4 starts with.
const LZ4_FRAME: [u8; 4] = [0x04, 0x22, 0x4d, 0x18];

/// Pages said to be in `LZ4` are written as Hadoop does: the size of some
/// data, then the blocks that hold them, each after its own size, and so on.
/// Sizes have their highest byte first. Others wrote a frame, or one block
/// with nothing before it. Which one is not said: this gives nothing where
/// the bytes are not as Hadoop writes them.
fn hadoop(mut packed: &[u8], size: usize, out: &mut Vec<u8>) -> Option<()> {
    fn length(packed: &mut &[u8]) -> Option<usize> {
        let (length, rest) = packed.split_first_chunk()?;
        *packed = rest;
        Some(u32::from_be_bytes(*length) as usize)
    }
    let mut part = Vec::new();
    // Of no data there is a block all the same, unless there is nothing.
    let mut is_none = size == 0 && !packed.is_empty();
    while out.len() < size || is_none {
        let end = out.len() + length(&mut packed)?;
        if end > size {
            return None;
        }
        while out.len() < end || is_none {
            let long = length(&mut packed)?;
            let (block, rest) = packed.split_at_checked(long)?;
            packed = rest;
            decode(Codec::Lz4Block, block, end - out.len(), &mut part).ok()?;
            if part.is_empty() && !is_none {
                return None;
            }
            out.extend_from_slice(&part);
            is_none = false;
        }
    }
    packed.is_empty().then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(defined: u32, lists: &[u32]) -> Leaf {
        Leaf {
            name: "a.b".into(),
            physical: 1,
            width: 0,
            defined,
            lists: lists.to_vec(),
            text: false,
            said: Default::default(),
        }
    }

    fn chunk(leaf: &Leaf, left: usize) -> Chunk<'_> {
        Chunk {
            leaf,
            codec: None,
            left,
            dictionary: None,
            lists: vec![List::default(); leaf.lists.len()],
            open: 0,
            present: Some(Vec::new()),
            values: Values::Int32(Vec::new()),
            unsure: unsure(leaf),
            reached: vec![Vec::new(); leaf.lists.len() + 1],
            repeats: Vec::new(),
            levels: Vec::new(),
            places: Vec::new(),
            unpacked: Vec::new(),
        }
    }

    /// Two bits hold a level up to 3, in a column where 2 is that of a value.
    #[test]
    fn a_level_above_that_of_the_column_is_an_error() {
        let above = Err(bad("a level above that of the column"));
        let one = leaf(2, &[]);
        let read = |level| {
            let mut chunk = chunk(&one, 3);
            // A run of three.
            chunk.data(3, [&[], &[3 << 1, level]], 0, &[0; 12])?;
            Ok(chunk.present)
        };
        assert_eq!(read(2), Ok(Some(vec![true; 3])));
        assert_eq!(read(1), Ok(Some(vec![false; 3])));
        assert_eq!(read(3), above.clone());
        let of_lists = leaf(2, &[1]);
        let mut chunk = chunk(&of_lists, 3);
        let read = chunk.data(3, [&[3 << 1, 0], &[3 << 1, 3]], 0, &[0; 12]);
        assert_eq!(read.map(|()| None), above);
    }

    /// An optional list of required lists of optional numbers.
    #[test]
    fn levels_that_make_no_lists_are_an_error() {
        let leaf = leaf(4, &[2, 3]);
        let read = |levels: &[(u8, u8)]| {
            let mut chunk = chunk(&leaf, levels.len());
            // Each number in a run of its own.
            let run = |of: fn(&(u8, u8)) -> u8| -> Vec<u8> {
                levels.iter().flat_map(|one| [1 << 1, of(one)]).collect()
            };
            let (repeats, defined) = (run(|one| one.0), run(|one| one.1));
            chunk.data(levels.len(), [&repeats, &defined], 0, &[0; 40])?;
            let rows = levels.iter().filter(|one| one.0 == 0).count();
            chunk
                .finish(rows)
                .map(|(lists, present, ..)| (lists, present))
        };
        let list = |present: &[u8], ends: &[usize]| List {
            present: present.iter().map(|there| *there == 1).collect(),
            ends: ends.to_vec(),
        };
        // [[1, null], []], null, [], [[1]]
        let levels = [(0, 4), (2, 3), (1, 2), (0, 0), (0, 1), (0, 4)];
        let lists = vec![
            list(&[1, 0, 1, 1], &[2, 2, 2, 3]),
            list(&[1, 1, 1], &[2, 2, 3]),
        ];
        assert_eq!(read(&levels), Ok((lists, Some(vec![true, false, true]))));
        let mut one = chunk(&leaf, 1);
        one.data(1, [&[2, 0], &[2, 0]], 0, &[]).unwrap();
        let rows = one.finish(2).map(|_| ());
        let another = bad("another number of rows than the row group has");
        assert_eq!(rows, Err(another));
        let none = Err(bad("a value that goes on with a list that is not there"));
        // Nothing before; after a list that is null, and one that is empty;
        // an element that says that its list has none.
        assert_eq!(read(&[(1, 4)]), none);
        assert_eq!(read(&[(0, 0), (1, 4)]), none);
        assert_eq!(read(&[(0, 2), (2, 4)]), none);
        assert_eq!(read(&[(0, 4), (1, 1)]), none);
        assert_eq!(read(&[(0, 4), (2, 2)]), none);
    }

    /// Several blocks for one size, and several sizes.
    #[test]
    fn lz4_is_read_as_hadoop_writes_it() {
        let block = |data: &[u8]| {
            let mut out = Vec::new();
            trame_codec::encode(Codec::Lz4Block, data, &Default::default(), &mut out).unwrap();
            [&(out.len() as u32).to_be_bytes()[..], &out].concat()
        };
        let size = |size: u32| size.to_be_bytes().to_vec();
        let (warp, weft) = (block(b"warp "), block(b"weft"));
        let unpacked = |parts: &[&[u8]], size| {
            let mut room = b"what the page before left".to_vec();
            unpack(Some(Packing::Lz4), &parts.concat(), size, &mut room).map(<[u8]>::to_vec)
        };
        let whole = Ok(b"warp weft".to_vec());
        assert_eq!(unpacked(&[&size(9), &warp, &weft], 9), whole);
        assert_eq!(unpacked(&[&size(5), &warp, &size(4), &weft], 9), whole);
        assert_eq!(unpacked(&[&[]], 0), Ok(Vec::new()));
        assert_eq!(unpacked(&[&size(0), &block(b"")], 0), Ok(Vec::new()));
        // What others wrote under the same name: a block alone, and a frame.
        assert_eq!(unpacked(&[&weft[4..]], 4), Ok(b"weft".to_vec()));
        let mut frame = Vec::new();
        trame_codec::encode(Codec::Lz4, b"weft", &Default::default(), &mut frame).unwrap();
        assert_eq!(unpacked(&[&frame], 4), Ok(b"weft".to_vec()));
        for (parts, size) in [
            (&[&size(9), &warp, &weft][..], 8),
            (&[&size(9), &warp, &weft], 10),
            (&[&size(5), &warp, &weft], 9),
            (&[&size(9), &warp], 9),
            (&[&size(5), &warp, &size(0)], 5),
            (&[&size(0), &warp], 5),
            (&[&size(0)], 5),
        ] {
            let parts: Vec<&[u8]> = parts.iter().map(|part| &part[..]).collect();
            assert!(unpacked(&parts, size).is_err(), "{parts:?} {size}");
        }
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
        let gzip = Some(Packing::One(Codec::Gzip));
        assert_eq!(unpacked(gzip, &packed, 9), Ok(b"warp weft".to_vec()));
        for size in [0, 4, 5, 8, 10] {
            assert!(unpacked(gzip, &packed, size).is_err(), "{size}");
        }
        assert_eq!(unpacked(gzip, b"", 0), Ok(Vec::new()));
        assert_eq!(unpacked(None, b"warp", 4), Ok(b"warp".to_vec()));
        assert!(unpacked(None, b"warp", 5).is_err());
    }
}
