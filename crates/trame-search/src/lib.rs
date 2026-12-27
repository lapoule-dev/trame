//! A first search: descriptions that are possible on files, found from the
//! files alone.
//!
//! A **candidate** is a description that is possible on the files seen: it
//! reads each to its last byte and the writer makes the same bytes again.
//! It has a score ([`trame_score`]). The start is the null, one field of
//! bytes to the end of the file.
//!
//! A **move** changes one leaf of plain bytes of a candidate into something
//! that says more ([`moves`]). It is proposed from the bytes that the leaf
//! covers in every file ([`views`]), with an estimate of the bits it would
//! gain in all. The best few are then **verified**: the description is
//! built, read and written back on every file seen, and scored by the
//! scorer. Only a candidate that is possible enters the tree. One that is
//! not is counted in the ledger and dropped: it is never shown.
//!
//! The search is **best-first**. It keeps every candidate verified so far,
//! and expands next the one that was not expanded and whose
//! `data_bits + description_bits` is the least. This sum is the combination
//! of this search, not of the scorer, which sums nothing. Of the moves of a
//! candidate, only those whose estimate gains bits are verified, the best
//! [`Limits::each`] at most. A candidate that turns out to take more bits
//! than the one it was made from stays in the tree, as it is possible, and
//! is not expanded.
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
//! Some candidates are **kept**, [`KEPT_MOST`] at most: the [`KEPT_LEAST`]
//! of the least sum, then candidates of the front, those that no other is
//! at least as good as on both the bits of the data and those of the
//! description. The files kept out are tried on these and on the null, and
//! on nothing else: no move and no choice of the search sees them.
//!
//! Each candidate tells its **claims**: the constants, the chains and the
//! numbers put on a leaf whose size the description does not fix, among
//! the moves that led to it, each with how many of the files seen had the
//! place it speaks of ([`Claim`]). A file never seen that has other bytes
//! where a constant is said, whose records do not walk, or that has fewer
//! bytes than a number where no size was said, is refused. The
//! share of new files that a candidate is expected to read follows from
//! its claims ([`predicted_read`]). It is given with the result and
//! nothing more: the order of the search and what is kept do not use it.
//!
//! Nothing is random: the same files give the same tree, on any number of
//! threads, unless time stops the search.
//!
//! What a search may not exceed is stated, and reaching it is told in what
//! it found ([`Bounds`]): the length of a constant, the records of a walk,
//! the cases of a `switch-on`, the depth of the types, the candidates
//! verified, the time.
//!
//! Nothing here knows a format. A search builds descriptions with the types
//! of the model and has them read by a parser: it reads no description that
//! somebody wrote.

#![forbid(unsafe_code)]

mod chain;
pub mod moves;
mod outline;
mod shape;
pub mod views;

use std::collections::{BTreeMap, HashSet};
use std::num::NonZero;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use trame_cli::batch;
use trame_core::model::Library;
use trame_score::{Files, Impossible, Leaf, Score, Why};

pub use moves::{Kind, Proposal, Proposed, Reached};
pub use outline::outline;
pub use shape::{Place, Reach};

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

/// How many candidates of the front and how many of the least sum are
/// kept, and how many are kept at most.
pub const KEPT_LEAST: usize = 8;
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
}

/// Every candidate that was tried, kept or not.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Ledger {
    pub proposed: u64,
    pub verified: u64,
    pub possible: u64,
    pub impossible: u64,
    /// The moves whose estimate gains bits and that were not verified: the
    /// description they give was verified before, by another way.
    pub seen_before: u64,
    /// The same, for those that are not among the best of their candidate.
    pub beyond_the_best: u64,
    /// The candidates that were expanded.
    pub expanded: u64,
    /// Those of them whose leaves could not be found again: none is
    /// expected, as a candidate reads every file.
    pub not_expanded: u64,
    pub by_move: BTreeMap<&'static str, Tried>,
    /// Why the candidates that are not possible are not, and how many for
    /// each reason.
    pub why_impossible: BTreeMap<&'static str, u64>,
}

/// What a candidate claims of every file, by one of the moves that led to
/// it: bytes that are always the same, records that walk, or the width of a
/// number put on a leaf whose size the description does not fix. A file
/// where this does not hold is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Claim {
    /// The move: a prefix, a suffix, a chain, or a number.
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
pub fn predicted_read(claims: &[Claim], seen: usize) -> f64 {
    let n = seen as f64;
    let holds = |claim: &Claim| {
        let f = claim.files as f64;
        1.0 - (f + 1.0) / ((n + 2.0) * (f + 2.0))
    };
    claims.iter().map(holds).product()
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
    /// The bits that the move was estimated to gain in all.
    pub estimate_bits: f64,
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
    /// ([`predicted_read`]): 1 for the start. It is given with the result
    /// and nothing more: it changes neither the order of the search nor
    /// what is kept.
    pub predicted_read: f64,
    #[serde(skip)]
    pub library: Library,
    /// `data_bits + description_bits`: what the search orders by.
    #[serde(skip)]
    pub sum: f64,
    /// Whether it takes fewer bits than the candidate it was made from.
    #[serde(skip)]
    gains: bool,
}

