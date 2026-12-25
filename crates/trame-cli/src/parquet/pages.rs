//! A column of a row group, written as pages, and what the metadata say of
//! them.

use std::ops::Range;

use super::Error;
use super::dictionary::dictionary;
use super::encode::{self, bits, hybrid, start, suits};
use super::order::{CUT, Known, MOST_BOUND, Order, statistics};
use super::schema::Leaf;
use super::shape::{Levels, Shape};
use super::thrift::bad;
use super::tree::{BINARY, I32, Struct, Tree};
use super::values::Values;

/// The most bytes that a page holds before it is compressed: what the reader
/// takes.
const MOST_PAGE: usize = super::chunk::MOST_PAGE;

/// How much data a block of LZ4 holds in the framing of Hadoop, whose own
/// reader has room for 256 KiB.
const HADOOP_BLOCK: usize = 128 << 10;

/// How pages are compressed. A page of version 2 that would not be shorter is
/// not, which its header says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    None,
    Snappy,
    Gzip,
    /// LZ4 as Hadoop frames it, which the format advises against: for a file
    /// that has it already.
    Lz4,
    Zstd,
    /// A block of LZ4 (`LZ4_RAW`).
    Lz4Raw,
}

impl Codec {
    /// Its number in the format.
    pub(super) fn number(self) -> i64 {
        match self {
            Codec::None => 0,
            Codec::Snappy => 1,
            Codec::Gzip => 2,
            Codec::Lz4 => 5,
            Codec::Zstd => 6,
            Codec::Lz4Raw => 7,
        }
    }

    fn pack(self, data: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        let one = |codec, data: &[u8], out: &mut Vec<u8>| {
            let packed = trame_codec::encode(codec, data, &Default::default(), out);
            packed.map_err(|refused| bad(refused.to_string()))
        };
        match self {
            Codec::None => {
                out.clear();
                out.extend_from_slice(data);
                Ok(())
            }
            Codec::Snappy => one(trame_codec::Codec::Snappy, data, out),
            Codec::Gzip => one(trame_codec::Codec::Gzip, data, out),
            Codec::Zstd => one(trame_codec::Codec::Zstd, data, out),
            Codec::Lz4Raw => one(trame_codec::Codec::Lz4Block, data, out),
            Codec::Lz4 => {
                out.clear();
                let mut block = Vec::new();
                for data in data.chunks(HADOOP_BLOCK) {
                    one(trame_codec::Codec::Lz4Block, data, &mut block)?;
                    out.extend((data.len() as u32).to_be_bytes());
                    out.extend((block.len() as u32).to_be_bytes());
                    out.extend_from_slice(&block);
                }
                Ok(())
            }
        }
    }
}

/// How values are written, where no dictionary stands for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// PLAIN, for every type.
    Plain,
    /// RLE, for booleans.
    Rle,
    /// DELTA_BINARY_PACKED, for whole numbers.
    Delta,
    /// DELTA_LENGTH_BYTE_ARRAY, for bytes of any length.
    DeltaLengths,
    /// DELTA_BYTE_ARRAY, for bytes.
    DeltaPrefixes,
    /// BYTE_STREAM_SPLIT, for numbers and for bytes of a fixed length.
    Split,
}

impl Encoding {
    /// Its number in the format.
    pub(super) fn number(self) -> i64 {
        match self {
            Encoding::Plain => 0,
            Encoding::Rle => 3,
            Encoding::Delta => 5,
            Encoding::DeltaLengths => 6,
            Encoding::DeltaPrefixes => 7,
            Encoding::Split => 9,
        }
    }
}

/// Whether the values of a column are put in a dictionary, for the pages to
/// hold their places in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dictionaries {
    Never,
    /// When it looks shorter than the values, from the first quarter of
    /// them.
    Shorter,
    Always,
}

