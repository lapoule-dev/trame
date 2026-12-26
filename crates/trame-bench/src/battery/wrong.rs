//! Files that are almost of a format: a file of it with one change, which
//! the truth refuses.
//!
//! A change is of one sort ([`Sort`]). Only the files that the truth
//! refuses are kept: a length that is one more may still give a file of the
//! format, and then it is one, not a wrong one. The truth refuses a file
//! that it does not read to its last byte and write again the same, one in
//! which what it reads at a position cannot be read, and one in which
//! something that it states does not hold, as a checksum.

use std::collections::BTreeSet;

use serde::Serialize;
use trame_core::hash::Hash;
use trame_core::prim::{Order, Prim};
use trame_score::Leaf;

use super::format::{Format, Made};
use super::labels::Kind;
use super::piece::Role;
use super::rng::{Rng, mix};

/// What is changed in a file to make it wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    /// One byte of a constant.
    Constant,
    /// A length, one more or one less.
    Length,
    /// A count, one more or one less.
    Count,
    /// A position, one more or one less.
    Position,
    /// One byte of a checksum.
    Checksum,
    /// A tag that no file of the format has.
    Tag,
    /// The file without its last byte.
    Cut,
    /// The file with one byte more at its end.
    Added,
}

impl Sort {
    pub const ALL: [Sort; 8] = [
        Sort::Constant,
        Sort::Length,
        Sort::Count,
        Sort::Position,
        Sort::Checksum,
        Sort::Tag,
        Sort::Cut,
        Sort::Added,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Sort::Constant => "constant",
            Sort::Length => "length",
            Sort::Count => "count",
            Sort::Position => "position",
            Sort::Checksum => "checksum",
            Sort::Tag => "tag",
            Sort::Cut => "cut",
            Sort::Added => "added",
        }
    }
}

/// A file that is almost of a format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    pub sort: Sort,
    /// The file it was made from, by its place among the files given.
    pub from: usize,
    /// Where the change is.
    pub at: usize,
    pub bytes: Vec<u8>,
}

/// The values of the tags of files, each with the path of its field.
pub type Tags = BTreeSet<(String, Vec<u8>)>;

/// How many times a change that may fail is drawn again.
const TRIES: usize = 16;

/// A number of some bytes, one more or one less, in the same bytes: past
/// the last it is the first again.
pub fn stepped(bytes: &mut [u8], order: Order, up: bool) {
    let mut places: Vec<&mut u8> = bytes.iter_mut().collect();
    if order == Order::Big {
        places.reverse();
    }
    // From the lowest byte on, while the step carries.
    for byte in places {
        let (stepped, carried) = match up {
            true => byte.overflowing_add(1),
            false => byte.overflowing_sub(1),
        };
        *byte = stepped;
        if !carried {
            break;
        }
    }
}

impl Format {
    /// Whether the truth refuses a file: it does not read it to its last
    /// byte and write it again the same, with all that it reads at a
    /// position ([`Format::leaves`]), or something that it states of it
    /// does not hold.
    pub fn refuses(&self, file: &[u8]) -> bool {
        if self.leaves(file).is_err() {
            return true;
        }
        let reader = self.reader();
        match reader.fields(file) {
            Ok(Some(parsed)) => reader
                .unheld(file, &parsed)
                .map_or(true, |unheld| !unheld.is_empty()),
            _ => true,
        }
    }

    /// The tags that files of the format have.
    pub fn tags(&self, files: &[Made]) -> Tags {
        let mut tags = Tags::new();
        for file in files {
            for leaf in file
                .leaves
                .iter()
                .filter(|leaf| self.role(leaf) == Role::Tag)
            {
                let bytes = &file.bytes[leaf.start as usize..leaf.end as usize];
                tags.insert((leaf.path.clone(), bytes.to_vec()));
            }
        }
        tags
    }

