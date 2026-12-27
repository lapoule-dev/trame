//! What is measured of a description that a search found, against the truth.
//!
//! Each measure is a function of what it is given and nothing else, so that
//! it is tested on cases written by hand.
//!
//! - **Bits**: the share of the bits of the null description that a
//!   description saves ([`saved`]).
//! - **Boundaries**: a description cuts a file into fields; a boundary is
//!   where a field starts, the start of the file aside. Against the truth,
//!   the precision is the share of the boundaries of the candidate that are
//!   boundaries of the truth, the recall the share of those of the truth
//!   that the candidate has, and a field of the truth is found exactly when
//!   the candidate has a field of the same two ends ([`Boundaries`]). They
//!   are counted over all the files together, not averaged file by file.

use std::collections::BTreeSet;
use std::num::NonZero;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use trame_core::model::Library;
use trame_score::{Files, Score};
use trame_search::{Found, Limits, Node, Stopped};

use super::labels::Part;

/// The share of the bits of the null that a description saves, when it
/// takes `bits` where the null takes `null_bits`: below zero when it takes
/// more, and none when the null takes nothing, as on no file.
pub fn saved(bits: f64, null_bits: f64) -> Option<f64> {
    (null_bits > 0.0).then(|| (null_bits - bits) / null_bits)
}

/// The boundaries of a candidate against those of the truth, counted over
/// files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Boundaries {
    /// The boundaries of the candidate.
    pub proposed: u64,
    /// Those of the truth.
    pub real: u64,
    /// Those that are of both.
    pub common: u64,
    /// The fields of the truth.
    pub fields: u64,
    /// Those of which the candidate has both ends as the ends of one field.
    pub exact: u64,
}

/// Where the fields of a file start, the start of the file aside.
fn starts(parts: &[Part]) -> BTreeSet<usize> {
    let starts = parts.iter().map(|part| part.start);
    starts.filter(|start| *start > 0).collect()
}

impl Boundaries {
    /// Counts one file: its fields under the truth, and under the
    /// candidate.
    pub fn add(&mut self, truth: &[Part], candidate: &[Part]) {
        let (real, proposed) = (starts(truth), starts(candidate));
        self.proposed += proposed.len() as u64;
        self.real += real.len() as u64;
        self.common += real.intersection(&proposed).count() as u64;
        let ends = |part: &Part| (part.start, part.end);
        let found: BTreeSet<(usize, usize)> = candidate.iter().map(ends).collect();
        self.fields += truth.len() as u64;
        self.exact += truth
            .iter()
            .filter(|part| found.contains(&ends(part)))
            .count() as u64;
    }

    /// The share of the boundaries of the candidate that are real: 1 when
    /// it has none, as none of them is wrong.
    pub fn precision(&self) -> f64 {
        match self.proposed {
            0 => 1.0,
            proposed => self.common as f64 / proposed as f64,
        }
    }

    /// The share of the real boundaries that the candidate has: 1 when
    /// there is none to find.
    pub fn recall(&self) -> f64 {
        match self.real {
            0 => 1.0,
            real => self.common as f64 / real as f64,
        }
    }

    /// The harmonic mean of the two: 0 when both are.
    pub fn f1(&self) -> f64 {
        let (precision, recall) = (self.precision(), self.recall());
        match precision + recall {
            sum if sum > 0.0 => 2.0 * precision * recall / sum,
            _ => 0.0,
        }
    }

    /// The share of the fields of the truth that the candidate has with
    /// both their ends: 1 when there is no field.
    pub fn exact_share(&self) -> f64 {
        match self.fields {
            0 => 1.0,
            fields => self.exact as f64 / fields as f64,
        }
    }
}

/// How far a search of the battery goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// The most candidates that it verifies.
    pub budget: usize,
    /// How many files it reads at the same time: the result is the same on
    /// any number.
    pub threads: NonZero<usize>,
}

/// The longest that one search runs. It is far past what a search of the
/// battery takes, so that it changes no result: a search that reaches it
/// would not end, and says that it was stopped by it.
pub const TIME_LIMIT: Duration = Duration::from_secs(30 * 60);

/// The most moves of one candidate that a search verifies: what the search
/// takes when nothing is said.
pub fn each() -> usize {
    Limits::default().each
}

/// The score of a description on files seen and held, or why the scorer
/// gives none, in its own words: a file that the description does not
/// read, a construct that it has no rule for. Nothing else in the battery
/// calls the scorer, and nothing is put in the place of a score that it
/// does not give.
pub fn scored(library: &Library, files: &Files<'_>) -> Result<Score, String> {
    let one = NonZero::<usize>::MIN;
    trame_score::score_on(library, files, one).map_err(|why| why.to_string())
}

/// What a search found on files seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Searched {
    /// Its best candidate, as the search itself names it ([`best_of`]).
    pub best: Library,
    /// Whether the best candidate is the description that a search starts
    /// from: one field of bytes to the end of the file.
    pub is_null: bool,
    /// What stopped it: `nothing left`, `budget` or `time`.
    pub stopped: &'static str,
    /// How many candidates it verified, and how many of them are possible.
    pub verified: u64,
    pub possible: u64,
}

/// The candidate that a search names its best: the first of those that it
/// kept, which it puts in its own order. The battery ranks nothing: a
/// search that ranks its candidates otherwise is measured on another
/// candidate.
pub fn best_of(found: &Found) -> Option<&Node> {
    let best = found.kept.first()?;
    found.nodes.iter().find(|node| node.id == best.id)
}

impl Searched {
    /// What is measured of what a search found.
    pub fn of(found: &Found) -> Result<Searched, String> {
        let best = best_of(found).ok_or("the search names no best candidate")?;
        Ok(Searched {
            best: best.library.clone(),
            is_null: best.id == 0,
            stopped: match found.stopped {
                Stopped::NothingLeft => "nothing left",
                Stopped::Budget => "budget",
                Stopped::Time => "time",
            },
            verified: found.ledger.verified,
            possible: found.ledger.possible,
        })
    }
}

/// What a search of the battery is given, but for the files.
pub fn limits(reach: &Reach) -> Limits {
    Limits {
        budget: reach.budget,
        time: TIME_LIMIT,
        each: each(),
        threads: reach.threads,
    }
}

/// Searches a description of files. Nothing else in the battery calls the
/// search: a change of its interface is a change here.
pub fn searched(seen: &[&[u8]], reach: &Reach) -> Result<Searched, String> {
    let found = trame_search::search(seen, &[], &limits(reach)).map_err(|why| why.to_string())?;
    Searched::of(&found)
}
