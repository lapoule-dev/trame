//! The measure of a search on a battery that was written
//! ([`super::written`]): for each format and each count of files seen, the
//! best candidate of the search and the truth beside it, and on the files
//! of no format whether the search finds nothing: what its best candidate
//! saves on files of the same sort that it did not see.
//!
//! What a description reads, what it refuses and where the fields are come
//! from an engine and from the writer ([`super::format::found`]), and ask
//! nothing of the scorer. The scorer gives the bits, and those only: a
//! description that it has no price for has every other measure, and a dash
//! for its bits.
//!
//! What scores the most has to be what is closest to the truth: the truth
//! is set against the best candidate by each figure of the scorer
//! ([`super::figures`]), and how many formats have it above is told.
//!
//! The result is one document, which says nothing of the time or of the
//! machine: the same battery and the same search give the same one. A table
//! for people is made from the document and from nothing else
//! ([`Document::table`]).

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::num::NonZero;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde::{Deserialize, Serialize};
use trame_cli::{Parser, batch};
use trame_core::model::{self, Library};
use trame_score::Files;
use trame_score::set::Set;

use super::figures::{FIGURES, Figure, Figures, Stands, ranking};
use super::format::{Unread, accepted, encoded, not_own, parser};
use super::labels::fields;
use super::measure::{
    Boundaries, Lack, Reach, Searched, TIME, TIME_LIMIT, each, saved, scored, searched, share,
    told_apart,
};
use super::none;
use super::table::Battery;
use super::written::{FORMATS, none_manifest, root, store_of};

/// What is asked of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// How many files a search sees: one search for each.
    pub seen: Vec<usize>,
    /// The most candidates that a search verifies.
    pub budget: usize,
    /// How many searches run at the same time.
    pub jobs: NonZero<usize>,
    /// One format alone, and then no file of no format.
    pub only: Option<String>,
}

/// How many files of no format a search sees.
pub const NONE_SEEN: usize = 20;

/// What a description does on the files of a format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// How many of the held files it reads.
    pub held_read: usize,
    /// The share of the bits of the null that it saves on the files seen:
    /// the bits of the data, and not its own, which are beside
    /// ([`Measured::description_bits`]). The null saves nothing.
    pub saved_seen: Option<f64>,
    /// The bits that the description itself takes: what is paid once to
    /// say it, whatever the files. None when the scorer gave no score.
    #[serde(default)]
    pub description_bits: Option<f64>,
    /// The same quantity as on the files seen, on all the held files,
    /// coded after the files seen: what it
    /// saves on those that it reads, as a share of the bits that the null
    /// takes for all of them. A file that it does not read saves nothing.
    /// None when there is no held file.
    pub saved_held: Option<f64>,
    /// The figures of the scorer, on the files seen and on all the held
    /// files: none when it gave no score.
    #[serde(default)]
    pub figures: Figures,
    /// How many of the wrong files it refuses.
    pub wrong_refused: usize,
    /// What was given up on, which nothing above counts as read or as
    /// refused.
    #[serde(default, skip_serializing_if = "GaveUp::is_nothing")]
    pub gave_up: GaveUp,
    /// Why the scorer gave no score, when it gave none: its own words,
    /// which name what it has no price for. There are then no bits, and
    /// nothing stands in their place; every other measure is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_score: Option<String>,
    /// What it lacks, as a kind: a price, or something that is no matter of
    /// a price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lack: Option<Lack>,
}

/// The files of which nobody knows whether a description reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GaveUp {
    /// How many of the held files the engine gave up on: they are not
    /// among those read.
    pub held: usize,
    /// How many of the wrong files it gave up on: they are not among those
    /// refused.
    pub wrong: usize,
    /// How many of the held files that are read the scorer gave up on: they
    /// save nothing, and are determined in nothing.
    pub unscored: usize,
}

impl GaveUp {
    pub fn all(&self) -> usize {
        self.held + self.wrong + self.unscored
    }

    fn is_nothing(&self) -> bool {
        self.all() == 0
    }
}

/// The fields of the best candidate against those of the truth, on all the
/// held files: in a file that the candidate does not read it has no field,
/// and every boundary of the truth is missed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Against {
    /// None when the candidate proposes no boundary.
    pub precision: Option<f64>,
    /// None when the truth has no boundary.
    pub recall: Option<f64>,
    /// None when neither has one.
    pub f1: Option<f64>,
    /// The share of the fields of the truth that the candidate has with
    /// both their ends: none when there is no held file.
    pub exact: Option<f64>,
    pub counts: Boundaries,
}

/// One search on files of a format, and what its best candidate does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub seen: usize,
    /// What stopped the search: `nothing left`, `budget`, or `time` when
    /// it reached the limit that is stated for a search that would not end.
    pub stopped: String,
    pub verified: u64,
    pub possible: u64,
    /// Whether the best candidate is the null description.
    pub is_null: bool,
    pub outline: String,
    pub candidate: Measured,
    pub boundaries: Against,
    pub truth: Measured,
}

/// A format, and the searches on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Of {
    pub format: String,
    pub family: String,
    pub level: u8,
    pub held: usize,
    pub wrong: usize,
    /// Whether the truth reads a body of its held files through a
    /// decoding, a `process` or a layer. That body is one field, no
    /// boundary inside it is judged, and the boundaries of the format are
    /// in no mean of its family: they are given apart
    /// ([`Document::encoded`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub encoded: bool,
    pub runs: Vec<Run>,
}

/// One search on files of no format, or on those of the control: it sees
/// the first files of a sort, and its best candidate is measured on the
/// others of the sort, which it does not see.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OfNone {
    pub sort: String,
    /// Whether the sort is the control: structure is expected in its
    /// files, and what is found there is not false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub control: bool,
    pub seen: usize,
    /// How many files of the sort the search did not see.
    pub held: usize,
    /// How many of those the best candidate reads.
    pub held_read: usize,
    /// What was given up on there.
    #[serde(default, skip_serializing_if = "GaveUp::is_nothing")]
    pub gave_up: GaveUp,
    pub stopped: String,
    pub verified: u64,
    /// Whether the best candidate is the null description, as it should
    /// be where there is nothing to find.
    pub is_null: bool,
    /// What it is when it is not.
    pub outline: Option<String>,
    pub saved_seen: Option<f64>,
    /// What the best candidate saves on the files that the search did not
    /// see, as [`Measured::saved_held`]. Above nothing in a sort of no
    /// format, it is false structure: something that the candidate says
    /// of the files seen holds of files that are of no format.
    pub saved_held: Option<f64>,
    /// Why the scorer gave no score of the best candidate, when it gave
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_score: Option<String>,
}

