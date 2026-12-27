//! Files that are of no format, of three sorts: bytes drawn evenly, a
//! stream that a key makes and that looks as if it were drawn, and bytes
//! from the middle of text that was compressed, with no header at all.
//!
//! On such files a search should find nothing: the best description is the
//! one that says nothing. Their sizes are as those of the files of the
//! formats.
//!
//! A fourth sort is a control, and is not of no format: text that was
//! compressed, whole, in one of six containers in turn, each with the
//! header that its container has. There a search may find structure, and
//! it is right when it does.

use std::collections::BTreeSet;

use serde::Serialize;
use trame_codec::{Codec, Settings};
use trame_core::hash::Hash;

use super::rng::{Rng, mix};
use super::values::words;

/// How many files of no format a battery has.
pub const FILES: usize = 1000;

/// How many files the control has.
pub const CONTROL: usize = 300;

/// A sort of files of no format, or the control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    /// Bytes drawn evenly.
    Uniform,
    /// Text under a stream that a key makes.
    Keyed,
    /// Bytes from the middle of text that was compressed: no header of a
    /// container, no table of a block at a known place, no end.
    Packed,
    /// The control: text that was compressed, whole, in its container.
    Containers,
}

/// The containers of the control, in turn.
pub const CODECS: [Codec; 6] = [
    Codec::Zlib,
    Codec::Gzip,
    Codec::Deflate,
    Codec::Lz4,
    Codec::Zstd,
    Codec::Snappy,
];

impl Sort {
    /// The sorts of no format, then the control.
    pub const ALL: [Sort; 4] = [Sort::Uniform, Sort::Keyed, Sort::Packed, Sort::Containers];

    /// The sorts that are of no format.
    pub const NONE: [Sort; 3] = [Sort::Uniform, Sort::Keyed, Sort::Packed];

    pub fn name(self) -> &'static str {
        match self {
            Sort::Uniform => "uniform",
            Sort::Keyed => "keyed",
            Sort::Packed => "packed",
            Sort::Containers => "containers",
        }
    }

    pub fn named(name: &str) -> Option<Sort> {
        Sort::ALL.into_iter().find(|sort| sort.name() == name)
    }

    /// Whether structure is expected in the files of this sort: they are
    /// not of no format, and what a search finds in them is not false.
    pub fn is_control(self) -> bool {
        self == Sort::Containers
    }

    /// The directory of its manifest in a battery that was written: `none`
    /// for a sort of no format, `control` for the control.
    pub fn place(self) -> &'static str {
        match self.is_control() {
            true => "control",
            false => "none",
        }
    }

    /// How many files are of this sort: the [`FILES`] are shared between
    /// the sorts of no format.
    pub fn count(self) -> usize {
        let sorts = Sort::NONE.len();
        match self.is_control() {
            true => CONTROL,
            false => FILES / sorts + usize::from((self as usize) < FILES % sorts),
        }
    }
}

/// A size as those of the files of the formats: most between 100 bytes and
/// 8 KiB, some smaller and some larger.
///
/// It is even on the scale of the sizes, not of the bytes: as likely
/// between 100 and 200 as between 4000 and 8000. Whole numbers only, as
/// all that a battery is drawn from: the sizes from the least to the most
/// are cut in steps that each go one part in sixteen further than the one
/// before, a step is drawn, then a size in it.
pub fn size(rng: &mut Rng) -> usize {
    let (least, most) = match rng.below(20) {
        0 => (16, 100),
        1 => (8 << 10, 24 << 10),
        _ => (100, 8 << 10),
    };
    let mut steps = Vec::new();
    let mut low: usize = least;
    while low < most {
        let high = (low + (low / 16).max(1)).min(most);
        steps.push((low, high));
        low = high;
    }
    let (low, high) = *rng.pick(&steps);
    low + rng.below((high - low) as u64) as usize
}

/// The stream that a key makes: the bytes in an order that the key
/// shuffles, which goes on being shuffled as it is read.
pub fn stream(key: &[u8], len: usize) -> Vec<u8> {
    let mut state: Vec<u8> = (0..=255).collect();
    let mut other = 0usize;
    for at in 0..256 {
        let of_key = key.get(at % key.len().max(1)).copied().unwrap_or(0);
        other = (other + usize::from(state[at]) + usize::from(of_key)) % 256;
        state.swap(at, other);
    }
    let (mut at, mut other) = (0usize, 0usize);
    let mut next = || {
        at = (at + 1) % 256;
        other = (other + usize::from(state[at])) % 256;
        state.swap(at, other);
        state[(usize::from(state[at]) + usize::from(state[other])) % 256]
    };
    (0..len).map(|_| next()).collect()
}

/// Bytes as a codec that compresses makes them.
fn packed(codec: Codec, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let encoded = trame_codec::encode(codec, bytes, &Settings::default(), &mut out);
    encoded.expect("no setting is given");
    out
}

/// The file of a sort at a place, drawn for the `again`-th time.
fn drawn(seed: u64, sort: Sort, index: usize, again: u64) -> Vec<u8> {
    let seed = mix(mix(seed, 0x6e6f_6e65 + sort as u64), index as u64);
    let mut rng = Rng::new(mix(seed, again));
    let size = size(&mut rng);
    match sort {
        Sort::Uniform => rng.bytes(size),
        Sort::Keyed => {
            let len = rng.count(5, 16);
            let key = rng.bytes(len);
            let text = words(&mut rng, size);
            let stream = stream(&key, size);
            let under = text.bytes().zip(stream).map(|(byte, of_key)| byte ^ of_key);
            under.collect()
        }
        Sort::Packed => {
            // Deflate alone, which has no header and no checksum, of text
            // that is drawn until its stream is twice the size or more.
            // Its first bytes hold the tables of its first block and its
            // last the end of its last: the file is the middle.
            let mut times = 5;
            let stream = loop {
                let text = words(&mut rng.fork(), size * times);
                let stream = packed(Codec::Deflate, text.as_bytes());
                if stream.len() >= 2 * size {
                    break stream;
                }
                times *= 2;
            };
            let start = (stream.len() - size) / 2;
            stream[start..start + size].to_vec()
        }
        Sort::Containers => {
            // The text has the size that was drawn: no container makes it
            // much longer, and none is cut.
            let text = words(&mut rng, size);
            packed(CODECS[index % CODECS.len()], text.as_bytes())
        }
    }
}

/// The files of a sort, for the seed of a battery: no two are the same.
pub fn files(seed: u64, sort: Sort) -> Vec<Vec<u8>> {
    let mut known = BTreeSet::new();
    let mut files = Vec::new();
    for index in 0..sort.count() {
        let mut again = 0;
        let file = loop {
            let file = drawn(seed, sort, index, again);
            // A file that is there already is drawn again: a few times at
            // most, after which it is kept as it is.
            if known.insert(Hash::of(&file)) || again >= 8 {
                break file;
            }
            again += 1;
        };
        files.push(file);
    }
    files
}
