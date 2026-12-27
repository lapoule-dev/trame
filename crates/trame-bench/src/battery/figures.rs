//! The figures that the scorer gives of a description on files, each by its
//! name.
//!
//! The scorer keeps its criteria apart and adds none to another, and so
//! does the battery: the truth is set against a candidate
//! ([`super::run`]), and against its neighbours ([`super::neighbours`]), by
//! each figure in turn. What scores the most has to be what is closest to
//! the truth, and the figures that make it so are seen side by side.
//!
//! [`FIGURES`] is all that names them: a figure that the scorer gives more
//! is an entry more, and the documents and the tables have it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use trame_score::Score;
use trame_score::code::which_bits;

use super::chance::Chance;

/// One figure, of which more is better.
pub struct Figure {
    pub name: &'static str,
    /// What it is, as a table says it.
    pub says: &'static str,
    /// Whether it is one that descriptions are ranked by, and that the
    /// truth is set against others by.
    pub ranks: bool,
    /// The bytes that its bound speaks of, when it has one: on these, that
    /// some description has `k` bits of it has a chance of `2^-k` at most.
    pub chance: Option<Chance>,
    /// The figure from a score, and from how many files kept out are not
    /// in the score because the description does not accept them. None on
    /// no file.
    of: fn(&Score, usize) -> Option<f64>,
}

/// The mean over some files: none over no file.
fn each(bits: f64, files: usize) -> Option<f64> {
    (files > 0).then(|| bits / files as f64)
}

/// A figure of the files kept out: none when there is no such file.
fn held(score: &Score, refused: usize, bits: f64) -> Option<f64> {
    (score.held.files + refused > 0).then_some(bits)
}

/// Every figure, in the order of the tables.
pub const FIGURES: [Figure; 6] = [
    Figure {
        name: "bits, seen",
        says: "the bits that the files seen take less than under the null, less those of the description",
        ranks: true,
        chance: None,
        of: |score, _| Some(score.null_bits - score.data_bits - score.description_bits),
    },
    Figure {
        name: "bits, held",
        says: "the bits that the files kept out take less than under the null, coded after the files seen; a file that the description refuses saves nothing",
        ranks: true,
        chance: None,
        of: |score, refused| held(score, refused, score.held.null_bits - score.held.bits),
    },
    Figure {
        name: "evidence, seen",
        says: "what the description determines of the files seen, less its own bits",
        ranks: true,
        chance: Some(Chance::Uniform),
        of: |score, _| Some(score.structure.evidence_bits),
    },
    Figure {
        name: "evidence, held",
        says: "what the description determines of the files kept out, less the bits that say which of them it reads",
        ranks: true,
        chance: None,
        // Which of all of them, and not only of those that the scorer was
        // given.
        of: |score, refused| {
            let (some, all) = (score.held.possible, score.held.files + refused);
            let which = which_bits(some, all);
            held(score, refused, score.held.structure.determined_bits - which)
        },
    },
    Figure {
        name: "determined, seen",
        says: "the bits that the description determines of a file seen, in the mean",
        ranks: false,
        chance: None,
        of: |score, _| each(score.structure.determined_bits, score.files),
    },
    Figure {
        name: "determined, held",
        says: "the same of a file kept out, nothing for one that the description refuses",
        ranks: false,
        chance: None,
        of: |score, refused| {
            let files = score.held.files + refused;
            each(score.held.structure.determined_bits, files)
        },
    },
];

/// The figures that descriptions are ranked by.
pub fn ranking() -> impl Iterator<Item = &'static Figure> {
    FIGURES.iter().filter(|figure| figure.ranks)
}

/// The figures of a description on files, by their names: none of what has
/// no score.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Figures(pub BTreeMap<String, f64>);

impl Figures {
    /// Those of a score, over which `refused` files kept out are not.
    pub fn of(score: &Score, refused: usize) -> Figures {
        let one = |figure: &Figure| Some((figure.name.into(), (figure.of)(score, refused)?));
        Figures(FIGURES.iter().filter_map(one).collect())
    }

    pub fn get(&self, figure: &str) -> Option<f64> {
        self.0.get(figure).copied()
    }

    /// How far these are above others, by each figure that both have and
    /// that ranks: below 0 where they are behind.
    pub fn ahead_of(&self, others: &Figures) -> Figures {
        let one = |figure: &Figure| {
            let (one, other) = (self.get(figure.name)?, others.get(figure.name)?);
            Some((figure.name.into(), rounded(one, other)))
        };
        Figures(ranking().filter_map(one).collect())
    }
}

/// How far a sum of bits is above another, and nothing when the two differ
/// by no more than what the order of a sum makes: two descriptions that
/// say the same have the same figure.
fn rounded(one: f64, other: f64) -> f64 {
    let near = 1e-9 * one.abs().max(other.abs()).max(1.0);
    match one - other {
        far if far.abs() > near => far,
        _ => 0.0,
    }
}

/// How a truth stands to others by one figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stands {
    /// How many others the truth is above.
    pub ahead: usize,
    /// How many have the same figure.
    pub same: usize,
    /// How many are above the truth, and the median of the bits by which.
    pub behind: usize,
    pub behind_by: Option<f64>,
}

/// The middle of some numbers, or the mean of the two in the middle: none
/// of no number.
pub fn median(mut all: Vec<f64>) -> Option<f64> {
    all.sort_by(f64::total_cmp);
    let half = all.len() / 2;
    match all.len() {
        0 => None,
        odd if odd % 2 == 1 => Some(all[half]),
        _ => Some((all[half - 1] + all[half]) / 2.0),
    }
}

impl Stands {
    /// From how far the truth is above each of the others.
    pub fn of(ahead: impl IntoIterator<Item = f64>) -> Stands {
        let mut stands = Stands::default();
        let mut behind = Vec::new();
        for ahead in ahead {
            match ahead {
                ahead if ahead > 0.0 => stands.ahead += 1,
                ahead if ahead < 0.0 => behind.push(-ahead),
                _ => stands.same += 1,
            }
        }
        stands.behind = behind.len();
        stands.behind_by = median(behind);
        stands
    }

    /// How a truth stands to others by each figure, from how far it is
    /// above each of them ([`Figures::ahead_of`]).
    pub fn all<'a>(ahead: impl Iterator<Item = &'a Figures> + Clone) -> BTreeMap<String, Stands> {
        let one = |figure: &Figure| {
            let by = ahead.clone().filter_map(|ahead| ahead.get(figure.name));
            (figure.name.to_string(), Stands::of(by))
        };
        ranking().map(one).collect()
    }

    /// How many others there are.
    pub fn others(&self) -> usize {
        self.ahead + self.same + self.behind
    }
}