impl OfNone {
    /// The false structure that the search found: what its best candidate
    /// saves on the files that it did not see, when it saves something
    /// and the sort is of no format. Nothing for the control.
    pub fn false_structure(&self) -> Option<f64> {
        self.saved_held
            .filter(|saved| !self.control && *saved > 0.0)
    }
}

/// A format of which the scorer has no price for the truth: its bits are
/// not measured, and all the rest is. It is told, and is no failure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unpriced {
    /// The format.
    pub of: String,
    /// Why, in the words of the scorer: what it has no price for.
    pub why: String,
}

/// What is said of a format of the sealed battery whose truth has no price.
pub(super) const NO_PRICE: &str = "the truth has no score";

/// Whether what a description lacks is a price: a document of before it was
/// told apart says nothing of it, and had nothing else.
fn is_price(lack: Option<Lack>) -> bool {
    lack.is_none_or(|lack| lack == Lack::Rule)
}

/// The formats whose truth has no price in some run, each once, with the
/// reason that the first of these runs has. A truth that has no score for
/// another reason is a failure ([`Document::failures`]).
pub fn unpriced(formats: &[Of]) -> Vec<Unpriced> {
    let price = |run: &&Run| is_price(run.truth.lack);
    let why = |of: &Of| {
        let mut runs = of.runs.iter().filter(price);
        runs.find_map(|run| run.truth.no_score.clone())
    };
    let one = |of: &Of| {
        Some(Unpriced {
            of: of.format.clone(),
            why: why(of)?,
        })
    };
    formats.iter().filter_map(one).collect()
}

/// A search that gave nothing to measure, and why: the search or the
/// scorer under it failed or panicked, the clock stopped it, or the truth
/// refuses a file of its format. The other runs are done all the same.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Failed {
    /// The format, or `none/` and the sort of files of no format, or
    /// `control/` and the sort of the control.
    pub of: String,
    pub seen: usize,
    /// What happened, then a colon and the words of what failed.
    pub why: String,
}

/// What is said first of a search that failed.
pub const FAILED: &str = "the search failed";

/// A search that failed, with its words.
fn failed(why: String) -> String {
    format!("{FAILED}: {why}")
}

/// What is said first of a search that panicked, or whose measure did.
pub const PANICKED: &str = "the search or its measure panicked";

/// The words of a panic.
pub(super) fn words(panic: &(dyn Any + Send)) -> String {
    let words = panic
        .downcast_ref::<&str>()
        .map(|words| (*words).to_string());
    let words = words.or_else(|| panic.downcast_ref::<String>().cloned());
    words.unwrap_or_else(|| "with no words".into())
}

/// What is said first of a search that the clock stopped.
pub const CLOCK: &str = "the search was stopped by the clock";

/// What a search found, when the clock did not stop it. What one that the
/// clock stopped had found by then is not the same on another machine, or
/// on this one another day: it is not measured, and is in no line and in
/// no mean.
pub(super) fn in_time(found: Searched) -> Result<Searched, String> {
    match found.stopped == TIME {
        true => Err(format!("{CLOCK} after {} seconds", TIME_LIMIT.as_secs())),
        false => Ok(found),
    }
}

/// A best candidate that gives no parser, with why.
fn unparsed(why: impl std::fmt::Display) -> String {
    format!("the best candidate gives no parser: {why}")
}

/// A mean over the formats that have a value, and how many they are: where
/// it is not all the formats of the line, the table says how many beside
/// the mean.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Over {
    /// None when no format has a value.
    pub mean: Option<f64>,
    pub formats: usize,
}

impl Over {
    /// The mean of the values that there are.
    pub fn of(values: impl Iterator<Item = Option<f64>>) -> Over {
        let all: Vec<f64> = values.flatten().collect();
        Over {
            mean: mean(&all),
            formats: all.len(),
        }
    }
}

/// The means of the runs of a family at a count of files seen, each over
/// all the formats of the family that have a value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mean {
    pub family: String,
    pub seen: usize,
    /// How many formats of the family were measured at this count.
    pub formats: usize,
    /// The shares of the held files read and of the wrong files refused.
    pub held_read: Over,
    pub wrong_refused: Over,
    /// The two as one number ([`told_apart`]): 0 for a candidate that reads
    /// every file or none.
    pub told_apart: Over,
    /// The bits, of the candidate and of the truth, are over the formats
    /// where the scorer gave a score of both: the two are means over the
    /// same formats, and can be compared.
    pub saved_seen: Over,
    pub saved_held: Over,
    /// The bits of the descriptions, not a share.
    pub described: Over,
    pub truth_saved_seen: Over,
    pub truth_saved_held: Over,
    pub truth_described: Over,
    /// The figures of the scorer, over the same formats, by their names.
    #[serde(default)]
    pub figures: BTreeMap<String, Over>,
    #[serde(default)]
    pub truth_figures: BTreeMap<String, Over>,
    /// How the truth stands to the best candidate over the same formats, by
    /// each figure that ranks: how many have it above.
    #[serde(default)]
    pub truth_stands: BTreeMap<String, Stands>,
    /// How many files were given up on in all, under the candidates and
    /// under the truths ([`GaveUp`]).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gave_up: usize,
    pub precision: Over,
    pub recall: Over,
    pub f1: Over,
    pub exact: Over,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// The boundaries of the formats with an encoded body at a count of files
/// seen, apart from the means of the families: a candidate that says a
/// length and then bytes has every boundary of such a format, without
/// finding what the body is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bodies {
    pub seen: usize,
    pub formats: usize,
    pub precision: Over,
    pub recall: Over,
    pub f1: Over,
    pub exact: Over,
}

