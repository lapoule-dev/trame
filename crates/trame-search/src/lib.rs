//! A first search: descriptions that are possible on files, found from the
//! files alone.
//!
//! A **candidate** is a description that is possible on the files seen: it
//! reads each to its last byte and the writer makes the same bytes again.
//! It has a score ([`trame_score`]). The start is the null, one field of
//! bytes to the end of the file.
//!
//! A **move** changes one leaf of a candidate into something that says more
//! ([`moves`]): a leaf of plain bytes, or a number or bits that a move made
//! of one. It is proposed from the bytes that the leaf covers in
//! every file ([`views`]), and from what is around it there, the stream
//! that holds it and the fields read before it, with an estimate of the
//! bits it would add under each of the two codes of the scorer. The best
//! few are then **verified**: the description is built, read and written
//! back on every file seen, and scored by the scorer. Only a candidate that
//! is possible enters the tree. One that is not is counted in the ledger
//! and dropped: it is never shown.
//!
//! The search looks for the description that is expected to save the most
//! on files never seen, and that says the structure that the files show. The
//! **value** of a candidate is `predicted_read * (Gc + Gs) / 2`: `Gc` is
//! what it saves under the code of the scorer that learns, `Gs` the evidence
//! that the files give for what it says, under the code of what it allows,
//! which learns nothing, and `predicted_read` the share of new files that it
//! is expected to read. The module [`worth`] says why this is the length of
//! one code. The value is the combination of this search, not of the
//! scorer, which sums nothing and whose criteria are all given as they are,
//! here as there: each candidate has its `Gs`, its `Gc` and its share
//! beside its value.
//!
//! The search is **best-first**. It keeps every candidate verified so far,
//! and expands next the one that was not expanded and whose value is the
//! greatest. A claim that gains less than it risks lowers the value: its
//! candidate is left behind, while the moves that claim nothing go on. Of
//! the moves of a candidate, only those that are estimated to add bits under
//! one of the two codes are verified, [`Limits::each`] at most, one in two
//! being the best by what they add under each code ([`worth`]): the same
//! rule, one step earlier, with the estimate of the move in the place of a
//! score. A candidate that turns out to add nothing under either code to
//! the one it was made from stays in the tree, as it is possible, and is not
//! expanded.
//!
//! It **stops** when no candidate is left to expand, when it has verified
//! as many candidates as its budget allows, or when its time is spent:
//! [`Found::stopped`] says which.
//!
//! A description that two ways lead to is verified once: the names of its
//! fields and of its types say where they are and nothing else, and its
//! cases are in the order of their values, so that it is written the same
//! whatever the order of the moves.
//!
//! Three candidates are **named** ([`Best`]): the best by the value, the
//! best by the structure alone, `predicted_read * Gs`, and the best by the
//! compression alone, `predicted_read * Gc`. They may be the same one.
//!
//! Some candidates are **kept**, [`KEPT_MOST`] at most: the [`KEPT_BEST`]
//! of the greatest value, the best candidate first, then the two others that
//! are named, then candidates of the front, those that no other is at least
//! as good as on `Gs`, on `Gc` and on the share of new files. The files
//! kept out are tried on these and on the null, and on nothing else: no
//! move and no choice of the search sees them.
//!
//! Each candidate tells its **claims**: the constants, the chains, the
//! numbers put on a leaf whose size the description does not fix, the
//! numbers that are the size of their stream, the parts sized by a field,
//! and the bits and the fields that bytes are read by, where they say that
//! a field is there, among the moves that led to it, each with how many of
//! the files seen had the place it speaks of ([`Claim`]). A file never seen
//! that has other bytes where a constant is said, whose records do not
//! walk, that has fewer bytes than a number where no size was said, or
//! whose number is not what it has to be, is refused. A constant that every
//! file seen starts with at its first byte, or ends with at its last, is a
//! claim of its own kind, a **signature**, whichever move finds it: it is
//! taken as a rule of the format and not as a habit of the files seen, so
//! that its risk is not counted ([`predicted_read`]). The share of new
//! files that a candidate is expected to read follows from its claims
//! ([`predicted_read`]), and its value from that share.
//!
//! What every file shows and the description does not claim is **told, not
//! claimed**. A candidate that is kept says, of each of its leaves of plain
//! bytes that has two views at least, the bytes that its views all start
//! with, all end with, or all are ([`Always`]), in its outline and beside
//! it. This is an observation on the files seen: the description says
//! nothing of it, so that it refuses no file and costs nothing.
//!
//! Nothing is random: the same files give the same tree, on any number of
//! threads, unless time stops the search.
//!
//! What a search may not exceed is stated, and reaching it is told in what
//! it found ([`Bounds`]): the candidates verified, the time, and the
//! bounds of the moves ([`moves::bounds`]), which are those that each move
//! says and those of the walk over the leaves. The length of a constant,
//! the bytes of a cut, the records of a walk and the tags that end one,
//! the cases of a `switch-on` and the values tried at one time, the depth
//! of the types, the fields of bits in a row, the sizes and the fields
//! proposed for one leaf, the fields before a leaf that are looked at.
//!
//! Nothing here knows a format. A search builds descriptions with the types
//! of the model and has them read by a parser: it reads no description that
//! somebody wrote.

#![forbid(unsafe_code)]

mod always;
pub mod moves;
mod outline;
mod shape;
pub mod views;
pub mod worth;

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::num::NonZero;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use trame_cli::batch;
use trame_core::model::Library;
use trame_score::{Files, Leaf, NoScore, Score, Why};
use worth::Lists;

pub use always::Always;
pub use moves::{Kind, Proposal, Proposed, Reached};
pub use outline::{Signed, outline, outline_with};
pub use shape::{NoRule, Place, Reach};
use views::Determined;
pub use views::NoLeaves;
pub use worth::{Code, Gains, estimated_value, value};

/// How far a search goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most candidates that are verified.
    pub budget: usize,
    /// The longest that it runs: no candidate is verified after.
    pub time: Duration,
    /// The most moves of one candidate that are verified.
    pub each: usize,
    /// How many files are read at the same time.
    pub threads: NonZero<usize>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            budget: 300,
            time: Duration::from_secs(20 * 60),
            each: 6,
            threads: batch::cores(),
        }
    }
}

/// How many candidates of the greatest value are kept, and how many are
/// kept at most, with those of the front.
pub const KEPT_BEST: usize = 8;
pub const KEPT_MOST: usize = 16;

/// What stopped a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Stopped {
    /// No candidate is left to expand.
    #[serde(rename = "nothing left")]
    NothingLeft,
    /// As many candidates were verified as the budget allows.
    #[serde(rename = "budget")]
    Budget,
    /// The time is spent.
    #[serde(rename = "time")]
    Time,
}

/// What became of the moves of one kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tried {
    /// How many the engine proposed.
    pub proposed: u64,
    /// How many of them were verified.
    pub verified: u64,
    /// How many of these are candidates.
    pub possible: u64,
    /// How many are not: they are dropped.
    pub impossible: u64,
    /// How many more the engine would have proposed, that were withheld:
    /// what the views showed was not worth the bits that say it
    /// ([`moves::Proposed::withheld`]).
    pub withheld: u64,
    /// How many changes the engine drafted that the shapes refused: no
    /// move, and not counted as proposed ([`moves::Proposed::refused`]).
    pub refused: u64,
}