/// How a column is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pages {
    pub codec: Codec,
    /// For the values that are in no dictionary.
    pub encoding: Encoding,
    pub dictionary: Dictionaries,
    /// The most bytes that a dictionary takes. The pages after the one that
    /// needs more hold their values.
    pub dictionary_bytes: usize,
    /// Whether the pages of data are of version 2.
    pub version_two: bool,
    /// The most rows of a page, and the most bytes of its values as they are
    /// before they are encoded. A page has one row at least.
    pub rows: usize,
    pub bytes: usize,
    /// Whether the metadata say what the values are between and how many are
    /// null, for the whole column and in the header of each page.
    pub statistics: bool,
    pub page_statistics: bool,
    /// Whether the file has the page index of the column: where each page
    /// starts, and what its values are between.
    pub index: bool,
    /// Whether each page has its CRC-32.
    pub checksums: bool,
}

impl Default for Pages {
    /// No compression, a dictionary when it is shorter, and pages of version
    /// 1 and of 1 MiB at most, with statistics and an index.
    fn default() -> Pages {
        Pages {
            codec: Codec::None,
            encoding: Encoding::Plain,
            dictionary: Dictionaries::Shorter,
            dictionary_bytes: 1 << 20,
            version_two: false,
            rows: 20_000,
            bytes: 1 << 20,
            statistics: true,
            page_statistics: false,
            index: true,
            checksums: false,
        }
    }
}

/// What a file that was there says in an older way, or does not say.
#[derive(Clone, Copy, Debug)]
pub struct Older {
    /// Whether pages of places in a dictionary are said to be
    /// PLAIN_DICTIONARY.
    pub dictionary: bool,
    /// Whether the bounds of a column are also in the oldest fields for them.
    pub bounds: bool,
    /// Whether the footer names the order of each column, without which its
    /// bounds say nothing.
    pub named: bool,
    /// Whether the metadata say how many bytes and levels there are.
    pub sizes: bool,
    /// Whether they say how many pages of each kind there are.
    pub counts: bool,
}

impl Default for Older {
    /// What a new file says.
    fn default() -> Older {
        Older {
            dictionary: false,
            bounds: false,
            named: true,
            sizes: true,
            counts: true,
        }
    }
}

/// A page of data that was written.
struct Page {
    /// Where it starts among the pages of its column, and its length, header
    /// included.
    at: usize,
    length: usize,
    /// Its first row.
    row: usize,
    /// How many places there are, and how many hold nothing.
    count: usize,
    nulls: usize,
    known: Known,
    sizes: Sizes,
}

/// How much of what a page, or a column, holds.
#[derive(Clone, Default)]
struct Sizes {
    /// The bytes of its values, where they are of any length.
    bytes: Option<i64>,
    /// How many times each level is there: nothing for a column that is in no
    /// list, and for one that is there in every row.
    repeats: Vec<i64>,
    defined: Vec<i64>,
}

/// A column that was written: its pages, one after the other, and what is
/// said of them.
pub struct Written {
    pub bytes: Vec<u8>,
    /// Where the first page of data starts: after the dictionary, if there is
    /// one.
    data: usize,
    /// How long the pages are, headers included, before they are compressed.
    pub unpacked: usize,
    count: usize,
    nulls: usize,
    known: Known,
    /// The kind of the pages, their encoding, and how many of them there are.
    of_each: Vec<(i64, i64, usize)>,
    pages: Vec<Page>,
    /// What was asked for and is not there.
    pub told: Vec<String>,
}

/// The numbers of the kinds of pages.
const DATA: i64 = 0;
const DICTIONARY: i64 = 2;
const DATA_TWO: i64 = 3;

struct Writing<'a> {
    rows: usize,
    values: &'a Values,
    levels: Levels<'a>,
    leaf: &'a Leaf,
    order: Option<&'a Order>,
    how: &'a Pages,
    older: &'a Older,
    width: Option<usize>,
    out: Written,
    /// Room that one page leaves to the next.
    body: Vec<u8>,
    packed: Vec<u8>,
}