/// What a run gives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub battery: String,
    /// There, and true, when the sealed battery was opened.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sealed_opened: bool,
    pub budget: usize,
    /// The most moves of one candidate that a search verifies.
    pub each: usize,
    /// The limit of a search that would not end. One that reached it says
    /// so: it is `stopped` by `time`.
    pub time_limit_seconds: u64,
    pub seen: Vec<usize>,
    pub formats: Vec<Of>,
    pub none: Vec<OfNone>,
    pub means: Vec<Mean>,
    /// The boundaries of the formats with an encoded body, which are in
    /// no mean of a family.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub encoded: Vec<Bodies>,
    /// The formats whose truth has no price ([`unpriced`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpriced: Vec<Unpriced>,
    /// The searches that gave nothing to measure.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<Failed>,
}

/// The bits that the null takes for held files, coded after the files
/// seen: none when the scorer gives the null no score.
pub fn null_held_bits(seen: &[&[u8]], held: &[&[u8]]) -> Option<f64> {
    let score = scored(&trame_score::null(), &Files { seen, held }).ok()?;
    Some(score.held.null_bits)
}

/// What a description does on files seen, held and wrong. A held file is
/// read when the description accepts it ([`accepted`]), a wrong one is
/// refused when it refuses it, and one that the engine gave up on is
/// neither.
pub fn measured(
    library: &Library,
    with: &Parser,
    seen: &[&[u8]],
    held: &[&[u8]],
    wrong: &[&[u8]],
) -> Measured {
    // What it saves is saved on the held files that it reads, and is a
    // share of what the null takes for all of them: the same files for any
    // description, so that reading fewer of them saves no more.
    let mut gave_up = GaveUp::default();
    let mut read: Vec<&[u8]> = Vec::new();
    for file in held {
        match accepted(with, file) {
            Ok(_) => read.push(file),
            Err(Unread::Refused(_)) => {}
            Err(Unread::GaveUp(_)) => gave_up.held += 1,
        }
    }
    let mut wrong_refused = 0;
    for file in wrong {
        match accepted(with, file) {
            Ok(_) => {}
            Err(Unread::Refused(_)) => wrong_refused += 1,
            Err(Unread::GaveUp(_)) => gave_up.wrong += 1,
        }
    }
    let score = scored(library, &Files { seen, held: &read });
    let no_score = score.as_ref().err().cloned();
    let score = score.ok();
    gave_up.unscored = score.as_ref().map_or(0, |score| score.held.gave_up);
    // On the files seen as on the held files, the bits of the data
    // against those of the null: the two are then the same quantity, and
    // one that is far above the other says that the description holds of
    // the files seen more than of the format.
    let seen_bits = score
        .as_ref()
        .map(|score| (score.data_bits, score.null_bits));
    let all = null_held_bits(seen, held).filter(|all| *all > 0.0);
    let saved_held = score
        .as_ref()
        .zip(all)
        .map(|(score, all)| (score.held.null_bits - score.held.bits) / all);
    Measured {
        held_read: read.len(),
        saved_seen: seen_bits.and_then(|(bits, null)| saved(bits, null)),
        description_bits: score.as_ref().map(|score| score.description_bits),
        saved_held,
        figures: (score.as_ref())
            .map(|score| Figures::of(score, held.len() - read.len()))
            .unwrap_or_default(),
        wrong_refused,
        gave_up,
        lack: no_score.as_ref().map(|no| no.lack),
        no_score: no_score.map(|no| no.why),
    }
}

/// The fields of a candidate against those of the truth, on all the held
/// files that the truth accepts, which in a run is all of them. In a file
/// that the candidate does not accept it has no field: every boundary of
/// the truth is missed there and no field is found, so that a candidate is
/// not judged on the files that it chose to read. So it is in one that the
/// engine gave up on: no field of it is known.
pub fn against(truth: &Parser, candidate: &Parser, held: &[&[u8]]) -> Against {
    let fields = |parser: &Parser, file: &[u8]| match accepted(parser, file) {
        Err(_) => None,
        Ok(_) => fields(parser, file).ok(),
    };
    let mut counts = Boundaries::default();
    for file in held {
        let Some(real) = fields(truth, file) else {
            continue;
        };
        counts.add(&real, &fields(candidate, file).unwrap_or_default());
    }
    Against {
        precision: counts.precision(),
        recall: counts.recall(),
        f1: counts.f1(),
        exact: counts.exact_share(),
        counts,
    }
}

/// The files of a format that was written.
pub(super) struct Sets {
    pub truth: Library,
    pub seen: Set,
    pub held: Set,
    pub wrong: Set,
}

pub(super) fn files_of(out: &Path, battery: Battery, format: &str) -> Result<Sets, String> {
    let (here, store) = (root(out, battery).join(format), store_of(out, battery));
    let truth = here.join("truth.bin");
    let bytes = fs::read(&truth).map_err(|error| format!("{}: {error}", truth.display()))?;
    let truth = model::store::parse(&bytes).map_err(|error| format!("{format}: {error}"))?;
    let set = |name: &str| Set::read(&here.join(name), None, &store);
    Ok(Sets {
        truth,
        seen: set("seen.tsv")?,
        held: set("held.tsv")?,
        wrong: set("wrong.tsv")?,
    })
}

/// What searches a description of files seen: [`searched`], but in a test
/// of what a run does when a search fails.
pub type Search<'a> = &'a (dyn Fn(&[&[u8]], &Reach) -> Result<Searched, String> + Sync);

/// One search on the first files seen of a format, measured.
fn run_of(files: &Sets, seen: usize, reach: &Reach, search: Search<'_>) -> Result<Run, String> {
    let all = files.seen.bytes();
    let seen_files = all.get(..seen).ok_or(format!(
        "{} files are seen, and {seen} are asked for",
        all.len()
    ))?;
    let (held, wrong) = (files.held.bytes(), files.wrong.bytes());
    // The truth refuses no file of its format, by construction: it reads
    // each, and what it states of it holds. Where it does not, why is
    // told, in the words of what reads, and nothing is measured against a
    // truth that is none. A truth that the scorer has no price for refuses
    // nothing for that.
    let truth = parser(&files.truth).map_err(|why| format!("the truth gives no parser: {why}"))?;
    let mut own = seen_files.iter().chain(&held);
    if let Some(why) = not_own(&truth, own.by_ref()) {
        return Err(why);
    }
    let Searched {
        best,
        is_null,
        stopped,
        verified,
        possible,
    } = search(seen_files, reach)
        .map_err(failed)
        .and_then(in_time)?;
    let candidate = parser(&best).map_err(unparsed)?;
    Ok(Run {
        seen,
        stopped: stopped.into(),
        verified,
        possible,
        is_null,
        outline: trame_search::outline(&best),
        candidate: measured(&best, &candidate, seen_files, &held, &wrong),
        boundaries: against(&truth, &candidate, &held),
        truth: measured(&files.truth, &truth, seen_files, &held, &wrong),
    })
}