/// Every candidate that was tried, kept or not.
///
/// What is proposed is a description that was built, and that may be
/// verified. Each is counted once more:
/// `proposed = verified + no_gain + seen_before + beyond_the_best +
/// at_the_stop`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Ledger {
    pub proposed: u64,
    pub verified: u64,
    /// How many of these were taken from the list of each of the two codes
    /// ([`worth`]). They add up to all that were verified.
    pub verified_for: BTreeMap<Code, u64>,
    pub possible: u64,
    pub impossible: u64,
    /// The moves whose estimate adds no bit under either code: they are not
    /// verified.
    pub no_gain: u64,
    /// The moves whose estimate adds bits and that were not verified: the
    /// description they give was verified before, by another way.
    pub seen_before: u64,
    /// The same, for those that are not among the best of their candidate.
    pub beyond_the_best: u64,
    /// The moves of the candidate that was being expanded when the search
    /// stopped, that were not looked at: the one that was to be verified,
    /// and those after it.
    pub at_the_stop: u64,
    /// The moves that were withheld, and are not counted as proposed: what
    /// the views showed was not worth the bits that say it.
    pub withheld: u64,
    /// The changes that an engine drafted and that the shapes refused:
    /// they are no moves, and are not counted as proposed
    /// ([`Proposed::refused`]).
    pub refused: u64,
    /// The candidates that were expanded.
    pub expanded: u64,
    /// Those of them whose leaves could not be found again: none is
    /// expected, as a candidate reads every file.
    pub not_expanded: u64,
    /// Why they could not, and how many for each reason.
    pub why_not_expanded: BTreeMap<&'static str, u64>,
    /// The fields of bits of the candidates expanded that no move looked
    /// at, as some files have them at one place of their bytes and others
    /// at another ([`views::Leaf::two_places`]).
    pub bits_at_two_places: u64,
    /// The candidates kept whose leaves could not be found again, by the
    /// reason: nothing is told of what the files seen show of them, and
    /// their spans are empty. None is expected, as a candidate that is
    /// kept reads every file.
    pub kept_not_told: BTreeMap<&'static str, u64>,
    /// The candidates chosen to be kept that could not be scored again,
    /// with the files kept out, by the reason: they are not among those
    /// that are kept. None is expected, as each was scored when it was
    /// verified.
    pub kept_not_scored: BTreeMap<&'static str, u64>,
    /// The candidates kept whose spans the scorer could not tell on the
    /// first file, by the reason: their spans are empty. None is expected.
    pub kept_no_spans: BTreeMap<&'static str, u64>,
    pub by_move: BTreeMap<&'static str, Tried>,
    /// Why the candidates that are not possible are not, and how many for
    /// each reason.
    pub why_impossible: BTreeMap<&'static str, u64>,
}

/// What a candidate claims of every file, by one of the moves that led to
/// it: bytes that are always the same, records that walk, or the width of a
/// number put on a leaf whose size the description does not fix. A file
/// where this does not hold is refused. A signature is a claim too: bytes
/// that every file seen starts with at its first byte, or ends with at its
/// last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Claim {
    /// The kind of the claim: that of its move ([`moves`]), or a
    /// signature, for a constant at an end of the file, whichever move
    /// finds it ([`Kind::Signature`]).
    pub kind: Kind,
    /// The leaf, and what the move did to it, in words.
    #[serde(rename = "move")]
    pub words: String,
    /// How many of the files seen had one view at least of the leaf that
    /// the move changed, when it was proposed.
    pub files: usize,
}

/// The share of new files that a candidate with these claims is expected
/// to read, when so many files were seen: the product, over the claims, of
/// `1 - (F + 1) / ((n + 2) * (F + 2))`, `n` being the files seen and `F`
/// those that had the place of the claim. With no claim it is 1.
///
/// It is the rule of succession, twice. Of `n` files, `F` had such a place:
/// the chance that a new file has one is taken as `(F + 1) / (n + 2)`. The
/// claim held in each of the `F`: the chance that it breaks in one more is
/// taken as `1 / (F + 2)`. The claims are taken as independent.
///
/// A signature is not counted: its factor is 1. The rule of succession
/// takes a claim as a habit of the files seen, which one more file may
/// break. A constant at the first byte of every file seen, or at the last,
/// is taken as a rule of the format instead, by a prior on formats in
/// general: most formats start with fixed bytes, and it is right to refuse
/// a file that does not. So the value of a candidate does not hold the
/// risk of its signature against it. This prior is to confirm: nothing
/// here measured it.
pub fn predicted_read(claims: &[Claim], seen: usize) -> f64 {
    let n = seen as f64;
    let holds = |claim: &Claim| {
        let f = claim.files as f64;
        1.0 - (f + 1.0) / ((n + 2.0) * (f + 2.0))
    };
    let counted = claims.iter().filter(|claim| claim.kind != Kind::Signature);
    counted.map(holds).product()
}

/// A candidate: a description that is possible on the files seen.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Node {
    pub id: usize,
    /// The candidate that it was made from: none for the start.
    pub parent: Option<usize>,
    /// The move that made it, in words for people.
    #[serde(rename = "move")]
    pub words: String,
    /// `start`, or the name of the move.
    pub kind: &'static str,
    /// The code whose list the move was taken from to be verified
    /// ([`worth`]): none for the start.
    pub verified_for: Option<Code>,
    /// The bits that the move was estimated to add under each code: none
    /// for the start.
    pub estimated: Gains,
    /// The value that it was estimated to have before it was verified
    /// ([`estimated_value`]). It is 0 for the start.
    pub estimated_value_bits: f64,
    /// Its score on the files seen, without the list of its fields and
    /// without the files kept out.
    pub score: Value,
    /// When it was verified: the start is 0.
    pub order: usize,
    /// Whether its moves were proposed.
    pub expanded: bool,
    /// What it claims: one entry for each move that is a claim among those
    /// that led to it ([`Proposal::claims`]), the first move first.
    pub claims: Vec<Claim>,
    /// The share of new files that it is expected to read
    /// ([`predicted_read`]): 1 for the start.
    pub predicted_read: f64,
    /// `Gs` and `Gc`: what it gains on the files seen under each of the two
    /// codes, apart. The start gains nothing, and pays its own bits.
    #[serde(flatten)]
    pub gains: Gains,
    /// Its value, which the search orders by and keeps by ([`value`]).
    pub value_bits: f64,
    #[serde(skip)]
    pub library: Library,
    /// The ends of the file where it claims a signature.
    #[serde(skip)]
    pub signed: Signed,
    /// What it determines of its fields: a move that says more of a field
    /// adds what it determines more.
    #[serde(skip)]
    determined: Determined,
    /// Whether it gains more under one of the two codes than the candidate
    /// it was made from.
    #[serde(skip)]
    adds: bool,
}

