//! What is measured of a description that a search found, against the truth.
//!
//! Each measure is a function of what it is given and nothing else, so that
//! it is tested on cases written by hand.
//!
//! - **Bits**: the share of the bits of the null description that the data
//!   takes less under a description ([`saved`]), on the files seen and on
//!   the held files: the same quantity on both, so that the two are
//!   compared. The bits of the description itself are not in it: they are
//!   given beside, in bits.
//! - **Files told apart**: whether a description reads the files of the
//!   format and refuses the others, in one number that reading everything
//!   or nothing does not raise ([`told_apart`]).
//! - **Boundaries**: a description cuts a file into fields; a boundary is
//!   where a field starts, the start of the file aside. Against the truth,
//!   the precision is the share of the boundaries of the candidate that are
//!   boundaries of the truth, the recall the share of those of the truth
//!   that the candidate has, and a field of the truth is found exactly when
//!   the candidate has a field of the same two ends ([`Boundaries`]). They
//!   are counted over all the files together, not averaged file by file.
//!   A share of nothing has no value ([`share`]): the precision of a
//!   candidate that proposes no boundary, the recall where the truth has
//!   none, the share of no wrong file.
//!
//! # What a field is
//!
//! One rule, the same for the truth and for a candidate
//! ([`super::labels::parts`]), so that the same mistake costs the same in
//! every family:
//!
//! - a field is the bytes of one leaf of the description: a number, bytes,
//!   a text, a constant. A byte that several leaves cover is of the first;
//! - **an array of plain numbers is one field**, whether the description
//!   reads it as a column or one number at a time. Under the truth, a
//!   boundary between two of its numbers is neither asked of a candidate
//!   nor counted against it; one inside a number is wrong. An array of
//!   structures, of texts or of bytes is not one: each element has its
//!   fields;
//! - **bit fields are one field from a byte boundary to the next byte
//!   boundary where one of them ends**: `b5` then `b11` is one field of
//!   two bytes, and `b4`, `b4`, `b8` is two fields of one byte each. A
//!   candidate is not asked where the bits are cut inside the bytes;
//! - the body of a field under a `process` or a layer is one field, and no
//!   boundary inside it is judged;
//! - bytes that no leaf reads, as what ends a text, are a field.
//!
//! The leaves are those of a run of the engine
//! ([`trame_cli::Parser::leaves`]): where a field starts asks nothing of
//! what it costs, and is measured of a description that the scorer has no
//! price for as of any other.
//!
//! A text format of level 2 has for its truth the general grammar of its
//! syntax, not the schema that its files were drawn from: its fields are
//! the tokens of the syntax, each string, number and word, with what is
//! between them, and a candidate is judged on those. That a candidate
//! found the schema, the same members in every file, is not measured.

use std::collections::BTreeSet;
use std::num::NonZero;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use trame_cli::Parser;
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

/// The share that a part is of a whole: none of nothing. No measure of the
/// battery gives a value to a share of nothing, neither 0 nor 1: it is in
/// no mean, and the table shows a dash.
pub fn share(part: u64, of: u64) -> Option<f64> {
    (of > 0).then(|| part as f64 / of as f64)
}