/// One search on the first files of a sort of no format, or of the
/// control, measured on the others.
fn none_of(
    out: &Path,
    battery: Battery,
    sort: none::Sort,
    reach: &Reach,
    search: Search<'_>,
) -> Result<OfNone, String> {
    let manifest = none_manifest(&root(out, battery), sort);
    let set = Set::read(&manifest, None, &store_of(out, battery))?;
    let all = set.bytes();
    let (seen, held) = all.split_at_checked(NONE_SEEN).ok_or(format!(
        "{} files are of the sort, and {NONE_SEEN} are seen",
        all.len()
    ))?;
    let found = search(seen, reach).map_err(failed).and_then(in_time)?;
    let candidate = parser(&found.best).map_err(unparsed)?;
    let measured = measured(&found.best, &candidate, seen, held, &[]);
    Ok(OfNone {
        sort: sort.name().into(),
        control: sort.is_control(),
        seen: seen.len(),
        held: held.len(),
        held_read: measured.held_read,
        gave_up: measured.gave_up,
        stopped: found.stopped.into(),
        verified: found.verified,
        is_null: found.is_null,
        outline: (!found.is_null).then(|| trame_search::outline(&found.best)),
        saved_seen: measured.saved_seen,
        saved_held: measured.saved_held,
        no_score: measured.no_score,
    })
}

/// The formats that were written, as their list names them: name, family
/// and level.
pub fn formats(out: &Path, battery: Battery) -> Result<Vec<(String, String, u8)>, String> {
    let list = root(out, battery).join("formats.tsv");
    let text = fs::read_to_string(&list).map_err(|error| format!("{}: {error}", list.display()))?;
    let mut lines = text.lines();
    if lines.next() != Some(FORMATS) {
        return Err(format!("{}: not a list of formats", list.display()));
    }
    let one = |line: &str| {
        let mut cells = line.split('\t');
        let (name, family, level) = (cells.next()?, cells.next()?, cells.next()?);
        Some((name.to_string(), family.to_string(), level.parse().ok()?))
    };
    let formats: Option<Vec<_>> = lines.map(one).collect();
    formats.ok_or(format!("{}: not a list of formats", list.display()))
}

/// What one piece of work of a run gives.
enum Done {
    Run(usize, Box<Run>),
    None(OfNone),
    Failed(Failed),
}

/// Runs the search on a battery that was written under `out`, and measures
/// it.
pub fn run(out: &Path, battery: Battery, asked: &Asked) -> Result<Document, String> {
    run_with(out, battery, asked, &searched)
}