impl Node {
    /// What it is worth under one code alone: what it gains under it, as it
    /// is expected on files never seen ([`worth::expected`]).
    pub fn under(&self, code: Code) -> f64 {
        worth::expected(self.predicted_read, self.gains.under(code))
    }
}

/// The candidates that are named: the best by the value, and the best under
/// each of the two codes alone. Of two that are worth the same, the one that
/// was verified first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Best {
    /// The one of the greatest value: `predicted_read * (Gc + Gs) / 2`.
    pub value: usize,
    /// The one of the greatest `predicted_read * Gs`.
    pub structure: usize,
    /// The one of the greatest `predicted_read * Gc`.
    pub compression: usize,
}

/// A candidate that is kept: of the greatest value, named, or of the front.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Kept {
    pub id: usize,
    /// The description in indented lines, for people, with what the views
    /// of its leaves of plain bytes all show in the files seen
    /// ([`outline_with`]).
    pub outline: String,
    /// What the views of each of its leaves of plain bytes all show in the
    /// files seen, and that it does not claim: the leaves that show nothing
    /// are not here.
    pub always: Vec<Always>,
    /// What it claims, as [`Node::claims`].
    pub claims: Vec<Claim>,
    /// The share of new files that it is expected to read, as
    /// [`Node::predicted_read`].
    pub predicted_read: f64,
    /// What it gains under each code, as [`Node::gains`].
    #[serde(flatten)]
    pub gains: Gains,
    /// Its value, as [`Node::value_bits`].
    pub value_bits: f64,
    /// What it determines of a file kept out, in bits, over those that it
    /// reads: none when it reads none.
    pub held_determined_bits_a_file: Option<f64>,
    /// Its whole score, with the files kept out.
    pub score: Score,
    /// What paid the bytes of the first file seen: `[start, end, path,
    /// what, bits]` for each leaf, in the order of the walk, then for each
    /// run of bytes that no leaf paid.
    pub spans: Vec<(u64, u64, String, String, f64)>,
}

/// The bounds of a search, and how many times each was reached.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Bounds {
    /// The most candidates verified, and of one candidate.
    pub budget: usize,
    pub each: usize,
    pub seconds: u64,
    /// The bounds of the moves, each by its name ([`moves::bounds`]).
    #[serde(flatten)]
    pub moves: BTreeMap<&'static str, usize>,
    /// How many times each was reached, by the name of its count.
    pub reached: Reached,
    /// The candidates of the front that are not kept, when more than
    /// [`KEPT_MOST`] would be.
    pub front_not_kept: usize,
}

/// The score of a description on files.
type Scores<'a> = dyn Fn(&Library, &Files) -> Result<Score, NoScore> + 'a;
/// What pays the bytes of one file under a description.
type Leaves<'a> = dyn Fn(&Library, &[u8]) -> Result<Vec<Leaf>, NoScore> + 'a;

/// What a search asks of the scorer.
struct By<'a> {
    score: &'a Scores<'a>,
    leaves: &'a Leaves<'a>,
}

/// What the scorer says of a candidate that is kept. Nothing when it is
/// not possible, which is counted, with the reason.
///
/// # Errors
///
/// When the candidate says something that the scorer has no rule for: the
/// search stops, as it does on any other candidate.
fn told<T>(
    said: Result<T, NoScore>,
    why_not: &mut BTreeMap<&'static str, u64>,
) -> Result<Option<T>, NoScore> {
    match said {
        Ok(said) => Ok(Some(said)),
        Err(NoScore::Impossible(why)) => {
            *why_not.entry(reason(&why.why)).or_default() += 1;
            Ok(None)
        }
        Err(why @ NoScore::Unscored(_)) => Err(why),
    }
}

/// What a search found.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub stopped: Stopped,
    pub ledger: Ledger,
    /// The score of the null, with the files kept out.
    pub null: Score,
    /// The candidates, in the order they were verified.
    pub nodes: Vec<Node>,
    /// The candidates that are named.
    pub best: Best,
    /// The candidates that no other is at least as good as on `Gs`, on `Gc`
    /// and on `predicted_read`, and better on one.
    pub front: Vec<usize>,
    pub kept: Vec<Kept>,
    pub bounds: Bounds,
}

/// The score without the list of its fields and without the files kept out.
fn slim(score: &Score) -> Value {
    let mut value = serde_json::to_value(score).unwrap_or(Value::Null);
    if let Some(all) = value.as_object_mut() {
        all.remove("fields");
        all.remove("held");
    }
    value
}

impl Ledger {
    /// Counts what the engines made of the leaves of a candidate: what
    /// they proposed, withheld, and drafted that the shapes refused.
    fn propose(&mut self, proposed: &Proposed) {
        for (kind, count) in &proposed.drafted {
            self.proposed += count;
            self.by_move.entry(kind.name()).or_default().proposed += count;
        }
        for (kind, count) in &proposed.withheld {
            self.withheld += count;
            self.by_move.entry(kind.name()).or_default().withheld += count;
        }
        for (kind, count) in &proposed.refused {
            self.refused += count;
            self.by_move.entry(kind.name()).or_default().refused += count;
        }
    }
}

/// The reason a candidate is not possible, as a word.
fn reason(why: &Why) -> &'static str {
    match why {
        Why::NoParser(_) => "no parser",
        Why::NotRead { .. } => "not read",
        Why::GaveUp(_) => "the engine gave up",
        Why::Short { .. } => "reads less than the file",
        Why::NotMade(_) => "not made again",
        Why::OtherBytes => "made again with other bytes",
    }
}

/// The candidates that no other is at least as good as on the three
/// criteria, and better on one: what they gain under each of the two codes,
/// and the share of new files that they are expected to read.
fn front(nodes: &[Node]) -> Vec<usize> {
    let of = |node: &Node| {
        let Gains {
            structure,
            compression,
        } = node.gains;
        [structure, compression, node.predicted_read]
    };
    let beaten = |node: &Node| {
        let node = of(node);
        nodes.iter().map(of).any(|other| {
            let mut both = other.iter().zip(&node);
            both.all(|(other, one)| other >= one) && other != node
        })
    };
    let front = nodes.iter().filter(|node| !beaten(node));
    front.map(|node| node.id).collect()
}

/// The order of the candidates by what they are worth: the greatest first,
/// and of two that are worth the same, the one that was verified first.
fn by(worth: impl Fn(&Node) -> f64) -> impl Fn(&&Node, &&Node) -> std::cmp::Ordering {
    move |one, other| {
        let by_worth = worth(other).total_cmp(&worth(one));
        by_worth.then(one.id.cmp(&other.id))
    }
}

/// The candidates that are named: there is one at least, the start.
fn best(nodes: &[Node]) -> Best {
    let first = |worth: &dyn Fn(&Node) -> f64| {
        let first = nodes.iter().min_by(by(worth));
        first.map_or(0, |node| node.id)
    };
    Best {
        value: first(&|node| node.value_bits),
        structure: first(&|node| node.under(Code::Structure)),
        compression: first(&|node| node.under(Code::Compression)),
    }
}