/// A candidate that is kept: of the front, or of the least sum.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Kept {
    pub id: usize,
    /// The description in indented lines, for people.
    pub outline: String,
    /// What it claims, as [`Node::claims`].
    pub claims: Vec<Claim>,
    /// The share of new files that it is expected to read, as
    /// [`Node::predicted_read`]: what is kept does not depend on it.
    pub predicted_read: f64,
    /// Its whole score, with the files kept out.
    pub score: Score,
    /// What paid the bytes of the first file seen: `[start, end, path,
    /// what, bits]` for each leaf, in the order of the walk, then for each
    /// run of bytes that no leaf paid.
    pub spans: Vec<(u64, u64, String, String, f64)>,
}

/// The bounds of a search, and how many times each was reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Bounds {
    /// The most candidates verified, and of one candidate.
    pub budget: usize,
    pub each: usize,
    pub seconds: u64,
    pub max_constant: usize,
    pub max_records: usize,
    pub max_cases: usize,
    pub max_depth: usize,
    pub reached: Reached,
    /// The candidates of the front that are not kept, when more than
    /// [`KEPT_MOST`] would be.
    pub front_not_kept: usize,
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
    /// The candidates that no other is at least as good as on both
    /// `data_bits` and `description_bits`.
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

/// The candidates that no other is at least as good as on both criteria.
fn front(nodes: &[Node]) -> Vec<usize> {
    let of = |node: &Node| {
        let bits = |name: &str| node.score[name].as_f64().unwrap_or(f64::INFINITY);
        (bits("data_bits"), bits("description_bits"))
    };
    let beaten = |node: &Node| {
        let (data, described) = of(node);
        nodes.iter().any(|other| {
            let (other_data, other_described) = of(other);
            let no_worse = other_data <= data && other_described <= described;
            no_worse && (other_data < data || other_described < described)
        })
    };
    let front = nodes.iter().filter(|node| !beaten(node));
    front.map(|node| node.id).collect()
}

/// The candidates that are kept: those of the least sum, the least first,
/// then candidates of the front. When the front has more than can be kept,
/// those that are kept are taken at even steps along it, from the
/// description that takes the fewest bits to the one that takes the most.
fn kept(nodes: &[Node], front: &[usize]) -> Vec<usize> {
    let mut least: Vec<&Node> = nodes.iter().collect();
    least.sort_by(|one, other| one.sum.total_cmp(&other.sum).then(one.id.cmp(&other.id)));
    let mut kept: Vec<usize> = least.iter().take(KEPT_LEAST).map(|node| node.id).collect();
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
    let mut start = trame_score::null();
    shape::name(&mut start);
    start
}