/// [`run`], with what searches.
pub fn run_with(
    out: &Path,
    battery: Battery,
    asked: &Asked,
    search: Search<'_>,
) -> Result<Document, String> {
    if battery == Battery::Sealed && asked.only.is_some() {
        return Err(SEALED_WHOLE.into());
    }
    if twice(&asked.seen).is_some() {
        return Err(TWICE.into());
    }
    let mut formats = formats(out, battery)?;
    if let Some(only) = &asked.only {
        formats.retain(|(name, ..)| name == only);
        if formats.is_empty() {
            return Err(format!("{only}: no such format was written"));
        }
    }
    // Each search has one thread, and as many run together as are asked.
    let reach = Reach {
        budget: asked.budget,
        threads: NonZero::<usize>::MIN,
    };
    // What cannot be read of the sealed battery is told without the name
    // of a format, which the place of its files has.
    let unread = |why: String| match battery {
        Battery::Sealed => format!("{SEALED_FORMAT} is not read as it was written"),
        Battery::Development => why,
    };
    let mut of: Vec<Of> = Vec::new();
    for (name, family, level) in &formats {
        let files = files_of(out, battery, name).map_err(unread)?;
        let (seen, most) = (files.seen.files.len(), asked.seen.iter().max());
        if let Some(most) = most.filter(|most| **most > seen) {
            // No name here: the count is the same for every format.
            return Err(format!(
                "{seen} files of a format are seen, and {most} are asked for"
            ));
        }
        // A truth that gives no parser is told when its searches are run.
        let held = files.held.bytes();
        let bodies = |truth: Parser| held.iter().any(|file| !encoded(&truth, file).is_empty());
        of.push(Of {
            format: name.clone(),
            family: family.clone(),
            level: *level,
            held: files.held.files.len(),
            wrong: files.wrong.files.len(),
            encoded: parser(&files.truth).is_ok_and(bodies),
            runs: Vec::new(),
        });
    }
    let mut work: Vec<(usize, Option<none::Sort>)> = Vec::new();
    for format in 0..formats.len() {
        work.extend(asked.seen.iter().map(|_| (format, None)));
    }
    if asked.only.is_none() {
        work.extend(none::Sort::ALL.into_iter().map(|sort| (0, Some(sort))));
    }
    let count_of = |at: usize| asked.seen[at % asked.seen.len().max(1)];
    // A search that fails is told with why, and the others are run all the
    // same: only what cannot be read of the battery stops a run.
    let one = |at: usize| -> Result<Done, String> {
        let (of, seen) = match work[at] {
            (_, Some(sort)) => (format!("{}/{}", sort.place(), sort.name()), NONE_SEEN),
            (format, None) => (formats[format].0.clone(), count_of(at)),
        };
        let piece = || -> Result<Result<Done, String>, String> {
            Ok(match work[at] {
                (_, Some(sort)) => none_of(out, battery, sort, &reach, search).map(Done::None),
                (format, None) => {
                    let files = files_of(out, battery, &of).map_err(unread)?;
                    run_of(&files, seen, &reach, search).map(|run| Done::Run(format, Box::new(run)))
                }
            })
        };
        // A panic is of this search and of its measure only: it is told
        // with its words, and the others are run.
        let done = catch_unwind(AssertUnwindSafe(piece));
        let done = done.unwrap_or_else(|panic| Ok(Err(format!("{PANICKED}: {}", words(&*panic)))));
        Ok(done?.unwrap_or_else(|why| Done::Failed(Failed { of, seen, why })))
    };
    let (mut none, mut failed, mut unread) = (Vec::new(), Vec::new(), None);
    batch::in_order(work.len(), asked.jobs, one, |_, done| {
        match done {
            Ok(Done::Run(format, run)) => of[format].runs.push(*run),
            Ok(Done::None(one)) => none.push(one),
            Ok(Done::Failed(one)) => failed.push(one),
            Err(why) => {
                unread = Some(why);
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    });
    if let Some(why) = unread {
        return Err(why);
    }
    let document = Document {
        battery: battery.name().into(),
        sealed_opened: battery == Battery::Sealed,
        budget: asked.budget,
        each: each(),
        time_limit_seconds: TIME_LIMIT.as_secs(),
        seen: asked.seen.clone(),
        means: means(&of),
        encoded: bodies(&of),
        unpriced: unpriced(&of),
        formats: of,
        none,
        failed,
    };
    Ok(match battery {
        Battery::Sealed => document.sealed(),
        Battery::Development => document,
    })
}

/// Why a count of files seen is not asked for twice.
pub const TWICE: &str =
    "a count of files seen is given once: each format would be in its mean twice";

/// A count of files seen that is asked for more than once.
pub fn twice(seen: &[usize]) -> Option<usize> {
    let again = |(at, count): (usize, &usize)| seen[..at].contains(count).then_some(*count);
    seen.iter().enumerate().find_map(again)
}

/// Why one format of the sealed battery is not measured alone.
pub const SEALED_WHOLE: &str =
    "the sealed battery is measured whole: no format of it is asked for by name";

/// What a format of the sealed battery is called where it has no measure.
pub const SEALED_FORMAT: &str = "a format of the sealed battery";

/// The name of the means over all the formats, whatever their family.
pub const ALL: &str = "all";

/// How well a description tells the files of a format from the others
/// ([`told_apart`]).
pub fn apart(of: &Of, one: &Measured) -> Option<f64> {
    let read = share(one.held_read as u64, of.held as u64);
    let refused = share(one.wrong_refused as u64, of.wrong as u64);
    told_apart(read, refused)
}

/// The mean of some numbers: none of no number.
pub fn mean(all: &[f64]) -> Option<f64> {
    (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64)
}

/// Whether the scorer gave a score of the candidate and of the truth.
fn both_priced(run: &Run) -> bool {
    run.candidate.no_score.is_none() && run.truth.no_score.is_none()
}

/// The means of the runs by family and by count of files seen, the
/// families in the order of the formats, then of all the formats together
/// under the name [`ALL`].
pub fn means(formats: &[Of]) -> Vec<Mean> {
    let mut families: Vec<&str> = Vec::new();
    for of in formats {
        if !families.contains(&of.family.as_str()) {
            families.push(&of.family);
        }
    }
    let mut counts: Vec<usize> = formats
        .iter()
        .flat_map(|of| of.runs.iter().map(|run| run.seen))
        .collect();
    counts.sort_unstable();
    counts.dedup();
    // After the families, all the formats together.
    families.push(ALL);
    let mut means = Vec::new();
    for family in families {
        for seen in &counts {
            let runs: Vec<(&Of, &Run)> = formats
                .iter()
                .filter(|of| family == ALL || of.family == family)
                .flat_map(|of| of.runs.iter().map(move |run| (of, run)))
                .filter(|(_, run)| run.seen == *seen)
                .collect();
            if runs.is_empty() {
                continue;
            }
            let share = |part: usize, of: usize| share(part as u64, of as u64);
            // Every mean is over all the formats of the line, but for
            // those that have no value.
            let over = |value: &dyn Fn(&Of, &Run) -> Option<f64>| {
                Over::of(runs.iter().map(|(of, run)| value(of, run)))
            };
            let bits = |value: &dyn Fn(&Run) -> Option<f64>| {
                let priced = |run: &&Run| both_priced(run);
                Over::of((runs.iter()).map(|(_, run)| Some(*run).filter(priced).and_then(value)))
            };
            let figures = |of: &dyn Fn(&Run) -> &Measured| {
                let one = |figure: &Figure| {
                    let over = bits(&|run| of(run).figures.get(figure.name));
                    (figure.name.to_string(), over)
                };
                FIGURES.iter().map(one).collect()
            };
            // One that has no score has no figure to be set against.
            let ahead: Vec<Figures> = (runs.iter())
                .map(|(_, run)| run.truth.figures.ahead_of(&run.candidate.figures))
                .collect();
            // The boundaries of a format with an encoded body are apart.
            let edges = |value: &dyn Fn(&Against) -> Option<f64>| {
                let judged = runs.iter().filter(|(of, _)| !of.encoded);
                Over::of(judged.map(|(_, run)| value(&run.boundaries)))
            };
            means.push(Mean {
                family: family.into(),
                seen: *seen,
                formats: runs.len(),
                held_read: over(&|of, run| share(run.candidate.held_read, of.held)),
                wrong_refused: over(&|of, run| share(run.candidate.wrong_refused, of.wrong)),
                told_apart: over(&|of, run| apart(of, &run.candidate)),
                saved_seen: bits(&|run| run.candidate.saved_seen),
                saved_held: bits(&|run| run.candidate.saved_held),
                described: bits(&|run| run.candidate.description_bits),
                truth_saved_seen: bits(&|run| run.truth.saved_seen),
                truth_saved_held: bits(&|run| run.truth.saved_held),
                truth_described: bits(&|run| run.truth.description_bits),
                figures: figures(&|run| &run.candidate),
                truth_figures: figures(&|run| &run.truth),
                truth_stands: Stands::all(ahead.iter()),
                gave_up: (runs.iter())
                    .map(|(_, run)| run.candidate.gave_up.all() + run.truth.gave_up.all())
                    .sum(),
                precision: edges(&|edges| edges.precision),
                recall: edges(&|edges| edges.recall),
                f1: edges(&|edges| edges.f1),
                exact: edges(&|edges| edges.exact),
            });
        }
    }
    means
}

/// The boundaries of the formats with an encoded body, by count of files
/// seen: nothing when no format has one.
pub fn bodies(formats: &[Of]) -> Vec<Bodies> {
    let runs = |seen: usize| {
        let with = formats.iter().filter(|of| of.encoded);
        with.flat_map(move |of| of.runs.iter().filter(move |run| run.seen == seen))
    };
    let mut counts: Vec<usize> = formats
        .iter()
        .filter(|of| of.encoded)
        .flat_map(|of| of.runs.iter().map(|run| run.seen))
        .collect();
    counts.sort_unstable();
    counts.dedup();
    let one = |seen: &usize| {
        let over = |value: &dyn Fn(&Against) -> Option<f64>| {
            Over::of(runs(*seen).map(|run| value(&run.boundaries)))
        };
        Bodies {
            seen: *seen,
            formats: runs(*seen).count(),
            precision: over(&|edges| edges.precision),
            recall: over(&|edges| edges.recall),
            f1: over(&|edges| edges.f1),
            exact: over(&|edges| edges.exact),
        }
    };
    counts.iter().map(one).collect()
}

/// A mean as so many in a hundred, with how many formats it is over when
/// it is not over all the formats of the line.
fn mean_cell(over: &Over, formats: usize) -> String {
    match over.formats == formats {
        true => percent(over.mean),
        false => format!("{} ({} of {formats})", percent(over.mean), over.formats),
    }
}

/// A count of bits as a whole number, or a dash for none.
fn bits(bits: Option<f64>) -> String {
    bits.map_or_else(|| "-".into(), |bits| format!("{bits:.0}"))
}

/// A share as so many in a hundred, or a dash for none.
fn percent(share: Option<f64>) -> String {
    in_a_hundred(share, 1)
}

/// The same with three digits after the point, for a share that is small:
/// what is saved on files of no format.
fn fine(share: Option<f64>) -> String {
    in_a_hundred(share, 3)
}

fn in_a_hundred(share: Option<f64>, digits: usize) -> String {
    let Some(share) = share else {
        return "-".into();
    };
    let text = format!("{:.digits$}", 100.0 * share);
    // Nothing has no sign.
    match text.strip_prefix('-') {
        Some(nothing) if nothing.bytes().all(|byte| byte == b'0' || byte == b'.') => nothing.into(),
        _ => text,
    }
}

impl Document {
    /// What is told of the sealed battery: the means over all its formats,
    /// and nothing of any one. No line of a format, no candidate, no name
    /// and no family: a mean of a family of one format would be that
    /// format. What could not be measured is counted, without its words,
    /// which may name a field. The boundaries of the formats with an
    /// encoded body stay apart when they are those of several formats.
    pub fn sealed(mut self) -> Document {
        let unnamed = |seen: usize, why: &str| Failed {
            of: SEALED_FORMAT.into(),
            seen,
            why: why.into(),
        };
        let mut failed = Vec::new();
        for run in self.formats.iter().flat_map(|of| &of.runs) {
            if run.candidate.no_score.is_some() {
                failed.push(unnamed(run.seen, "the best candidate has no score"));
            }
            if run.truth.no_score.is_some() && !is_price(run.truth.lack) {
                failed.push(unnamed(
                    run.seen,
                    "the truth has no score, for no lack of a price",
                ));
            }
        }
        for one in &mut self.unpriced {
            *one = Unpriced {
                of: SEALED_FORMAT.into(),
                why: NO_PRICE.into(),
            };
        }
        for one in &mut self.failed {
            if !one.of.contains('/') {
                // The first words say what failed; the rest may say where.
                let why = one.why.split(':').next().unwrap_or_default();
                *one = unnamed(one.seen, why);
            }
        }
        failed.append(&mut self.failed);
        self.failed = failed;
        self.formats.clear();
        self.means.retain(|mean| mean.family == ALL);
        self.encoded.retain(|bodies| bodies.formats > 1);
        for one in &mut self.none {
            one.outline = None;
        }
        self.sealed_opened = true;
        self
    }

    /// The figures of the scorer, and how many formats have the truth above
    /// the best candidate by each. A document of before they were kept has
    /// none, and says nothing of them.
    fn figures(&self, text: &mut String) {
        if self.means.iter().all(|mean| mean.truth_stands.is_empty()) {
            return;
        }
        let says = |figure: &Figure| format!("\"{}\" is {}", figure.name, figure.says);
        let says: Vec<String> = FIGURES.iter().map(says).collect();
        let _ = writeln!(
            text,
            "\nThe truth against the best candidate, by the figures of the scorer, in bits: {}. More is better. They are over the formats where both have a score, whose count is beside. \"Above\" is in how many of these the truth has more, and \"same\" in how many the two have as much.\n",
            says.join("; ")
        );
        let names = |of: &str| -> String {
            let one = |figure: &Figure| format!(" {}{} |", of, figure.name);
            FIGURES.iter().map(one).collect()
        };
        let above: String = ranking()
            .map(|figure| format!(" Above by {} | same |", figure.name))
            .collect();
        let rule = |columns: usize| "---|".repeat(columns);
        let _ = writeln!(text, "| Family | Seen | Formats |{above}");
        let _ = writeln!(text, "|{}", rule(3 + 2 * ranking().count()));
        for mean in &self.means {
            let _ = write!(
                text,
                "| {} | {} | {} |",
                mean.family, mean.seen, mean.saved_seen.formats
            );
            for figure in ranking() {
                let stands = mean.truth_stands.get(figure.name);
                let stands = stands.copied().unwrap_or_default();
                let _ = write!(
                    text,
                    " {}/{} | {} |",
                    stands.ahead,
                    stands.others(),
                    stands.same
                );
            }
            text.push('\n');
        }
        let columns = 3 + 2 * FIGURES.len();
        let of_mean = |over: Option<&Over>| bits(over.and_then(|over| over.mean));
        let _ = writeln!(
            text,
            "\nThe means of these figures:\n\n| Family | Seen | Formats |{}{}\n|{}",
            names(""),
            names("Truth: "),
            rule(columns)
        );
        for mean in &self.means {
            let _ = write!(
                text,
                "| {} | {} | {} |",
                mean.family, mean.seen, mean.saved_seen.formats
            );
            for all in [&mean.figures, &mean.truth_figures] {
                for figure in &FIGURES {
                    let _ = write!(text, " {} |", of_mean(all.get(figure.name)));
                }
            }
            text.push('\n');
        }
        if self.formats.is_empty() {
            return;
        }
        let _ = writeln!(
            text,
            "\nThe same by format:\n\n| Of | Seen |{}{}\n|{}",
            names(""),
            names("Truth: "),
            rule(columns - 1)
        );
        for of in &self.formats {
            for run in &of.runs {
                let _ = write!(text, "| {} | {} |", of.format, run.seen);
                for one in [&run.candidate, &run.truth] {
                    for figure in &FIGURES {
                        let _ = write!(text, " {} |", bits(one.figures.get(figure.name)));
                    }
                }
                text.push('\n');
            }
        }
    }

    /// The files that were given up on, which no table above has among those
    /// read or refused: nothing when there is none.
    fn given_up(&self, text: &mut String) {
        let all = self.means.iter().filter(|mean| mean.family == ALL);
        let counts: Vec<String> = all
            .filter(|mean| mean.gave_up > 0)
            .map(|mean| format!("{} with {} seen", mean.gave_up, mean.seen))
            .collect();
        let none = (self.none.iter()).filter(|one| !one.gave_up.is_nothing());
        let none: Vec<&OfNone> = none.collect();
        if counts.is_empty() && none.is_empty() {
            return;
        }
        let _ = writeln!(
            text,
            "\nFiles that were given up on, so that nobody knows whether the description reads them. They are not counted as read, nor as refused: \"Held\" and \"Wrong\" are those that the engine gave up on, \"No bits\" the held files that are read and that the scorer gave up on. Over the formats, candidates and truths together: {}.\n",
            match counts.is_empty() {
                true => "none".into(),
                false => counts.join(", "),
            }
        );
        let _ = writeln!(text, "| Of | Seen | Under | Held | Wrong | No bits |");
        let _ = writeln!(text, "|---|---|---|---|---|---|");
        let mut line = |of: &str, seen: usize, under: &str, gave_up: &GaveUp| {
            let GaveUp {
                held,
                wrong,
                unscored,
            } = gave_up;
            if !gave_up.is_nothing() {
                let _ = writeln!(
                    text,
                    "| {of} | {seen} | {under} | {held} | {wrong} | {unscored} |"
                );
            }
        };
        for of in &self.formats {
            for run in &of.runs {
                line(
                    &of.format,
                    run.seen,
                    "the candidate",
                    &run.candidate.gave_up,
                );
                line(&of.format, run.seen, "the truth", &run.truth.gave_up);
            }
        }
        for one in none {
            line(&one.sort, one.seen, "the candidate", &one.gave_up);
        }
    }

    /// The document as a table for people: a line for each format and
    /// count of files seen, the means by family, the figures of the scorer,
    /// and the files of no format.
    pub fn table(&self) -> String {
        let mut text = String::new();
        if self.sealed_opened {
            let _ = writeln!(text, "The sealed battery was opened.\n");
        }
        let _ = writeln!(
            text,
            "Battery `{}`. Each search verifies {} candidates at most, {} of one candidate, and is stopped after {} seconds if it has not ended: what it had found is then not measured, and it is listed with what gave nothing to measure. Shares are in a hundred. \"Saved\" is the share of the bits of the null that the data takes less under a description, the same quantity on the files seen and on the held files, which are coded after them: the null saves 0. What the description itself takes is beside it, in bits, and is in neither. \"Told apart\" is the share of the held files read plus the share of the wrong files refused, less a hundred: 0 for a candidate that reads every file or none, 100 for the truth. The bits saved on the held files, the boundaries and the fields are over all the held files, the same for the candidate and for the truth: a file that the candidate does not read saves nothing, and every boundary of the truth is missed in it. A field is the bytes of one leaf of a description, with two exceptions that hold for the truth and for a candidate alike: the numbers of an array of plain numbers are one field, and so are the bit fields that share bytes; no boundary between the numbers of an array of the truth is asked of a candidate or counted against it. A text format of level 2 is judged on the tokens of its syntax, not on the schema that its files were drawn from. A share of nothing has no value and shows a dash: the precision of a candidate that proposes no boundary. A mean is over all the formats of its line; where some have no value, how many have one is said beside it. The means of the bits, of the candidate and of the truth alike, are over the formats where the scorer gave a score of both.\n",
            self.battery, self.budget, self.each, self.time_limit_seconds
        );
        let head = "Seen | Held read | Wrong refused | Told apart | Saved, seen | Saved, held | Described, bits | Truth saved, seen | Truth saved, held | Truth described, bits | Precision | Recall | F1 | Fields exact";
        let rule = "---|---|---|---|---|---|---|---|---|---|---|---|---|---";
        if !self.formats.is_empty() {
            let _ = writeln!(
                text,
                "| Format | {head} | Encoded body | Truth refuses | Best is null | Stopped by | No score |"
            );
            let _ = writeln!(text, "|---|{rule}|---|---|---|---|---|");
        }
        for of in &self.formats {
            for run in &of.runs {
                let (found, truth) = (&run.candidate, &run.truth);
                let edges = &run.boundaries;
                let unscored = [("the truth", truth), ("the candidate", found)];
                let unscored: Vec<String> = (unscored.iter())
                    .filter_map(|(whose, one)| Some(format!("{whose}: {}", one.no_score.as_ref()?)))
                    .collect();
                let _ = writeln!(
                    text,
                    "| {} | {} | {}/{} | {}/{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {}/{} | {} | {} | {} |",
                    of.format,
                    run.seen,
                    found.held_read,
                    of.held,
                    found.wrong_refused,
                    of.wrong,
                    percent(apart(of, found)),
                    percent(found.saved_seen),
                    percent(found.saved_held),
                    bits(found.description_bits),
                    percent(truth.saved_seen),
                    percent(truth.saved_held),
                    bits(truth.description_bits),
                    percent(edges.precision),
                    percent(edges.recall),
                    percent(edges.f1),
                    percent(edges.exact),
                    if of.encoded { "yes" } else { "" },
                    truth.wrong_refused,
                    of.wrong,
                    if run.is_null { "yes" } else { "no" },
                    run.stopped,
                    cell(&unscored.join("; ")),
                );
            }
        }
        let _ = match self.sealed_opened {
            true => writeln!(
                text,
                "Means over all the formats: of the sealed battery nothing is told of any one format.\n"
            ),
            false => writeln!(text, "\nMeans by family, then over all the formats:\n"),
        };
        let _ = writeln!(text, "| Family | Formats | {head} |");
        let _ = writeln!(text, "|---|---|{rule}|");
        for mean in &self.means {
            let cell = |over: &Over| mean_cell(over, mean.formats);
            let whole = |over: &Over| match over.formats == mean.formats {
                true => bits(over.mean),
                false => format!("{} ({} of {})", bits(over.mean), over.formats, mean.formats),
            };
            let _ = writeln!(
                text,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                mean.family,
                mean.formats,
                mean.seen,
                cell(&mean.held_read),
                cell(&mean.wrong_refused),
                cell(&mean.told_apart),
                cell(&mean.saved_seen),
                cell(&mean.saved_held),
                whole(&mean.described),
                cell(&mean.truth_saved_seen),
                cell(&mean.truth_saved_held),
                whole(&mean.truth_described),
                cell(&mean.precision),
                cell(&mean.recall),
                cell(&mean.f1),
                cell(&mean.exact),
            );
        }
        self.figures(&mut text);
        if !self.encoded.is_empty() {
            let named = self.formats.iter().filter(|of| of.encoded);
            let named: Vec<&str> = named.map(|of| of.format.as_str()).collect();
            let named = match self.sealed_opened {
                true => "not named".to_string(),
                false => named.join(", "),
            };
            let _ = writeln!(
                text,
                "\nFormats with an encoded body: {}. The body of a field under a process or a layer is one field of the truth, and no boundary inside it is judged: what the truth reads there is in the stream that is decoded, not in the file. A candidate that says a length and then bytes has every boundary of such a format without finding what the body is, so their boundaries and fields are in no mean above. They are here, apart:\n",
                named
            );
            let _ = writeln!(
                text,
                "| Seen | Formats | Precision | Recall | F1 | Fields exact |"
            );
            let _ = writeln!(text, "|---|---|---|---|---|---|");
        }
        for one in &self.encoded {
            let cell = |over: &Over| mean_cell(over, one.formats);
            let _ = writeln!(
                text,
                "| {} | {} | {} | {} | {} | {} |",
                one.seen,
                one.formats,
                cell(&one.precision),
                cell(&one.recall),
                cell(&one.f1),
                cell(&one.exact),
            );
        }
        if !self.none.is_empty() {
            let _ = writeln!(
                text,
                "\nFiles of no format. A search sees the first files of a sort, and its best candidate is measured on the others of the sort, which it does not see. Structure that is found where there is none is a saving on those: \"False structure\" says how much, in a hundred of the bits of the null. A sort that is a control is not of no format: structure is expected there, and what is found is not counted as false.\n"
            );
            let _ = writeln!(
                text,
                "| Sort | Seen | Not seen | Read | Best is null | Saved, seen | Saved, not seen | False structure | Stopped by | Best candidate | No score |"
            );
            let _ = writeln!(text, "|---|---|---|---|---|---|---|---|---|---|---|");
        }
        for one in &self.none {
            let outline = one.outline.as_deref().unwrap_or("");
            let structure = match (one.control, one.false_structure()) {
                (true, _) => "control".to_string(),
                (false, Some(saved)) => format!("saves {}", fine(Some(saved))),
                (false, None) => "none".to_string(),
            };
            let _ = writeln!(
                text,
                "| {} | {} | {} | {}/{} | {} | {} | {} | {} | {} | {} | {} |",
                one.sort,
                one.seen,
                one.held,
                one.held_read,
                one.held,
                if one.is_null { "yes" } else { "no" },
                fine(one.saved_seen),
                fine(one.saved_held),
                structure,
                one.stopped,
                cell(outline),
                cell(one.no_score.as_deref().unwrap_or("")),
            );
        }
        self.given_up(&mut text);
        if !self.unpriced.is_empty() {
            let _ = writeln!(
                text,
                "\nThe truths that have no score: the scorer has no price for something that they say. Their files, their boundaries and their fields are measured as the others'; their bits show a dash, and are in no mean, nor are those of the candidates beside them.\n"
            );
            let _ = writeln!(text, "| Of | Why |");
            let _ = writeln!(text, "|---|---|");
        }
        for one in &self.unpriced {
            let _ = writeln!(text, "| {} | {} |", one.of, cell(&one.why));
        }
        if !self.failed.is_empty() {
            let _ = writeln!(text, "\nWhat gave nothing to measure:\n");
            let _ = writeln!(text, "| Of | Seen | Why |");
            let _ = writeln!(text, "|---|---|---|");
        }
        for one in &self.failed {
            let _ = writeln!(text, "| {} | {} | {} |", one.of, one.seen, cell(&one.why));
        }
        text
    }

    /// The formats whose truth has no price, each with what the scorer has
    /// none for: their bits are not measured. This is told, and is no
    /// failure of the run.
    pub fn no_price(&self) -> Vec<String> {
        let told = |one: &Unpriced| format!("{}: {}", one.of, one.why);
        self.unpriced.iter().map(told).collect()
    }

    /// What has no measure, each with why: a search that failed, a truth
    /// that refuses a file of its format, a best candidate that the scorer
    /// gave no score, though the search that named it asks the same scorer,
    /// a truth that has none for another reason than a price: an error of
    /// the scorer, or a file that it gave up on.
    /// A run that has any has not measured the battery whole.
    pub fn failures(&self) -> Vec<String> {
        let mut all = Vec::new();
        for of in &self.formats {
            for run in &of.runs {
                if let Some(why) = &run.candidate.no_score {
                    let (format, seen) = (&of.format, run.seen);
                    all.push(format!(
                        "{format}, {seen} seen: the best candidate has no score: {why}"
                    ));
                }
                let truth = &run.truth;
                if let (Some(why), false) = (&truth.no_score, is_price(truth.lack)) {
                    let (format, seen) = (&of.format, run.seen);
                    let lack = truth.lack.map_or("", Lack::says);
                    all.push(format!(
                        "{format}, {seen} seen: the truth has no score: {lack}: {why}"
                    ));
                }
            }
        }
        for one in &self.none {
            if let Some(why) = &one.no_score {
                let (sort, seen) = (&one.sort, one.seen);
                let place = if one.control { "control" } else { "none" };
                all.push(format!(
                    "{place}/{sort}, {seen} seen: the best candidate has no score: {why}"
                ));
            }
        }
        for one in &self.failed {
            let (of, seen, why) = (&one.of, one.seen, &one.why);
            all.push(format!("{of}, {seen} seen: {why}"));
        }
        all
    }
}

/// A text on one line of a table.
fn cell(text: &str) -> String {
    text.trim_end().replace('\n', "; ").replace('|', "\\|")
}