/// Writes a column.
pub fn write(
    shape: &Shape,
    values: &Values,
    leaf: &Leaf,
    order: Option<&Order>,
    how: &Pages,
    older: &Older,
) -> Result<Written, Error> {
    if !suits(how.encoding, leaf.physical) {
        return Err(bad(format!(
            "the encoding {:?} is not for values of its type",
            how.encoding
        )));
    }
    if how.dictionary == Dictionaries::Always && leaf.physical == 0 {
        return Err(bad("booleans have no dictionary, and one is asked for"));
    }
    let levels = shape.levels();
    let count = match levels.rows.is_empty() {
        true => shape.rows(),
        false => levels.defined.len(),
    };
    let mut writing = Writing {
        rows: shape.rows(),
        values,
        levels,
        leaf,
        order,
        how,
        older,
        width: leaf.width()?,
        out: Written {
            bytes: Vec::new(),
            data: 0,
            unpacked: 0,
            count,
            nulls: count - values.len(),
            known: Known::default(),
            of_each: Vec::new(),
            pages: Vec::new(),
            told: Vec::new(),
        },
        body: Vec::new(),
        packed: Vec::new(),
    };
    writing.all()?;
    let mut out = writing.out;
    out.told = out.without(order, how);
    Ok(out)
}

impl Writing<'_> {
    /// The place of the first level of a row, or the end of them all.
    fn level(&self, row: usize) -> usize {
        match self.levels.rows.is_empty() {
            true => row,
            false => *self.levels.rows.get(row).unwrap_or(&self.out.count),
        }
    }

    /// How many values are there in these rows.
    fn there(&self, rows: Range<usize>) -> usize {
        let places = self.level(rows.start)..self.level(rows.end);
        match self.levels.defined.get(places.clone()) {
            Some(levels) if !self.levels.defined.is_empty() => {
                let all = self.leaf.defined as u8;
                levels.iter().map(|level| usize::from(*level == all)).sum()
            }
            _ => places.len(),
        }
    }

    /// How many bytes these values take as they are.
    fn size(&self, range: &Range<usize>) -> usize {
        match self.values {
            Values::Boolean(_) => range.len().div_ceil(8),
            Values::Int32(_) | Values::Float(_) => 4 * range.len(),
            Values::Int64(_) | Values::Double(_) => 8 * range.len(),
            Values::Int96(_) => 12 * range.len(),
            Values::Bytes { ends, .. } | Values::Text { ends, .. } => {
                let bytes = start(ends, range.end) - start(ends, range.start);
                bytes
                    + if self.width.is_some() {
                        0
                    } else {
                        4 * range.len()
                    }
            }
        }
    }

    /// Where the page that starts with this row ends, and how many values are
    /// in it: `from` are there before it.
    fn end(&self, row: usize, from: usize) -> Result<(usize, usize), Error> {
        let far = row.saturating_add(self.how.rows.max(1)).min(self.rows);
        let fits = |end: usize, most: usize| {
            let there = self.there(row..end);
            (self.size(&(from..from + there)) <= most).then_some((end, there))
        };
        if let Some(whole) = fits(far, self.how.bytes) {
            return Ok(whole);
        }
        // Those that fit are before those that do not.
        let (mut least, mut most) = (row, far);
        while most - least > 1 {
            let middle = least + (most - least) / 2;
            match fits(middle, self.how.bytes) {
                Some(_) => least = middle,
                None => most = middle,
            }
        }
        let end = least.max(row + 1);
        fits(end, MOST_PAGE).ok_or_else(|| bad(format!("row {row} is too long for a page")))
    }

    fn all(&mut self) -> Result<(), Error> {
        let how = self.how;
        let made = match how.dictionary {
            Dictionaries::Never => None,
            asked => {
                let shorter = asked == Dictionaries::Shorter;
                let most = how.dictionary_bytes.min(MOST_PAGE);
                dictionary(self.values, self.width.is_some(), most, shorter)
            }
        };
        // The pages, and those whose values are all in the dictionary.
        let (mut row, mut value) = (0, 0);
        let mut pages = Vec::new();
        while row < self.rows {
            let (end, there) = self.end(row, value)?;
            pages.push((row..end, value..value + there));
            (row, value) = (end, value + there);
        }
        let known = made.as_ref().map_or(0, |made| made.places.len());
        let within = pages.iter().take_while(|(_, values)| values.end <= known);
        let within = within.count();
        let places = match (&made, within) {
            (Some(made), 1..) => &made.places[..pages[within - 1].1.end],
            _ => &[],
        };
        let values = |pages: &[(_, Range<usize>)]| pages.iter().any(|(_, range)| !range.is_empty());
        if how.dictionary == Dictionaries::Always && values(&pages[within..]) {
            let (most, all) = (how.dictionary_bytes, pages.len());
            self.out.told.push(format!(
                "its dictionary is full at {most} bytes: {} pages of {all} have their values \
                 in {:?}",
                all - within,
                how.encoding,
            ));
        }
        if let Some(made) = made.as_ref().filter(|_| within > 0 && !places.is_empty()) {
            // They are in the order in which they come.
            let used = places.iter().max().map_or(0, |last| *last as usize + 1);
            self.dictionary(&made.values, used)?;
        }
        for (at, (rows, range)) in pages.into_iter().enumerate() {
            let places = match at < within && !places.is_empty() {
                true => Some(&places[range.clone()]),
                false => None,
            };
            self.page(rows, range, places)?;
        }
        Ok(())
    }

    fn dictionary(&mut self, different: &Values, used: usize) -> Result<(), Error> {
        self.body.clear();
        encode::values(
            different,
            0..used,
            Encoding::Plain,
            self.width,
            &mut self.body,
        );
        self.how.codec.pack(&self.body, &mut self.packed)?;
        // Its encoding is said as that of the pages is.
        let encoding = if self.older.dictionary { 2 } else { 0 };
        let head = Struct::default().with_int(1, used as i64);
        self.put(DICTIONARY, encoding, self.body.len(), |header| {
            header.with_struct(7, head.with_int(2, encoding))
        });
        self.out.data = self.out.bytes.len();
        Ok(())
    }

    /// Adds the page whose data is ready, with its header.
    fn put(
        &mut self,
        kind: i64,
        encoding: i64,
        unpacked: usize,
        more: impl FnOnce(Struct) -> Struct,
    ) {
        let mut header = Struct::default()
            .with_int(1, kind)
            .with_int(2, unpacked as i64)
            .with_int(3, self.packed.len() as i64);
        if self.how.checksums {
            let sum = zlib_rs::crc32::crc32(0, &self.packed);
            header = header.with_int(4, i64::from(sum as i32));
        }
        let start = self.out.bytes.len();
        more(header).write(&mut self.out.bytes);
        self.out.unpacked += self.out.bytes.len() - start + unpacked;
        self.out.bytes.extend_from_slice(&self.packed);
        let same = |one: &&mut (i64, i64, usize)| (one.0, one.1) == (kind, encoding);
        match self.out.of_each.iter_mut().find(same) {
            Some(one) => one.2 += 1,
            None => self.out.of_each.push((kind, encoding, 1)),
        }
    }

    /// Adds the page of these rows, whose values are these. `places` are
    /// theirs in the dictionary.
    fn page(
        &mut self,
        rows: Range<usize>,
        range: Range<usize>,
        places: Option<&[u32]>,
    ) -> Result<(), Error> {
        let levels = self.level(rows.start)..self.level(rows.end);
        let two = self.how.version_two;
        let body = &mut self.body;
        body.clear();
        // Levels, and their length before them in version 1.
        let mut lengths = [0; 2];
        let most = [self.leaf.lists.len() as u64, self.leaf.defined.into()];
        let both: [&[u8]; 2] = [&self.levels.repeats, &self.levels.defined];
        for ((length, most), of) in lengths.iter_mut().zip(most).zip(both) {
            if most == 0 {
                continue;
            }
            let start = body.len();
            if !two {
                body.extend([0; 4]);
            }
            let written = body.len();
            hybrid(&of[levels.clone()], bits(most), body);
            *length = body.len() - written;
            if !two {
                let said = (*length as u32).to_le_bytes();
                body[start..written].copy_from_slice(&said);
            }
        }
        let before = body.len();
        let encoding = match places {
            Some(places) => {
                // Some readers take no width of 0.
                let most = places.iter().copied().max().unwrap_or(0);
                let width = bits(u64::from(most)).max(1);
                body.push(width as u8);
                hybrid(places, width, body);
                if self.older.dictionary { 2 } else { 8 }
            }
            None => {
                encode::values(
                    self.values,
                    range.clone(),
                    self.how.encoding,
                    self.width,
                    body,
                );
                self.how.encoding.number()
            }
        };
        if body.len() > MOST_PAGE {
            return Err(bad(format!("row {} is too long for a page", rows.start)));
        }
        let unpacked = body.len();
        let (count, nulls) = (levels.len(), levels.len() - range.len());
        let asked = self.how.statistics || self.how.page_statistics || self.how.index;
        let sizes = match asked && self.older.sizes {
            true => self.sizes(levels, &range),
            false => Sizes::default(),
        };
        let known = match self.order.filter(|_| asked) {
            Some(order) => order.known(self.values, range),
            None => Known::default(),
        };
        let said = self.how.page_statistics.then(|| {
            let Older { named, bounds, .. } = *self.older;
            statistics(self.order, &known, nulls, named, bounds)
        });
        let at = self.out.bytes.len();
        let head = Struct::default().with_int(1, count as i64);
        if two {
            // The levels are never compressed. The values are not either when
            // that would not be shorter.
            let (levels, body) = self.body.split_at(before);
            let mut packed = std::mem::take(&mut self.packed);
            self.how.codec.pack(body, &mut packed)?;
            let shorter = self.how.codec != Codec::None && packed.len() < body.len();
            let body = if shorter { &packed[..] } else { body };
            let all = [levels, body].concat();
            self.packed = all;
            let head = head
                .with_int(2, nulls as i64)
                .with_int(3, rows.len() as i64)
                .with_int(4, encoding)
                .with_int(5, lengths[1] as i64)
                .with_int(6, lengths[0] as i64)
                .with_flag(7, shorter);
            self.put(DATA_TWO, encoding, unpacked, |header| {
                header.with_struct(8, held_in(head, 8, said))
            });
        } else {
            self.how.codec.pack(&self.body, &mut self.packed)?;
            // Levels are in RLE, those that are not there included.
            let head = head.with_int(2, encoding).with_int(3, 3).with_int(4, 3);
            self.put(DATA, encoding, unpacked, |header| {
                header.with_struct(5, held_in(head, 5, said))
            });
        }
        let held = std::mem::take(&mut self.out.known);
        self.out.known = match (self.order, self.out.pages.is_empty()) {
            (Some(order), false) => order.both(held, &known),
            _ => known.clone(),
        };
        self.out.pages.push(Page {
            at,
            length: self.out.bytes.len() - at,
            row: rows.start,
            count,
            nulls,
            known,
            sizes,
        });
        Ok(())
    }

    /// How much of what a page of these levels and of these values holds.
    fn sizes(&self, levels: Range<usize>, range: &Range<usize>) -> Sizes {
        let times = |levels: &[u8], most: usize| {
            let mut times = vec![0; most + 1];
            for level in levels {
                times[usize::from(*level)] += 1;
            }
            times
        };
        let (lists, defined) = (self.leaf.lists.len(), self.leaf.defined as usize);
        let bytes = match (self.values, self.width) {
            (Values::Bytes { ends, .. }, None) | (Values::Text { ends, .. }, _) => {
                Some((start(ends, range.end) - start(ends, range.start)) as i64)
            }
            _ => None,
        };
        Sizes {
            bytes,
            repeats: match lists {
                0 => Vec::new(),
                _ => times(&self.levels.repeats[levels.clone()], lists),
            },
            defined: match defined {
                0 => Vec::new(),
                _ => times(&self.levels.defined[levels], defined),
            },
        }
    }
}