    /// A file with one change of a sort, and where the change is: none when
    /// the file has nothing of that sort to change. It may still be a file
    /// of the format.
    pub fn changed(
        &self,
        sort: Sort,
        file: &Made,
        tags: &Tags,
        rng: &mut Rng,
    ) -> Option<(usize, Vec<u8>)> {
        let mut bytes = file.bytes.clone();
        let some = |leaf: &&Leaf| leaf.end > leaf.start;
        let of = |role: Role| {
            let leaves = file.leaves.iter().filter(some);
            leaves
                .filter(|leaf| self.role(leaf) == role)
                .collect::<Vec<&Leaf>>()
        };
        // A number, one more or one less.
        let step = |role: Role, rng: &mut Rng, bytes: &mut Vec<u8>| {
            let numbers: Vec<(&Leaf, Prim)> = of(role)
                .into_iter()
                .filter_map(|leaf| Some((leaf, Prim::from_name(&leaf.what)?)))
                .collect();
            let (leaf, prim) = *numbers.get(rng.below(numbers.len().max(1) as u64) as usize)?;
            let order = prim.order().unwrap_or(Order::Little);
            let (start, end) = (leaf.start as usize, leaf.end as usize);
            stepped(&mut bytes[start..end], order, rng.one_in(2));
            Some(start)
        };
        // One byte of a field, which is another after it.
        let one_byte = |leaves: Vec<&Leaf>, rng: &mut Rng, bytes: &mut Vec<u8>| {
            let leaf = leaves.get(rng.below(leaves.len().max(1) as u64) as usize)?;
            let at = leaf.start + rng.below(leaf.end - leaf.start);
            bytes[at as usize] ^= 1 + rng.below(255) as u8;
            Some(at as usize)
        };
        let at = match sort {
            Sort::Constant => {
                let constants = file.leaves.iter().filter(some);
                let constants = constants.filter(|leaf| Kind::of(&leaf.what) == Kind::Constant);
                one_byte(constants.collect(), rng, &mut bytes)?
            }
            Sort::Length => step(Role::Length, rng, &mut bytes)?,
            Sort::Count => step(Role::Count, rng, &mut bytes)?,
            Sort::Position => step(Role::Offset, rng, &mut bytes)?,
            Sort::Checksum => one_byte(of(Role::Checksum), rng, &mut bytes)?,
            Sort::Tag => {
                let found = of(Role::Tag);
                let leaf = found.get(rng.below(found.len().max(1) as u64) as usize)?;
                let (start, end) = (leaf.start as usize, leaf.end as usize);
                let unseen = (0..TRIES).find_map(|_| {
                    let tag = rng.bytes(end - start);
                    (!tags.contains(&(leaf.path.clone(), tag.clone()))).then_some(tag)
                })?;
                bytes[start..end].copy_from_slice(&unseen);
                start
            }
            Sort::Cut => {
                bytes.pop()?;
                bytes.len()
            }
            Sort::Added => {
                bytes.push(rng.byte());
                bytes.len() - 1
            }
        };
        Some((at, bytes))
    }

    /// Files that are almost of the format, `most` at most: files among
    /// those given, each with one change, that the truth refuses. The
    /// sorts of change take turns, and no two files are the same. `tags`
    /// are those of every file of the format.
    pub fn wrong(&self, files: &[Made], tags: &Tags, most: usize) -> Vec<Wrong> {
        let mut wrong = Vec::new();
        let mut known: BTreeSet<Hash> = BTreeSet::new();
        let sorts = Sort::ALL.len();
        for round in 0..sorts {
            for (from, file) in files.iter().enumerate() {
                if wrong.len() >= most {
                    return wrong;
                }
                let sort = Sort::ALL[(from + round) % sorts];
                let seed = mix(
                    mix(self.seed, 0x77_726f_6e67),
                    (round * files.len() + from) as u64,
                );
                let changed = self.changed(sort, file, tags, &mut Rng::new(seed));
                let Some((at, bytes)) = changed else {
                    continue;
                };
                if self.refuses(&bytes) && known.insert(Hash::of(&bytes)) {
                    let (sort, bytes) = (sort, bytes);
                    wrong.push(Wrong {
                        sort,
                        from,
                        at,
                        bytes,
                    });
                }
            }
        }
        wrong
    }
}