/// How well a description tells the files of a format from the others:
/// the share of the held files that it reads, plus the share of the wrong
/// files that it refuses, less one. A description that reads every file
/// refuses no wrong one, and one that reads none refuses them all: both
/// have 0, where either share alone would have them at the best. The truth
/// has 1. None when there is no held file, or no wrong one.
pub fn told_apart(read: Option<f64>, refused: Option<f64>) -> Option<f64> {
    Some(read? + refused? - 1.0)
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
    /// candidate, which has none in a file that it does not read. A
    /// boundary of the candidate that the truth does not judge
    /// ([`Part::unjudged`]) is as if the candidate did not have it: it is
    /// not counted, and the fields on its two sides are one.
    pub fn add(&mut self, truth: &[Part], candidate: &[Part]) {
        let judged = |at: &usize| !truth.iter().any(|part| part.unjudged(*at));
        let real = starts(truth);
        let proposed: BTreeSet<usize> = starts(candidate).into_iter().filter(judged).collect();
        self.proposed += proposed.len() as u64;
        self.real += real.len() as u64;
        self.common += real.intersection(&proposed).count() as u64;
        // A field of the truth is found when the candidate has both its
        // ends, the ends of the file among them, and nothing between.
        let (first, last) = (candidate.first(), candidate.last());
        let ends = |at: usize| {
            let of_file = first.is_some_and(|part| part.start == at)
                || last.is_some_and(|part| part.end == at);
            of_file || proposed.contains(&at)
        };
        let found = |part: &&Part| {
            let between = (part.start + 1).min(part.end)..part.end;
            ends(part.start) && ends(part.end) && proposed.range(between).next().is_none()
        };
        self.fields += truth.len() as u64;
        self.exact += truth.iter().filter(found).count() as u64;
    }

    /// The share of the boundaries of the candidate that are real: none
    /// when it has none, as a candidate that proposes nothing is not
    /// precise.
    pub fn precision(&self) -> Option<f64> {
        share(self.common, self.proposed)
    }

    /// The share of the real boundaries that the candidate has: none when
    /// there is none to find.
    pub fn recall(&self) -> Option<f64> {
        share(self.common, self.real)
    }

    /// The harmonic mean of the two, which is twice the boundaries of both
    /// over those of one and those of the other: 0 when the candidate has
    /// none and some are to find, none when neither has any.
    pub fn f1(&self) -> Option<f64> {
        share(2 * self.common, self.proposed + self.real)
    }

    /// The share of the fields of the truth that the candidate has with
    /// both their ends: none when there is no field, as on no file.
    pub fn exact_share(&self) -> Option<f64> {
        share(self.exact, self.fields)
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
/// would not end, and says that it was stopped by it. What such a search
/// found is not measured: where the clock stops a search depends on the
/// machine and on what else it does, and a number is given only with the
/// command, the seed and the budget that make it again.
pub const TIME_LIMIT: Duration = Duration::from_secs(30 * 60);

/// The most moves of one candidate that a search verifies: what the search
/// takes when nothing is said.
pub fn each() -> usize {
    Limits::default().each
}

/// What the scorer lacks when it gives no score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Lack {
    /// A rule for something that the description says: it has no price,
    /// whatever the files.
    Rule,
    /// Nothing but its own exactness: it met something that its rules say
    /// cannot be. This is an error of the scorer, by its own words, and
    /// says nothing of the description.
    Error,
    /// The end of the run on a file seen: it was given up on, and whether
    /// the description reads it is not known.
    End,
    /// A file seen that the description reads and makes again.
    File,
}

impl Lack {
    /// What is said first of a description that has no score.
    pub fn says(self) -> &'static str {
        match self {
            Lack::Rule => "no price",
            Lack::Error => "an error of the scorer",
            Lack::End => "given up on a file seen",
            Lack::File => "not possible on a file seen",
        }
    }
}

/// Why there is no score, in the words of the scorer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoScore {
    pub lack: Lack,
    pub why: String,
}

/// What the scorer says of an error of its own, which it names as it names
/// what it has no rule for: nothing but these words tells the two apart.
const OWN_ERROR: &str = "(an error of the scorer)";

impl From<trame_score::NoScore> for NoScore {
    fn from(why: trame_score::NoScore) -> NoScore {
        let lack = match &why {
            trame_score::NoScore::Unscored(what) if what.construct.ends_with(OWN_ERROR) => {
                Lack::Error
            }
            trame_score::NoScore::Unscored(_) => Lack::Rule,
            trame_score::NoScore::Impossible(what) => match what.why {
                trame_score::Why::GaveUp(_) => Lack::End,
                _ => Lack::File,
            },
        };
        let why = why.to_string();
        NoScore { lack, why }
    }
}

/// The score of a description on files seen and held, or why the scorer
/// gives none, in its own words: a file that the description does not
/// read, a construct that it has no rule for. Nothing else in the battery
/// calls the scorer, and nothing is put in the place of a score that it
/// does not give: no other measure waits for it.
pub fn scored(library: &Library, files: &Files<'_>) -> Result<Score, NoScore> {
    let one = NonZero::<usize>::MIN;
    trame_score::score_on(library, files, one).map_err(NoScore::from)
}

/// The score over the files that a description reads of some, which pays
/// for saying which: none where it reads none of them.
pub fn where_read(parser: &Parser, files: &[&[u8]]) -> Result<Option<Score>, NoScore> {
    let files = Files {
        seen: files,
        held: &[],
    };
    let partial = trame_score::score_parser(parser, &files);
    let score = partial
        .map_err(|why| NoScore::from(trame_score::NoScore::from(why)))?
        .score;
    Ok((score.files > 0).then_some(score))
}

/// What a search that the clock stopped says stopped it.
pub const TIME: &str = "time";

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
                Stopped::Time => TIME,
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