/// The header of a page of data, with its statistics when it has some.
fn held_in(head: Struct, at: i64, said: Option<Struct>) -> Struct {
    match said {
        Some(said) => head.with_struct(at, said),
        None => head,
    }
}

impl Written {
    /// What the footer says of the column, in place of what `meta` said. Its
    /// pages start at `start` in the file.
    pub fn describe(
        &self,
        mut meta: Struct,
        start: usize,
        order: Option<&Order>,
        how: &Pages,
        older: &Older,
    ) -> Struct {
        // What nothing here writes, and what nobody knows, says something of
        // other values: the index pages, the filter, the places on Earth.
        meta.keep(|id| matches!(id, 1 | 3 | 8));
        let numbers =
            |numbers: Vec<i64>| Tree::List(I32, numbers.into_iter().map(Tree::Int).collect());
        let mut encodings: Vec<i64> = self.of_each.iter().map(|one| one.1).collect();
        // Those of the levels.
        encodings.push(3);
        encodings.sort_unstable();
        encodings.dedup();
        let long = |number: usize| number as i64;
        meta.set(2, super::tree::LIST, numbers(encodings));
        meta = meta
            .with_int(4, how.codec.number())
            .with_long(5, long(self.count))
            .with_long(6, long(self.unpacked))
            .with_long(7, long(self.bytes.len()))
            .with_long(9, long(start + self.data));
        if self.data > 0 {
            meta = meta.with_long(11, long(start));
        }
        if how.statistics {
            let said = statistics(order, &self.known, self.nulls, older.named, older.bounds);
            meta = meta.with_struct(12, said);
            let sizes = self.sizes();
            if sizes != Struct::default() {
                meta = meta.with_struct(16, sizes);
            }
        }
        if !older.counts {
            return meta;
        }
        let of_each = self.of_each.iter().map(|(kind, encoding, count)| {
            let one = Struct::default().with_int(1, *kind).with_int(2, *encoding);
            one.with_int(3, long(*count))
        });
        meta.with_structs(13, of_each.collect())
    }