/// The candidate that is expanded next: of those that were not expanded and
/// that gain more under one of the two codes than the one they were made
/// from, the one of the greatest value.
fn next(nodes: &[Node]) -> Option<usize> {
    let open = nodes.iter().filter(|node| node.adds && !node.expanded);
    open.min_by(by(|node| node.value_bits)).map(|node| node.id)
}

/// The candidates that are kept: those of the greatest value, the greatest
/// first, then those that are named and are not among them, then candidates
/// of the front. When the front has more than can be kept, those that are
/// kept are taken at even steps along it, from the description that takes
/// the fewest bits to the one that takes the most.
fn kept(nodes: &[Node], best: Best, front: &[usize]) -> Vec<usize> {
    let mut by_value: Vec<&Node> = nodes.iter().collect();
    by_value.sort_by(by(|node| node.value_bits));
    let by_value = by_value.iter().take(KEPT_BEST).map(|node| node.id);
    let mut kept: Vec<usize> = by_value.collect();
    for named in [best.value, best.structure, best.compression] {
        if !kept.contains(&named) {
            kept.push(named);
        }
    }
    let described = |id: &usize| nodes[*id].score["description_bits"].as_f64();
    let mut along: Vec<usize> = front
        .iter()
        .copied()
        .filter(|id| !kept.contains(id))
        .collect();
    along.sort_by(|one, other| {
        let by_bits = described(one).partial_cmp(&described(other));
        by_bits
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(one.cmp(other))
    });
    let room = KEPT_MOST.saturating_sub(kept.len());
    match along.len() <= room {
        true => kept.extend(along),
        // The first, the last, and those at even steps between them.
        false => {
            let steps = (room - 1).max(1);
            kept.extend((0..room).map(|step| along[step * (along.len() - 1) / steps]));
        }
    }
    kept
}

/// Where a search starts: the null, with the names that a search gives.
pub fn start() -> Library {
    shape::start()
}

/// Why a search found nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// The start has no score on the files, as no engine reads them, or a
    /// description says something that the scorer has no rule for.
    NoScore(NoScore),
    /// A description says something that the search has no rule for: an
    /// expression, or what holds one, that the names of the fields are not
    /// followed through. The search stops there: it does not go on with a
    /// description that it may have written wrong.
    NoRule(NoRule),
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failed::NoScore(why) => write!(f, "{why}"),
            Failed::NoRule(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for Failed {}

impl From<NoScore> for Failed {
    fn from(why: NoScore) -> Failed {
        Failed::NoScore(why)
    }
}

impl From<NoRule> for Failed {
    fn from(why: NoRule) -> Failed {
        Failed::NoRule(why)
    }
}

/// The leaves of a candidate that is taken to be expanded, told what it
/// determines of them. Nothing when it has none on these files, which the
/// ledger counts, with the reason: the description gives no parser, or a
/// file is not read.
///
/// # Errors
///
/// When the candidate says something that the search has no rule for.
fn to_expand<'f>(
    library: &Library,
    determined: &Determined,
    seen: &[&'f [u8]],
    threads: NonZero<usize>,
    ledger: &mut Ledger,
) -> Result<Option<Vec<views::Leaf<'f>>>, NoRule> {
    let mut leaves = found(
        views::fields(library, seen, threads),
        &mut ledger.why_not_expanded,
    )?;
    views::tell(leaves.as_deref_mut().unwrap_or_default(), determined);
    ledger.not_expanded += u64::from(leaves.is_none());
    let at_two = leaves.iter().flatten().filter(|leaf| leaf.two_places);
    ledger.bits_at_two_places += at_two.count() as u64;
    Ok(leaves)
}

/// The leaves of a candidate that is kept, to tell what the files seen
/// show of each. None when they are not found again, which the ledger
/// counts, with the reason: nothing is told then of what the files show.
///
/// # Errors
///
/// When the candidate says something that the search has no rule for.
fn to_tell<'f>(
    library: &Library,
    seen: &[&'f [u8]],
    threads: NonZero<usize>,
    ledger: &mut Ledger,
) -> Result<Vec<views::Leaf<'f>>, NoRule> {
    let leaves = found(
        views::leaves(library, seen, threads),
        &mut ledger.kept_not_told,
    )?;
    Ok(leaves.unwrap_or_default())
}

/// The leaves of a candidate, when they are found. When they are not, the
/// reason is counted: the description gives no parser, a file is not read,
/// or the engine gave up on one.
///
/// # Errors
///
/// When the candidate says something that the search has no rule for.
fn found<T>(
    leaves: Result<T, NoLeaves>,
    why_not: &mut BTreeMap<&'static str, u64>,
) -> Result<Option<T>, NoRule> {
    let reason = match leaves {
        Ok(leaves) => return Ok(Some(leaves)),
        Err(NoLeaves::NoRule(why)) => return Err(why),
        Err(NoLeaves::NoParser(_)) => "no parser",
        Err(NoLeaves::NotRead(_)) => "not read",
        Err(NoLeaves::GaveUp(..)) => "the engine gave up",
    };
    *why_not.entry(reason).or_default() += 1;
    Ok(None)
}

/// Searches descriptions of the files seen. The files kept out are tried on
/// the candidates that are kept, and on the null, and on nothing else.
///
/// # Errors
///
/// When the null has no score on the files: no engine reads them. When a
/// candidate says something that the scorer has no rule for
/// ([`NoScore::Unscored`]), or that the search has none for ([`NoRule`]): it
/// is not counted as impossible and it is not left out. The search stops
/// there, and returns what has no rule.
pub fn search(seen: &[&[u8]], held: &[&[u8]], limits: &Limits) -> Result<Found, Failed> {
    search_from(start(), seen, held, limits)
}

/// [`search`], from another start: a description that is possible on the
/// files seen, named as a search names.
fn search_from(
    start: Library,
    seen: &[&[u8]],
    held: &[&[u8]],
    limits: &Limits,
) -> Result<Found, Failed> {
    let threads = limits.threads;
    let by = By {
        score: &|library, files| trame_score::score_on(library, files, threads),
        leaves: &trame_score::leaves,
    };
    search_by(start, seen, held, limits, &by)
}