/// Searches descriptions of the files seen. The files kept out are tried on
/// the candidates that are kept, and on the null, and on nothing else.
///
/// # Errors
///
/// When the null has no score on the files: no engine reads them.
pub fn search(seen: &[&[u8]], held: &[&[u8]], limits: &Limits) -> Result<Found, Impossible> {
    let begun = Instant::now();
    let threads = limits.threads;
    let files = Files { seen, held: &[] };
    let start = start();
    let score = |library: &Library| trame_score::score_on(library, &files, threads);
    let null = score(&start)?;
    let sums = views::Sums::of(seen);
    let mut known = HashSet::from([start.hash()]);
    let mut nodes = vec![Node {
        id: 0,
        parent: None,
        words: "one field of bytes to the end of the file".into(),
        kind: "start",
        estimate_bits: 0.0,
        sum: null.data_bits + null.description_bits,
        score: slim(&null),
        order: 0,
        expanded: false,
        claims: Vec::new(),
        predicted_read: predicted_read(&[], seen.len()),
        library: start.clone(),
        gains: true,
    }];
    let mut ledger = Ledger::default();
    let mut reached = Reached::default();
    let spent = |ledger: &Ledger| match () {
        () if ledger.verified as usize >= limits.budget => Some(Stopped::Budget),
        () if begun.elapsed() >= limits.time => Some(Stopped::Time),
        () => None,
    };
    let stopped = 'search: loop {
        let open = nodes.iter().filter(|node| node.gains && !node.expanded);
        let next =
            open.min_by(|one, other| one.sum.total_cmp(&other.sum).then(one.id.cmp(&other.id)));
        let Some(next) = next.map(|node| node.id) else {
            break Stopped::NothingLeft;
        };
        if let Some(stopped) = spent(&ledger) {
            break stopped;
        }
        nodes[next].expanded = true;
        ledger.expanded += 1;
        let library = nodes[next].library.clone();
        let Ok(leaves) = views::leaves(&library, seen, threads) else {
            ledger.not_expanded += 1;
            continue;
        };
        let proposed = moves::proposals(&library, &leaves, &sums, threads);
        reached.add(&proposed.reached);
        for (kind, count) in &proposed.drafted {
            ledger.proposed += count;
            ledger.by_move.entry(kind.name()).or_default().proposed += count;
        }
        let mut verified = 0;
        for proposal in proposed.moves {
            if proposal.estimate <= 0.0 {
                break;
            }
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
                break 'search stopped;
            }
            known.insert(hash);
            verified += 1;
            ledger.verified += 1;
            let tried = ledger.by_move.entry(proposal.kind.name()).or_default();
            tried.verified += 1;
            match score(&proposal.library) {
                Ok(score) => {
                    tried.possible += 1;
                    ledger.possible += 1;
                    let sum = score.data_bits + score.description_bits;
                    let mut claims = nodes[next].claims.clone();
                    if proposal.claims {
                        claims.push(Claim {
                            kind: proposal.kind,
                            words: proposal.words.clone(),
                            files: proposal.files,
                        });
                    }
                    nodes.push(Node {
                        id: nodes.len(),
                        parent: Some(next),
                        words: proposal.words,
                        kind: proposal.kind.name(),
                        estimate_bits: proposal.estimate,
                        score: slim(&score),
                        order: ledger.verified as usize,
                        expanded: false,
                        predicted_read: predicted_read(&claims, seen.len()),
                        claims,
                        gains: sum < nodes[next].sum,
                        sum,
                        library: proposal.library,
                    });
                }
                Err(why) => {
                    tried.impossible += 1;
                    ledger.impossible += 1;
                    *ledger.why_impossible.entry(reason(&why.why)).or_default() += 1;
                }
            }
        }
    };
    let front = front(&nodes);
    let kept = kept(&nodes, &front);
    let front_not_kept = front.iter().filter(|id| !kept.contains(id)).count();
    let files = Files { seen, held };
    let whole = |library: &Library| trame_score::score_on(library, &files, threads);
    let spans = |library: &Library| {
        let leaves = seen
            .first()
            .map(|first| trame_score::leaves(library, first));
        let leaves = leaves.and_then(Result::ok).unwrap_or_default();
        let span = |leaf: Leaf| (leaf.start, leaf.end, leaf.path, leaf.what, leaf.bits);
        leaves.into_iter().map(span).collect()
    };
    let keep = |id: &usize| {
        let library = &nodes[*id].library;
        Some(Kept {
            id: *id,
            outline: outline(library),
            claims: nodes[*id].claims.clone(),
            predicted_read: nodes[*id].predicted_read,
            score: whole(library).ok()?,
            spans: spans(library),
        })
    };
    Ok(Found {
        stopped,
        null: whole(&start)?,
        kept: kept.iter().filter_map(keep).collect(),
        front,
        bounds: Bounds {
            budget: limits.budget,
            each: limits.each,
            seconds: limits.time.as_secs(),
            max_constant: moves::MAX_CONSTANT,
            max_records: moves::MAX_RECORDS,
            max_cases: moves::MAX_CASES,
            max_depth: moves::MAX_DEPTH,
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

    /// A candidate whose data and whose description take these bits.
    fn node(id: usize, data: f64, described: f64) -> Node {
        Node {
            id,
            parent: None,
            words: String::new(),
            kind: "start",
            estimate_bits: 0.0,
            score: json!({"data_bits": data, "description_bits": described}),
            order: id,
            expanded: false,
            claims: Vec::new(),
            predicted_read: 1.0,
            library: Library::default(),
            sum: data + described,
            gains: true,
        }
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
    fn candidates_that_are_as_good_as_each_other_are_both_of_the_front() {
        let nodes = [
            node(0, 100.0, 10.0),
            node(1, 90.0, 20.0),
            node(2, 90.0, 20.0),
            node(3, 95.0, 20.0),
            node(4, 90.0, 25.0),
        ];
        assert_eq!(front(&nodes), [0, 1, 2]);
    }

    #[test]
    fn what_is_kept_of_a_long_front_is_at_even_steps_along_it() {
        // Each candidate has more in its description than the one before,
        // and takes fewer bits in all.
        let line = |id: usize| node(id, 1000.0 - 30.0 * id as f64, 10.0 * id as f64);
        let nodes: Vec<Node> = (0..20).map(line).collect();
        let front = front(&nodes);
        assert_eq!(front.len(), 20);
        // The eight of the least sum, then eight of the twelve others: the
        // first, the last, and six between them.
        let expected = [19, 18, 17, 16, 15, 14, 13, 12, 0, 1, 3, 4, 6, 7, 9, 11];
        assert_eq!(kept(&nodes, &front), expected);
        // A front that is short is kept whole.
        let short = [9, 8, 7, 6, 5, 4, 3, 2, 0, 1];
        assert_eq!(kept(&nodes[..10], &front[..10]), short);
    }
}