    /// What was asked for and is not there, with that which is known.
    fn without(&self, order: Option<&Order>, how: &Pages) -> Vec<String> {
        let mut told = self.told.clone();
        let asked = how.statistics || how.page_statistics || how.index;
        if !asked || self.nulls == self.count {
            return told;
        }
        let Some(order) = order else {
            told.push("its type has no order: nothing says what its values are between".into());
            return told;
        };
        let bounds = self
            .pages
            .iter()
            .filter_map(|page| page.known.bounds.as_ref());
        let cut: Vec<_> = bounds.map(|bounds| order.cut(bounds)).collect();
        if cut.contains(&None) {
            told.push(format!(
                "values of more than {MOST_BOUND} bytes: nothing says what they are between"
            ));
        } else if cut.iter().flatten().any(|(_, exact)| *exact != [true; 2]) {
            told.push(format!(
                "its statistics have the first {CUT} bytes of values that are longer"
            ));
        }
        let none = |page: &Page| page.known.bounds.is_none() && page.nulls < page.count;
        if how.index && self.pages.iter().any(none) {
            told.push(
                "a page has values that are all no number: nothing says what its pages are between"
                    .into(),
            );
        }
        told
    }

    /// How much of what the column holds: what its pages do.
    fn sizes(&self) -> Struct {
        let mut all = Sizes::default();
        let add = |all: &mut Vec<i64>, page: &[i64]| {
            all.resize(page.len(), 0);
            all.iter_mut().zip(page).for_each(|(all, one)| *all += one);
        };
        for page in &self.pages {
            if let Some(bytes) = page.sizes.bytes {
                *all.bytes.get_or_insert(0) += bytes;
            }
            add(&mut all.repeats, &page.sizes.repeats);
            add(&mut all.defined, &page.sizes.defined);
        }
        let mut sizes = Struct::default();
        if let Some(bytes) = all.bytes {
            sizes = sizes.with_long(1, bytes);
        }
        if !all.repeats.is_empty() {
            sizes = sizes.with_longs(2, all.repeats);
        }
        if !all.defined.is_empty() {
            sizes = sizes.with_longs(3, all.defined);
        }
        sizes
    }

