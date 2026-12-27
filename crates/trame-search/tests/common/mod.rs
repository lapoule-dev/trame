//! What the tests of the search share: bytes of a generator of a fixed
//! seed, and files made of records.

#![allow(dead_code)]

use std::num::NonZero;

use trame_core::model::Library;
use trame_score::{Files, score};
use trame_search::moves::{Kind, Proposal, Proposed, proposals};
use trame_search::views::{Sums, determined, fields, tell};
use trame_search::{Code, Gains};

pub const ONE: NonZero<usize> = NonZero::<usize>::MIN;

/// A generator of a fixed seed (SplitMix64): the same numbers every time,
/// each as likely as any other.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number below this one.
    pub fn below(&mut self, bound: usize) -> usize {
        ((u128::from(self.next()) * bound as u128) >> 64) as usize
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.below(256) as u8).collect()
    }

    /// Bytes that are each one of these.
    pub fn among(&mut self, values: &[u8], len: usize) -> Vec<u8> {
        (0..len).map(|_| values[self.below(values.len())]).collect()
    }
}

/// A record: a tag of one byte, a length of two bytes that counts itself,
/// the first byte highest, and a body.
pub fn record(tag: u8, body: &[u8]) -> Vec<u8> {
    let length = (body.len() as u16 + 2).to_be_bytes();
    [&[tag][..], &length, body].concat()
}

/// Files of records: two bytes, then records of the tags `0xa0`, `0xa1` and
/// `0xa2`, then one of the tag `0xee`, then bytes to the end. The bodies of
/// the tag `0xa0` are of four values when `plain` says so: every other byte
/// is as likely as any other.
pub fn recorded(random: &mut Random, files: usize, plain: bool) -> Vec<Vec<u8>> {
    let file = |random: &mut Random| {
        let mut file = random.bytes(2);
        for _ in 0..3 + random.below(4) {
            let tag = [0xa0, 0xa1, 0xa2][random.below(3)];
            let len = random.below(40);
            let body = match plain && tag == 0xa0 {
                true => random.among(b"\x00\x01\x02\x03", 24 + len),
                false => random.bytes(len),
            };
            file.extend(record(tag, &body));
        }
        let last = random.bytes(8);
        file.extend(record(0xee, &last));
        file.extend(random.bytes(30));
        file
    };
    (0..files).map(|_| file(random)).collect()
}

pub fn slices(files: &[Vec<u8>]) -> Vec<&[u8]> {
    files.iter().map(Vec::as_slice).collect()
}

/// What the engines propose for a description on files.
pub fn proposed(library: &Library, files: &[Vec<u8>]) -> Proposed {
    let files = slices(files);
    let mut leaves = fields(library, &files, ONE).unwrap();
    let on = Files {
        seen: &files,
        held: &[],
    };
    let determined = determined(&score(library, &on).unwrap());
    tell(&mut leaves, &determined);
    proposals(library, &leaves, &Sums::of(&files), ONE).unwrap()
}

/// The moves of one kind that would gain bits in all, the best first.
pub fn gaining(library: &Library, files: &[Vec<u8>], kind: Kind) -> Vec<Proposal> {
    let moves = proposed(library, files).moves.into_iter();
    moves
        .filter(|one| one.kind == kind && one.adds.compression > 0.0)
        .collect()
}

/// `data_bits + description_bits` of a description that is possible.
pub fn sum(library: &Library, files: &[Vec<u8>]) -> f64 {
    let files = slices(files);
    let files = Files {
        seen: &files,
        held: &[],
    };
    let score = score(library, &files).unwrap();
    score.data_bits + score.description_bits
}

/// What a description that is possible gains under each of the two codes.
pub fn gains(library: &Library, files: &[Vec<u8>]) -> Gains {
    let files = slices(files);
    let files = Files {
        seen: &files,
        held: &[],
    };
    Gains::of(&score(library, &files).unwrap())
}

/// Holds that a move gives a candidate, and that it adds the bits that it
/// was estimated to add, under each of the two codes.
#[track_caller]
pub fn holds(from: &Library, proposal: &Proposal, files: &[Vec<u8>]) {
    let (before, after) = (gains(from, files), gains(&proposal.library, files));
    for code in Code::ALL {
        let added = after.under(code) - before.under(code);
        let estimated = proposal.adds.under(code);
        assert!(
            (added - estimated).abs() < 1e-6 * added.abs().max(1.0),
            "{code:?}, {}: {added} added, {estimated} estimated",
            proposal.words
        );
    }
}