/// [`search_from`], with what stands for the scorer.
fn search_by(
    start: Library,
    seen: &[&[u8]],
    held: &[&[u8]],
    limits: &Limits,
    by: &By,
) -> Result<Found, Failed> {
    let begun = Instant::now();
    let threads = limits.threads;
    let files = Files { seen, held: &[] };
    let score = |library: &Library| (by.score)(library, &files);
    let null = score(&start)?;
    let sums = views::Sums::of(seen);
    let mut known = HashSet::from([start.hash()]);
    let predicted = predicted_read(&[], seen.len());
    let [mut turn, _] = Code::ALL;
    let mut nodes = vec![Node {
        id: 0,
        parent: None,
        words: "one field of bytes to the end of the file".into(),
        kind: "start",
        verified_for: None,
        estimated: Gains::default(),
        estimated_value_bits: 0.0,
        gains: Gains::of(&null),
        value_bits: value(predicted, Gains::of(&null)),
        determined: views::determined(&null),
        score: slim(&null),
        order: 0,
        expanded: false,
        claims: Vec::new(),
        predicted_read: predicted,
        library: start.clone(),
        signed: Signed::default(),
        adds: true,
    }];
    let mut ledger = Ledger::default();
    let bounds = moves::bounds();
    let mut reached = Reached::none(&bounds);
    let spent = |ledger: &Ledger| match () {
        () if ledger.verified as usize >= limits.budget => Some(Stopped::Budget),
        () if begun.elapsed() >= limits.time => Some(Stopped::Time),
        () => None,
    };
    let stopped = 'search: loop {
        let Some(next) = next(&nodes) else {
            break Stopped::NothingLeft;
        };
        if let Some(stopped) = spent(&ledger) {
            break stopped;
        }
        nodes[next].expanded = true;
        ledger.expanded += 1;
        let library = nodes[next].library.clone();
        let determined = &nodes[next].determined;
        let Some(leaves) = to_expand(&library, determined, seen, threads, &mut ledger)? else {
            continue;
        };
        let proposed = moves::proposals(&library, &leaves, &sums, threads)?;
        reached.add(&proposed.reached);
        ledger.propose(&proposed);
        let mut verified = 0;
        let all = proposed.moves.len();
        let (shared, gains) = (nodes[next].predicted_read, nodes[next].gains);
        let mut lists = Lists::of(proposed.moves, shared, gains, seen.len());
        ledger.no_gain += (all - lists.len()) as u64;
        // Each code has its turn, which a move that is verified takes. The
        // turn goes from one candidate to the next, so that each code has
        // its half when an odd number of moves of each are verified.
        while let Some((code, proposal)) = lists.next(turn) {
            let hash = proposal.library.hash();
            if known.contains(&hash) {
                ledger.seen_before += 1;
                continue;
            }
            if verified == limits.each {
                ledger.beyond_the_best += 1;
                continue;
            }
            if let Some(stopped) = spent(&ledger) {
                ledger.at_the_stop += 1 + lists.len() as u64;
                break 'search stopped;
            }
            known.insert(hash);
            verified += 1;
            turn = turn.other();
            ledger.verified += 1;
            *ledger.verified_for.entry(code).or_default() += 1;
            let estimated = estimated_value(shared, gains, &proposal, seen.len());
            let tried = ledger.by_move.entry(proposal.kind.name()).or_default();
            tried.verified += 1;
            match score(&proposal.library) {
                Ok(score) => {
                    tried.possible += 1;
                    ledger.possible += 1;
                    let of = Gains::of(&score);
                    let mut claims = nodes[next].claims.clone();
                    if let Some(kind) = proposal.claims {
                        claims.push(Claim {
                            kind,
                            words: proposal.words.clone(),
                            files: proposal.files,
                        });
                    }
                    let mut signed = nodes[next].signed;
                    signed.start |= proposal.signed.start;
                    signed.end |= proposal.signed.end;
                    let predicted = predicted_read(&claims, seen.len());
                    nodes.push(Node {
                        id: nodes.len(),
                        parent: Some(next),
                        words: proposal.words,
                        kind: proposal.kind.name(),
                        verified_for: Some(code),
                        estimated: proposal.adds,
                        estimated_value_bits: estimated,
                        determined: views::determined(&score),
                        score: slim(&score),
                        order: ledger.verified as usize,
                        expanded: false,
                        predicted_read: predicted,
                        gains: of,
                        value_bits: value(predicted, of),
                        claims,
                        adds: Code::ALL
                            .iter()
                            .any(|code| of.under(*code) > gains.under(*code)),
                        signed,
                        library: proposal.library,
                    });
                }
                Err(NoScore::Impossible(why)) => {
                    tried.impossible += 1;
                    ledger.impossible += 1;
                    *ledger.why_impossible.entry(reason(&why.why)).or_default() += 1;
                }
                Err(why @ NoScore::Unscored(_)) => return Err(why.into()),
            }
        }
    };
    let front = front(&nodes);
    let best = best(&nodes);
    let kept = kept(&nodes, best, &front);
    let front_not_kept = front.iter().filter(|id| !kept.contains(id)).count();
    let files = Files { seen, held };
    let whole = |library: &Library| (by.score)(library, &files);
    let mut keep = |id: &usize| -> Result<Option<Kept>, Failed> {
        let library = &nodes[*id].library;
        let Some(score) = told(whole(library), &mut ledger.kept_not_scored)? else {
            return Ok(None);
        };
        let leaves = to_tell(library, seen, threads, &mut ledger)?;
        let always = always::always(&leaves, &mut reached);
        // With no file seen, nothing was paid.
        let paid = seen.first().map(|first| (by.leaves)(library, first));
        let paid = told(paid.unwrap_or(Ok(Vec::new())), &mut ledger.kept_no_spans)?;
        let span = |leaf: Leaf| (leaf.start, leaf.end, leaf.path, leaf.what, leaf.bits);
        Ok(Some(Kept {
            id: *id,
            outline: outline_with(library, &always, nodes[*id].signed),
            always,
            claims: nodes[*id].claims.clone(),
            predicted_read: nodes[*id].predicted_read,
            gains: nodes[*id].gains,
            value_bits: nodes[*id].value_bits,
            held_determined_bits_a_file: match score.held.possible {
                0 => None,
                read => Some(score.held.structure.determined_bits / read as f64),
            },
            score,
            spans: paid.unwrap_or_default().into_iter().map(span).collect(),
        }))
    };
    let kept: Result<Vec<Option<Kept>>, Failed> = kept.iter().map(&mut keep).collect();
    let kept = kept?.into_iter().flatten().collect();
    Ok(Found {
        stopped,
        null: whole(&start)?,
        kept,
        best,
        front,
        bounds: Bounds {
            budget: limits.budget,
            each: limits.each,
            seconds: limits.time.as_secs(),
            moves: bounds
                .iter()
                .map(|bound| (bound.name, bound.most))
                .collect(),
            reached,
            front_not_kept,
        },
        ledger,
        nodes,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A candidate that gains these bits under the two codes, the structure
    /// first, is expected to read this share of the new files, and whose
    /// description takes ten times its number in bits.
    fn node(id: usize, structure: f64, compression: f64, predicted_read: f64) -> Node {
        let gains = Gains {
            structure,
            compression,
        };
        Node {
            id,
            parent: None,
            words: String::new(),
            kind: "start",
            verified_for: None,
            estimated: Gains::default(),
            estimated_value_bits: 0.0,
            score: json!({"description_bits": 10.0 * id as f64}),
            determined: Determined::new(),
            order: id,
            expanded: false,
            claims: Vec::new(),
            predicted_read,
            gains,
            value_bits: value(predicted_read, gains),
            library: Library::default(),
            signed: Signed::default(),
            adds: true,
        }
    }

    #[test]
    fn a_candidate_that_says_something_without_a_rule_stops_the_search() {
        use trame_core::expr::Expr;
        use trame_core::model::Valid;

        // Files that all start with the same bytes: the search proposes a
        // constant there.
        let files: Vec<Vec<u8>> = (0..8u8)
            .map(|at| [b"MARK", &[at, at + 1][..]].concat())
            .collect();
        let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        let limits = Limits {
            budget: 20,
            threads: NonZero::new(1).unwrap(),
            ..Limits::default()
        };
        let found = search(&seen, &[], &limits).expect("every candidate has a rule");
        assert!(found.ledger.verified > 0);
        // The same search, where every candidate also says of its first
        // field something that the scorer has no rule for.
        let start = start();
        let unruled = |library: &Library, files: &Files| {
            let mut library = library.clone();
            if library != start {
                library.roots[0].seq[0].valid = Some(Valid {
                    expr: Some(Expr::Bool(true)),
                    ..Valid::default()
                });
            }
            trame_score::score_on(&library, files, limits.threads)
        };
        let by = By {
            score: &unruled,
            leaves: &trame_score::leaves,
        };
        let why = search_by(start.clone(), &seen, &[], &limits, &by).expect_err("no rule");
        // It is the error of the scorer, and no candidate that is not
        // possible.
        let Failed::NoScore(NoScore::Unscored(why)) = why else {
            panic!("{why}");
        };
        assert_eq!(why.construct, "`valid/expr`");
        assert!(why.at.starts_with("null/"), "{why}");
    }

    #[test]
    fn a_candidate_that_is_kept_and_has_no_score_is_counted_or_stops_the_search() {
        use trame_score::{Impossible, Unscored};
        // Files that all start with the same bytes: the null and one
        // candidate more, the constant, are kept.
        let files: Vec<Vec<u8>> = (0..8u8)
            .map(|at| [b"MARK", &[at, at + 1][..]].concat())
            .collect();
        let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        let limits = Limits {
            budget: 1,
            threads: NonZero::new(1).unwrap(),
            ..Limits::default()
        };
        let start = start();
        let score_on = |library: &Library, files: &Files| {
            trame_score::score_on(library, files, limits.threads)
        };
        let search = |by: &By| search_by(start.clone(), &seen, &seen[..1], &limits, by);
        let found = search(&By {
            score: &score_on,
            leaves: &trame_score::leaves,
        });
        let found = found.expect("every candidate has a rule");
        assert_eq!(found.kept.len(), 2);
        assert!(found.kept.iter().all(|kept| !kept.spans.is_empty()));
        assert!(found.ledger.kept_not_scored.is_empty());
        assert!(found.ledger.kept_no_spans.is_empty());
        // The scorer has a score for the candidate when it is verified, and
        // none for it with the files kept out: it is not kept, and that is
        // told.
        let impossible = || {
            let why = Impossible {
                file: Some(0),
                why: Why::OtherBytes,
            };
            NoScore::Impossible(why)
        };
        let unscored = || {
            let why = Unscored {
                construct: "a thing".into(),
                at: "null/f0".into(),
            };
            NoScore::Unscored(why)
        };
        let of_kept = |library: &Library, files: &Files, why: &dyn Fn() -> NoScore| match files
            .held
            .is_empty()
            || *library == start
        {
            true => score_on(library, files),
            false => Err(why()),
        };
        let found = search(&By {
            score: &|library, files| of_kept(library, files, &impossible),
            leaves: &trame_score::leaves,
        });
        let found = found.expect("the search goes to its end");
        let kept: Vec<usize> = found.kept.iter().map(|kept| kept.id).collect();
        assert_eq!((found.nodes.len(), kept), (2, vec![0]));
        let why = BTreeMap::from([("made again with other bytes", 1)]);
        assert_eq!(found.ledger.kept_not_scored, why);
        assert!(found.ledger.kept_no_spans.is_empty());
        // The same when what pays the first file is not told: the
        // candidate is kept, without its spans.
        let of_file =
            |library: &Library, file: &[u8], why: &dyn Fn() -> NoScore| match *library == start {
                true => trame_score::leaves(library, file),
                false => Err(why()),
            };
        let found = search(&By {
            score: &score_on,
            leaves: &|library, file| of_file(library, file, &impossible),
        });
        let found = found.expect("the search goes to its end");
        let spans: Vec<(usize, bool)> = found
            .kept
            .iter()
            .map(|kept| (kept.id, kept.spans.is_empty()))
            .collect();
        assert_eq!(spans, [(1, true), (0, false)]);
        assert_eq!(found.ledger.kept_no_spans, why);
        assert!(found.ledger.kept_not_scored.is_empty());
        // What has no rule is no candidate less: the search stops there.
        let failed = Failed::NoScore(unscored());
        let found = search(&By {
            score: &|library, files| of_kept(library, files, &unscored),
            leaves: &trame_score::leaves,
        });
        assert_eq!(found.expect_err("no rule"), failed);
        let found = search(&By {
            score: &score_on,
            leaves: &|library, file| of_file(library, file, &unscored),
        });
        assert_eq!(found.expect_err("no rule"), failed);
    }

    #[test]
    fn the_candidate_of_the_greatest_value_is_expanded_next() {
        // The first gains 1000 bits under each code and is expected to read
        // 9 new files in 10: 900. The second is worth 950 by the two codes
        // together, and claims nothing. The third is worth 940.
        let mut nodes = vec![
            node(0, 1000.0, 1000.0, 0.9),
            node(1, 1300.0, 600.0, 1.0),
            node(2, 0.0, 1880.0, 1.0),
            node(3, 600.0, 1300.0, 1.0),
        ];
        assert_eq!(next(&nodes), Some(1));
        // Then the one of the same value that was verified after it, then
        // the third, and last the one of the least value.
        nodes[1].expanded = true;
        assert_eq!(next(&nodes), Some(3));
        nodes[3].expanded = true;
        assert_eq!(next(&nodes), Some(2));
        nodes[2].expanded = true;
        assert_eq!(next(&nodes), Some(0));
        // One that gains no more than the candidate it was made from, under
        // either code, is not expanded.
        nodes[0].adds = false;
        assert_eq!(next(&nodes), None);
    }

    #[test]
    fn three_candidates_are_named_by_the_value_and_by_each_code() {
        // Under the structure alone the second is the best, but for what it
        // risks: 0.5 * 900 is less than the 500 of the third. Under the
        // compression alone it is the first, and by the two together the
        // fourth.
        let nodes = [
            node(0, -200.0, 1000.0, 1.0),
            node(1, 900.0, 0.0, 0.5),
            node(2, 500.0, 0.0, 1.0),
            node(3, 400.0, 900.0, 1.0),
        ];
        let named = Best {
            value: 3,
            structure: 2,
            compression: 0,
        };
        assert_eq!(best(&nodes), named);
        // They may be the same one: of those that are worth the same, the
        // first.
        let same = Best {
            value: 0,
            structure: 0,
            compression: 0,
        };
        let nodes = [0, 1].map(|id| node(id, 10.0, 10.0, 1.0));
        assert_eq!(best(&nodes), same);
        assert_eq!(best(&nodes[..1]), same);
    }

    #[test]
    fn what_is_kept_first_is_of_the_greatest_value_then_what_is_named() {
        // Twelve candidates, each worth more than the one before, but for
        // the last two, which claim much: they are of the least value. One
        // has the most structure, the other the most compression.
        let line = |id: usize| match id {
            10 => node(id, 5000.0, -4000.0, 0.1),
            11 => node(id, -4000.0, 5000.0, 0.1),
            id => node(id, 200.0 + 10.0 * id as f64, 200.0 + 10.0 * id as f64, 1.0),
        };
        let nodes: Vec<Node> = (0..12).map(line).collect();
        let named = best(&nodes);
        assert_eq!(
            (named.value, named.structure, named.compression),
            (9, 10, 11)
        );
        // Eight by the value, then the two others that are named.
        assert_eq!(kept(&nodes, named, &[]), [9, 8, 7, 6, 5, 4, 3, 2, 10, 11]);
        // One that is among the eight is there once.
        let named = Best {
            value: 9,
            structure: 9,
            compression: 5,
        };
        assert_eq!(kept(&nodes, named, &[]), [9, 8, 7, 6, 5, 4, 3, 2]);
        assert_eq!(KEPT_BEST, 8);
    }

    #[test]
    fn the_share_of_new_files_read_is_the_product_over_the_claims() {
        let claim = |kind: Kind, files: usize| Claim {
            kind,
            words: String::new(),
            files,
        };
        // No claim: every new file is read.
        assert_eq!(predicted_read(&[], 4), 1.0);
        // Four files seen, all with the place of the claim: a new file has
        // it with 5 chances in 6, and breaks it then with 1 in 6.
        // 1 - 5 / (6 * 6) = 31 / 36.
        let all = [claim(Kind::Prefix, 4)];
        assert!((predicted_read(&all, 4) - 31.0 / 36.0).abs() < 1e-12);
        // Two of the four have the place: 3 chances in 6, then 1 in 4.
        // 1 - 3 / (6 * 4) = 7 / 8, and with the first, 31 / 36 * 7 / 8 =
        // 217 / 288.
        let both = [claim(Kind::Prefix, 4), claim(Kind::Chain, 2)];
        assert!((predicted_read(&both, 4) - 217.0 / 288.0).abs() < 1e-12);
        // A place that no file had: 1 chance in 6, then 1 in 2.
        // 1 - 1 / (6 * 2) = 11 / 12.
        let none = [claim(Kind::Suffix, 0)];
        assert!((predicted_read(&none, 4) - 11.0 / 12.0).abs() < 1e-12);
        // Two hundred files seen, all with the place: 1 - 201 / (202 * 202)
        // = 40603 / 40804, about 0.99507.
        let many = [claim(Kind::Chain, 200)];
        assert!((predicted_read(&many, 200) - 40603.0 / 40804.0).abs() < 1e-12);
    }

    #[test]
    fn the_front_is_over_what_is_gained_under_each_code_and_the_share_of_new_files() {
        // None of the first three is as good as another on the three: each
        // is the best on one.
        let mut nodes = vec![
            node(0, 100.0, 10.0, 0.9),
            node(1, 10.0, 100.0, 0.9),
            node(2, 10.0, 10.0, 1.0),
        ];
        assert_eq!(front(&nodes), [0, 1, 2]);
        // One that the first is as good as on the three, and better on one,
        // whichever the one.
        for (structure, compression, share) in
            [(99.0, 10.0, 0.9), (100.0, 9.0, 0.9), (100.0, 10.0, 0.8)]
        {
            nodes.truncate(3);
            nodes.push(node(3, structure, compression, share));
            assert_eq!(
                front(&nodes),
                [0, 1, 2],
                "{structure} {compression} {share}"
            );
        }
        // Two that are as good as each other are both of it.
        nodes.truncate(3);
        nodes.push(node(3, 100.0, 10.0, 0.9));
        assert_eq!(front(&nodes), [0, 1, 2, 3]);
        // One that is better than all on the three is alone there.
        nodes.push(node(4, 101.0, 101.0, 1.0));
        assert_eq!(front(&nodes), [4]);
    }

    #[test]
    fn what_is_kept_of_a_long_front_is_at_even_steps_along_it() {
        // Each candidate has more in its description than the one before,
        // gains more by its structure and less by its compression, and is
        // worth more by the two together.
        let line = |id: usize| node(id, 50.0 * id as f64, -20.0 * id as f64, 1.0);
        let nodes: Vec<Node> = (0..20).map(line).collect();
        let front = front(&nodes);
        assert_eq!(front.len(), 20);
        let named = best(&nodes);
        assert_eq!((named.structure, named.compression), (19, 0));
        // The eight of the greatest value, then the best by the
        // compression, then seven of the eleven others: the first, the
        // last, and five between them.
        let expected = [19, 18, 17, 16, 15, 14, 13, 12, 0, 1, 2, 4, 6, 7, 9, 11];
        assert_eq!(kept(&nodes, named, &front), expected);
        assert_eq!(expected.len(), KEPT_MOST);
        // A front that is short is kept whole.
        let short = [9, 8, 7, 6, 5, 4, 3, 2, 0, 1];
        let named = best(&nodes[..10]);
        assert_eq!(kept(&nodes[..10], named, &front[..10]), short);
    }

    /// Files of one byte that counts, so many bytes, then others.
    fn counted() -> Vec<Vec<u8>> {
        let file = |seed: u8| {
            let count = 2 + seed % 3;
            let mut file = vec![count];
            file.extend((0..count + 6).map(|at| at.wrapping_mul(37) ^ seed.wrapping_mul(11)));
            file
        };
        (0..4).map(file).collect()
    }

    /// A description that reads these files, with a size that a search has
    /// no rule for: a field of the first type, named from it.
    fn no_rule_for() -> (Library, NoRule) {
        use trame_core::expr::parse;
        use trame_core::prim::Prim;
        let one = Prim::from_name("u1").unwrap();
        let seq = vec![
            shape::number(one),
            shape::worked(parse("_root.f0").unwrap()),
            shape::to_end(),
        ];
        let seq = seq.into_iter().enumerate();
        let seq = seq.map(|(place, attr)| shape::named(&format!("f{place}"), attr));
        let parts = shape::Parts {
            seq: seq.collect(),
            types: Vec::new(),
        };
        let no_rule = NoRule {
            what: "a member of what is no stream in an expression",
            at: "null/f1".into(),
        };
        (Library::alone(shape::ty("null", parts)), no_rule)
    }

    #[test]
    fn a_search_stops_on_what_it_has_no_rule_for() {
        let files = counted();
        let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        let (start, no_rule) = no_rule_for();
        // The scorer reads the files with it: the search is what stops.
        let one = NonZero::new(1).unwrap();
        let files = Files {
            seen: &seen,
            held: &[],
        };
        let score = trame_score::score_on(&start, &files, one);
        assert!(score.is_ok(), "{score:?}");
        let limits = Limits {
            budget: 4,
            threads: one,
            ..Limits::default()
        };
        let failed = search_from(start.clone(), &seen, &[], &limits).unwrap_err();
        assert_eq!(failed, Failed::NoRule(no_rule.clone()));
        // It stops when it takes the candidate to expand it, and counts
        // it nowhere.
        let mut ledger = Ledger::default();
        let leaves = to_expand(&start, &Determined::new(), &seen, one, &mut ledger);
        assert_eq!(leaves.err(), Some(no_rule.clone()));
        assert_eq!(ledger.not_expanded, 0);
        assert_eq!(
            failed.to_string(),
            "the search has no rule for a member of what is no stream in an expression, \
             in null/f1"
        );
        // A search that expands nothing tells the candidates that it keeps:
        // it stops there as well.
        let limits = Limits {
            budget: 0,
            ..limits
        };
        let failed = search_from(start, &seen, &[], &limits).unwrap_err();
        assert_eq!(failed, Failed::NoRule(no_rule));
        // The start of a search has nothing without a rule.
        assert!(search(&seen, &[], &limits).is_ok());
    }

    #[test]
    fn a_search_whose_start_has_no_score_says_why() {
        let files = counted();
        let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        // A start that reads none of the files: a constant that they do
        // not begin with.
        let parts = shape::Parts {
            seq: vec![
                shape::named("f0", shape::constant(b"none")),
                shape::named("f1", shape::to_end()),
            ],
            types: Vec::new(),
        };
        let start = Library::alone(shape::ty("null", parts));
        let limits = Limits::default();
        let failed = search_from(start.clone(), &seen, &[], &limits).unwrap_err();
        let Failed::NoScore(NoScore::Impossible(why)) = &failed else {
            panic!("{failed:?}");
        };
        assert_eq!(why.file, Some(0));
        assert_eq!(failed.to_string(), why.to_string());
        // A candidate that does not read the files has no leaves to
        // expand: it is counted with the reason, and is no error.
        let mut ledger = Ledger::default();
        let leaves = to_expand(
            &start,
            &Determined::new(),
            &seen,
            limits.threads,
            &mut ledger,
        );
        assert_eq!(leaves.map(|leaves| leaves.is_none()), Ok(true));
        assert_eq!(ledger.not_expanded, 1);
        assert_eq!(ledger.why_not_expanded, BTreeMap::from([("not read", 1)]));
        // One that gives no parser: a field read by the value of a field
        // that the description does not have.
        let mut unknown = self::start();
        unknown.roots[0].seq[0].what = trame_core::model::What::Switch(trame_core::model::Switch {
            on: trame_core::expr::Expr::Name("nowhere".into()),
            cases: vec![(None, trame_core::model::What::Bytes)],
        });
        let leaves = to_expand(
            &unknown,
            &Determined::new(),
            &seen,
            limits.threads,
            &mut ledger,
        );
        assert_eq!(leaves.map(|leaves| leaves.is_none()), Ok(true));
        let why = BTreeMap::from([("no parser", 1), ("not read", 1)]);
        assert_eq!((ledger.not_expanded, &ledger.why_not_expanded), (2, &why));
        // One that reads them has its leaves.
        let leaves = to_expand(
            &self::start(),
            &Determined::new(),
            &seen,
            limits.threads,
            &mut ledger,
        );
        let leaves = leaves.unwrap().expect("leaves");
        assert_eq!((leaves.len(), ledger.not_expanded), (1, 2));
        assert_eq!(ledger.why_not_expanded, why);
        // The same for a candidate that is kept: without its leaves
        // nothing is told of what the files show, and that is counted
        // apart, with the reason.
        assert!(ledger.kept_not_told.is_empty());
        let leaves = to_tell(&start, &seen, limits.threads, &mut ledger);
        assert_eq!(leaves.map(|leaves| leaves.len()), Ok(0));
        assert_eq!(ledger.kept_not_told, BTreeMap::from([("not read", 1)]));
        let leaves = to_tell(&unknown, &seen, limits.threads, &mut ledger);
        assert_eq!(leaves.map(|leaves| leaves.len()), Ok(0));
        let leaves = to_tell(&self::start(), &seen, limits.threads, &mut ledger);
        assert_eq!(leaves.map(|leaves| leaves.len()), Ok(1));
        assert_eq!(ledger.kept_not_told, why);
        assert_eq!((ledger.not_expanded, &ledger.why_not_expanded), (2, &why));
        // An engine that gives up is a reason of its own.
        let deep = trame_core::plan::Error::TooDeep;
        let gave_up: Result<(), NoLeaves> = Err(NoLeaves::GaveUp(0, deep));
        let mut counted = BTreeMap::new();
        assert_eq!(super::found(gave_up, &mut counted), Ok(None));
        assert_eq!(counted, BTreeMap::from([("the engine gave up", 1)]));
    }

    #[test]
    fn the_bits_that_no_move_looks_at_are_counted_with_the_candidates_expanded() {
        // Three bits when there is room for two bytes, then five bits: the
        // five are at one place in a file of one byte, at another in one of
        // two.
        let bits = [shape::when_room(shape::bits(3), 2), shape::bits(5)];
        let mut seq: Vec<_> = bits.into_iter().collect();
        seq.push(shape::to_end());
        for (at, attr) in seq.iter_mut().enumerate() {
            attr.id = Some(format!("f{at}"));
        }
        let types = Vec::new();
        let library = Library::alone(shape::ty("null", shape::Parts { seq, types }));
        let one = NonZero::new(1).unwrap();
        let mut ledger = Ledger::default();
        let mut of = |files: &[&[u8]]| {
            let known = Determined::new();
            let leaves = to_expand(&library, &known, files, one, &mut ledger).unwrap();
            (leaves.expect("leaves").len(), ledger.bits_at_two_places)
        };
        assert_eq!(of(&[b"ab", b"cd"]), (3, 0));
        assert_eq!(of(&[b"a", b"cd"]), (3, 1));
        assert_eq!(of(&[b"a", b"cd"]), (3, 2));
    }

    #[test]
    fn the_ledger_counts_what_is_proposed_withheld_and_refused_by_move() {
        let mut ledger = Ledger::default();
        let proposed = Proposed {
            drafted: BTreeMap::from([(Kind::Cut, 5), (Kind::Chain, 2)]),
            withheld: BTreeMap::from([(Kind::Chain, 3)]),
            refused: BTreeMap::from([(Kind::Bits, 1), (Kind::Cut, 4)]),
            ..Proposed::default()
        };
        ledger.propose(&proposed);
        ledger.propose(&proposed);
        let counts = (ledger.proposed, ledger.withheld, ledger.refused);
        assert_eq!(counts, (14, 6, 10));
        let of = |kind: &str| {
            let tried = ledger.by_move[kind];
            (tried.proposed, tried.withheld, tried.refused)
        };
        assert_eq!(of("cut"), (10, 0, 8));
        assert_eq!(of("chain"), (4, 6, 0));
        assert_eq!(of("bits"), (0, 0, 2));
        assert_eq!(ledger.by_move.len(), 3);
        // Nothing else is counted there.
        let others = Ledger {
            proposed: 14,
            withheld: 6,
            refused: 10,
            by_move: ledger.by_move.clone(),
            ..Ledger::default()
        };
        assert_eq!(ledger, others);
    }
}