    /// Where the pages of data are, for a column whose pages start at `start`
    /// in the file.
    pub fn offsets(&self, start: usize) -> Struct {
        let place = |page: &Page| {
            Struct::default()
                .with_long(1, (start + page.at) as i64)
                .with_int(2, page.length as i64)
                .with_long(3, page.row as i64)
        };
        let places = Struct::default().with_structs(1, self.pages.iter().map(place).collect());
        let bytes = self.pages.iter().map(|page| page.sizes.bytes);
        match bytes.collect::<Option<Vec<i64>>>() {
            Some(bytes) if !bytes.is_empty() => places.with_longs(2, bytes),
            _ => places,
        }
    }

    /// What the values of each page are between. None for a column that has
    /// no order, and where a page has values and no bounds that are written.
    pub fn index(&self, order: Option<&Order>) -> Option<Struct> {
        let order = order?;
        let bounds = |page: &Page| match (&page.known.bounds, page.nulls < page.count) {
            (_, false) => Some((Vec::new(), Vec::new())),
            (Some(bounds), true) => {
                let (bounds, _) = order.cut(bounds)?;
                Some((bounds.least, bounds.most))
            }
            (None, true) => None,
        };
        let all: Vec<(Vec<u8>, Vec<u8>)> = self.pages.iter().map(bounds).collect::<Option<_>>()?;
        let empty = || self.pages.iter().map(|page| page.nulls == page.count);
        // Whether they go up, or down, from one page that has values to the
        // next.
        let there: Vec<_> = all
            .iter()
            .zip(empty())
            .filter(|(_, empty)| !empty)
            .collect();
        let goes = |way: fn(std::cmp::Ordering) -> bool| {
            there.windows(2).all(|two| {
                let ((one, _), (other, _)) = (two[0], two[1]);
                way(order.compare(&one.0, &other.0)) && way(order.compare(&one.1, &other.1))
            })
        };
        let boundary = match (goes(|way| way.is_le()), goes(|way| way.is_ge())) {
            (true, _) => 1,
            (_, true) => 2,
            _ => 0,
        };
        let (least, most): (Vec<_>, Vec<_>) = all.into_iter().unzip();
        let bytes = |all: Vec<Vec<u8>>| all.into_iter().map(Tree::Binary).collect();
        let index = Struct::default()
            .with_flags(1, empty())
            .with_list(2, BINARY, bytes(least))
            .with_list(3, BINARY, bytes(most))
            .with_int(4, boundary)
            .with_longs(5, self.pages.iter().map(|page| page.nulls as i64));
        let times = |index: Struct, id, of: fn(&Sizes) -> &Vec<i64>| {
            let times = self.pages.iter().flat_map(|page| of(&page.sizes));
            let times: Vec<i64> = times.copied().collect();
            match times.is_empty() {
                true => index,
                false => index.with_longs(id, times),
            }
        };
        let index = times(index, 6, |sizes| &sizes.repeats);
        let index = times(index, 7, |sizes| &sizes.defined);
        let nans = self.pages.iter().map(|page| Some(page.known.nans? as i64));
        Some(match nans.collect::<Option<Vec<i64>>>() {
            Some(nans) => index.with_longs(8, nans),
            None => index,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::thrift::structure;
    use super::super::{Column, Field, Logical, Physical, RowGroup, Schema, Settings, write};
    use super::*;

    fn file(values: Values, pages: Pages) -> Vec<u8> {
        let physical = match &values {
            Values::Int64(_) => Physical::Int64,
            _ => Physical::Bytes,
        };
        let field = Field::column("a", physical);
        let field = match &values {
            Values::Text { .. } => field.means(Logical::String),
            _ => field,
        };
        let schema = Schema::new(&[field]).unwrap();
        let columns = vec![Column::new(0, "a", None, values)];
        let settings = Settings {
            pages,
            ..Settings::default()
        };
        let groups = [RowGroup { index: 0, columns }];
        write(&schema, &groups, &settings).unwrap().bytes
    }

    /// The headers of the pages of the only column, and what each holds.
    fn pages(file: &[u8]) -> Vec<(Struct, Vec<u8>)> {
        let footer = super::super::footer(file).unwrap();
        let group = footer.list(4).next().unwrap();
        let meta = group.list(1).next().unwrap().structure(3).unwrap().clone();
        let mut left = &file[4..4 + meta.int(7).unwrap() as usize];
        let mut pages = Vec::new();
        while !left.is_empty() {
            let (header, end) =
                structure(left, |header, end| Ok((Struct::of(&header)?, end))).unwrap();
            let size = header.int(3).unwrap() as usize;
            pages.push((header, left[end..end + size].to_vec()));
            left = &left[end + size..];
        }
        pages
    }

    /// The checksum that gzip has, one bit at a time.
    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |mut crc, byte| {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ ((crc & 1) * 0xedb8_8320);
            }
            crc
        })
    }

    #[test]
    fn a_page_has_the_sum_of_its_bytes_as_they_are_in_the_file() {
        for version_two in [false, true] {
            let how = Pages {
                codec: Codec::Snappy,
                checksums: true,
                version_two,
                rows: 40,
                ..Pages::default()
            };
            let of = |checksums| {
                let values = Values::Int64((0..100).map(|at| at % 7).collect());
                pages(&file(
                    values,
                    Pages {
                        checksums,
                        ..how.clone()
                    },
                ))
            };
            let all = of(true);
            // The dictionary, and three pages of data.
            assert_eq!(all.len(), 4);
            for (header, body) in all {
                assert_eq!(header.int(4), Some(i64::from(crc(&body) as i32)));
            }
            assert!(of(false).iter().all(|(header, _)| !header.has(4)));
        }
    }

    #[test]
    fn a_page_has_no_more_than_it_is_asked_to_hold() {
        let sizes = |rows, bytes, long: usize| {
            let values = Values::text((0..10).map(|at| "x".repeat(if at == 4 { long } else { 6 })));
            let how = Pages {
                rows,
                bytes,
                dictionary: Dictionaries::Never,
                ..Pages::default()
            };
            let all = pages(&file(values, how));
            let count = |(header, _): &(Struct, Vec<u8>)| header.structure(5).unwrap().int(1);
            all.iter()
                .map(|page| count(page).unwrap())
                .collect::<Vec<i64>>()
        };
        // Each value takes 10 bytes.
        assert_eq!(sizes(100, 1000, 6), [10]);
        assert_eq!(sizes(4, 1000, 6), [4, 4, 2]);
        assert_eq!(sizes(100, 30, 6), [3, 3, 3, 1]);
        assert_eq!(sizes(100, 29, 6), [2, 2, 2, 2, 2]);
        // A row that is longer than that has a page of its own.
        assert_eq!(sizes(100, 30, 40), [3, 1, 1, 3, 2]);
        assert_eq!(sizes(0, 0, 6), [1; 10]);
    }

    /// The pages after the one whose values are not all in the dictionary
    /// have their values, and it holds those of the others alone.
    #[test]
    fn a_dictionary_that_is_full_is_left() {
        let how = |dictionary_bytes| Pages {
            dictionary: Dictionaries::Always,
            dictionary_bytes,
            rows: 10,
            ..Pages::default()
        };
        let values = || Values::Int64((0..40).map(|at| at / 2).collect());
        let all = |most| {
            let all = pages(&file(values(), how(most)));
            let kind = |header: &Struct| match header.structure(7) {
                Some(head) => (2, head.int(1).unwrap()),
                None => (0, header.structure(5).unwrap().int(2).unwrap()),
            };
            all.iter()
                .map(|(header, _)| kind(header))
                .collect::<Vec<_>>()
        };
        assert_eq!(all(8 * 20), [(2, 20), (0, 8), (0, 8), (0, 8), (0, 8)]);
        // Twelve of them fit, and those of the third page do not.
        assert_eq!(all(8 * 12), [(2, 10), (0, 8), (0, 8), (0, 0), (0, 0)]);
        // None at all where the first page needs more.
        assert_eq!(all(8 * 4), [(0, 0); 4]);
    }

    #[test]
    fn a_page_of_version_two_is_compressed_when_it_is_shorter() {
        let of = |values| {
            let how = Pages {
                codec: Codec::Zstd,
                version_two: true,
                dictionary: Dictionaries::Never,
                ..Pages::default()
            };
            let (header, body) = pages(&file(values, how)).remove(0);
            (header.structure(8).unwrap().get(7).cloned(), body.len())
        };
        let (packed, length) = of(Values::Int64(vec![1; 100]));
        assert_eq!(packed, Some(Tree::Byte(1)));
        assert!(length < 100);
        assert_eq!(of(Values::Int64(vec![1])), (Some(Tree::Byte(2)), 8));
    }
}
