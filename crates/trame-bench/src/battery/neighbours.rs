//! The truth of each format of a battery against its neighbours
//! ([`super::near`]): on the files seen, does what is true score more than
//! what is almost true?
//!
//! What scores the most has to be what is closest to the truth. The
//! measure of a search ([`super::run`]) shows it on what the search finds;
//! this shows it with no search, on descriptions that are each one change
//! away from the truth.
//!
//! Those that read every file seen are kept ([`super::format::found`]): a
//! search would have them for candidates. The others are counted by what
//! became of them. For each that is kept, the truth is ahead or behind, in
//! bits, by each figure of the scorer that ranks ([`super::figures`]).
//!
//! The truth is not ahead of all of them, and that is told as it is: a
//! truth may say more than the files show, and a rule of the scorer may be
//! wrong. Both are seen in the same table, by the kind of the change.
//!
//! The result is one document, the same on any number of threads, which
//! says nothing of the time or of the machine. Of the sealed battery it
//! holds what is over several formats and nothing of any one.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::num::NonZero;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use trame_cli::{Parser, batch};
use trame_score::Files;

use super::figures::{Figure, Figures, Stands, ranking};
use super::format::{Unread, found, not_own, parser, read};
use super::measure::{Lack, scored};
use super::near::{Change, Neighbour, Seen as Values, neighbours};
use super::run::{
    ALL, Failed, NO_PRICE, PANICKED, SEALED_FORMAT, SEALED_WHOLE, Sets, TWICE, Unpriced, files_of,
    formats, twice, words,
};
use super::table::Battery;

/// How long the neighbours of one format are measured, over all the counts
/// of files seen, when nothing is said.
pub const LIMIT: Duration = Duration::from_secs(600);

/// What is said first of a format that the clock stopped.
pub const CLOCK: &str = "the neighbours were stopped by the clock";

/// What is asked of the measure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The counts of files seen.
    pub seen: Vec<usize>,
    /// How many formats are measured at the same time.
    pub jobs: NonZero<usize>,
    /// How long one format is measured at most. What a format that reaches
    /// it had by then is not the same on another machine: the count of
    /// files seen where it stops is in no table, and is told as a failure,
    /// with those after it.
    pub limit: Duration,
    /// One format alone.
    pub only: Option<String>,
}

/// A neighbour that reads every file seen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Near {
    /// The kind of the change ([`Change::name`]).
    pub change: String,
    /// The field that is changed, by its path in the truth.
    pub at: String,
    /// How many of the files kept out it reads.
    pub held_read: usize,
    /// How many of them the engine or the scorer gave up on: whether it
    /// reads them is not known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub held_gave_up: usize,
    /// How far the truth is ahead of it by each figure, in bits: below 0
    /// where it is behind, and nothing when the scorer gave no score.
    pub ahead: Figures,
    /// Why it gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_score: Option<String>,
    /// What it lacks, as a kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lack: Option<Lack>,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// What became of the neighbours of one kind that a truth has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tried {
    /// How many were made.
    pub made: usize,
    /// How many are no description: what is left names a field that the
    /// change took away.
    pub no_description: usize,
    /// How many do not read a file seen.
    pub not_read: usize,
    /// How many read those that the engine did not give up on, which is one
    /// at least.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gave_up: usize,
}

/// The neighbours of a truth on a count of files seen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub seen: usize,
    /// By the kind of the change.
    pub tried: BTreeMap<String, Tried>,
    /// How many more there were, that were not made.
    pub more: usize,
    pub near: Vec<Near>,
}

/// The neighbours of the truth of a format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Of {
    pub format: String,
    pub family: String,
    /// How many files are kept out.
    pub held: usize,
    pub runs: Vec<Run>,
}

/// The neighbours of one kind on a count of files seen, over all the
/// formats.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    /// The kind of the change, or [`ALL`].
    pub change: String,
    pub seen: usize,
    /// How many formats have a neighbour of the kind.
    pub formats: usize,
    pub tried: Tried,
    /// How many read every file seen and have no score.
    pub no_score: usize,
    /// How many read every file seen and have one.
    pub kept: usize,
    /// How the truth stands to those, by each figure.
    pub stands: BTreeMap<String, Stands>,
}

/// The measure of the neighbours of the truths of a battery.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub battery: String,
    /// Whether the battery is the sealed one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sealed_opened: bool,
    pub seen: Vec<usize>,
    /// How long a format is measured at most: one that reached it says so,
    /// among what could not be measured.
    pub time_limit_seconds: u64,
    /// The formats whose truth has a score. None of the sealed battery.
    pub formats: Vec<Of>,
    /// Over all the formats, by the kind of the change and by the count of
    /// files seen, then all the changes together.
    pub kinds: Vec<Kind>,
    /// The formats whose truth has no price: nothing is measured there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpriced: Vec<Unpriced>,
    /// What could not be measured.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<Failed>,
}

/// What the files seen have in each field of a truth.
fn values(truth: &Parser, seen: &[&[u8]]) -> Result<Values, Unread> {
    let mut values = Values::new();
    for file in seen {
        for leaf in read(truth, file)? {
            let bytes = &file[leaf.start as usize..leaf.end as usize];
            values.entry(leaf.path).or_default().insert(bytes.to_vec());
        }
    }
    Ok(values)
}

/// What a neighbour is on files, by the kind that a table counts it as.
enum Is {
    NoDescription,
    NotRead,
    GaveUp,
    Near(Near),
}

fn is(neighbour: &Neighbour, truth: &Figures, files: &Files<'_>) -> Is {
    let Ok(with) = parser(&neighbour.library) else {
        return Is::NoDescription;
    };
    // The scorer reads each file as the engine does and makes it again, and
    // stops at the first one seen that is not so: the files are read a
    // second time only for what it does not tell.
    let score = scored(&neighbour.library, files);
    let near = |held_read: usize, held_gave_up: usize| Near {
        change: neighbour.change.name().into(),
        at: neighbour.at.clone(),
        held_read,
        held_gave_up,
        // Every file kept out is in the score, those it does not read too.
        ahead: (score.as_ref())
            .map(|score| truth.ahead_of(&Figures::of(score, 0)))
            .unwrap_or_default(),
        lack: score.as_ref().err().map(|no| no.lack),
        no_score: score.as_ref().err().map(|no| no.why.clone()),
    };
    match &score {
        Ok(score) => return Is::Near(near(score.held.possible, score.held.gave_up)),
        Err(no) if no.lack == Lack::File => return Is::NotRead,
        Err(_) => {}
    }
    let mut gave_up = false;
    for file in files.seen {
        match found(&with, file) {
            Ok(_) => {}
            Err(Unread::Refused(_)) => return Is::NotRead,
            Err(Unread::GaveUp(_)) => gave_up = true,
        }
    }
    if gave_up {
        return Is::GaveUp;
    }
    let (mut held_read, mut held_gave_up) = (0, 0);
    for file in files.held {
        match found(&with, file) {
            Ok(_) => held_read += 1,
            Err(Unread::Refused(_)) => {}
            Err(Unread::GaveUp(_)) => held_gave_up += 1,
        }
    }
    Is::Near(near(held_read, held_gave_up))
}

/// What one count of files seen of a format gives.
enum Done {
    Run(Run),
    Unpriced(String),
}

/// The neighbours of a truth on the first files seen of its format, until
/// the clock says that it is late.
fn run_of(files: &Sets, seen: usize, late: &dyn Fn() -> bool) -> Result<Done, String> {
    let all = files.seen.bytes();
    let seen_files = all.get(..seen).ok_or(format!(
        "{} files are seen, and {seen} are asked for",
        all.len()
    ))?;
    let held = files.held.bytes();
    let truth = parser(&files.truth).map_err(|why| format!("the truth gives no parser: {why}"))?;
    if let Some(why) = not_own(&truth, seen_files.iter().chain(&held)) {
        return Err(why);
    }
    let on = Files {
        seen: seen_files,
        held: &held,
    };
    let score = match scored(&files.truth, &on) {
        Ok(score) => Figures::of(&score, 0),
        Err(no) if no.lack == Lack::Rule => return Ok(Done::Unpriced(no.why)),
        Err(no) => {
            let (lack, why) = (no.lack.says(), no.why);
            return Err(format!("the truth has no score: {lack}: {why}"));
        }
    };
    let values = values(&truth, seen_files).map_err(|why| why.to_string())?;
    let (all, more) = neighbours(&files.truth, &values);
    let mut run = Run {
        seen,
        tried: BTreeMap::new(),
        more,
        near: Vec::new(),
    };
    for (at, neighbour) in all.iter().enumerate() {
        if late() {
            return Err(format!("{CLOCK}: {at} of {} were measured", all.len()));
        }
        let tried = run.tried.entry(neighbour.change.name().into());
        let tried = tried.or_default();
        tried.made += 1;
        match is(neighbour, &score, &on) {
            Is::NoDescription => tried.no_description += 1,
            Is::NotRead => tried.not_read += 1,
            Is::GaveUp => tried.gave_up += 1,
            Is::Near(near) => run.near.push(near),
        }
    }
    Ok(Done::Run(run))
}

/// Measures the neighbours of the truths of a battery that was written
/// under `out`.
pub fn measure(out: &Path, battery: Battery, asked: &Asked) -> Result<Document, String> {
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
    let unread = |why: String| match battery {
        Battery::Sealed => format!("{SEALED_FORMAT} is not read as it was written"),
        Battery::Development => why,
    };
    let mut of: Vec<Of> = Vec::new();
    for (name, family, _) in &formats {
        let files = files_of(out, battery, name).map_err(unread)?;
        of.push(Of {
            format: name.clone(),
            family: family.clone(),
            held: files.held.files.len(),
            runs: Vec::new(),
        });
    }
    // A format is measured on one thread, on each count of files seen in
    // turn, and all of them share its time.
    let one = |at: usize| -> Result<Vec<Result<Done, String>>, String> {
        let files = files_of(out, battery, &formats[at].0).map_err(unread)?;
        let start = Instant::now();
        let late = || start.elapsed() >= asked.limit;
        let on = |seen: &usize| {
            let piece = || run_of(&files, *seen, &late);
            let done = catch_unwind(AssertUnwindSafe(piece));
            done.unwrap_or_else(|panic| Err(format!("{PANICKED}: {}", words(&*panic))))
        };
        Ok(asked.seen.iter().map(on).collect())
    };
    let (mut unpriced, mut failed): (Vec<Unpriced>, Vec<Failed>) = (Vec::new(), Vec::new());
    let mut broken = None;
    batch::in_order(formats.len(), asked.jobs, one, |at, done| {
        let format = &formats[at].0;
        let done = match done {
            Ok(done) => done,
            Err(why) => {
                broken = Some(why);
                return ControlFlow::Break(());
            }
        };
        for (seen, done) in asked.seen.iter().zip(done) {
            match done {
                Ok(Done::Run(run)) => of[at].runs.push(run),
                // Said once for a format, whatever the count of files seen.
                Ok(Done::Unpriced(why)) => {
                    if unpriced.last().is_none_or(|last| last.of != *format) {
                        unpriced.push(Unpriced {
                            of: format.clone(),
                            why,
                        });
                    }
                }
                Err(why) => failed.push(Failed {
                    of: format.clone(),
                    seen: *seen,
                    why,
                }),
            }
        }
        ControlFlow::Continue(())
    });
    if let Some(why) = broken {
        return Err(why);
    }
    of.retain(|of| !of.runs.is_empty());
    let document = Document {
        battery: battery.name().into(),
        sealed_opened: battery == Battery::Sealed,
        seen: asked.seen.clone(),
        time_limit_seconds: asked.limit.as_secs(),
        kinds: kinds(&of, &asked.seen),
        formats: of,
        unpriced,
        failed,
    };
    Ok(match battery {
        Battery::Sealed => document.sealed(),
        Battery::Development => document,
    })
}

/// The neighbours by the kind of the change and by the count of files
/// seen, then those of all the kinds.
pub fn kinds(formats: &[Of], seen: &[usize]) -> Vec<Kind> {
    let names = Change::ALL.iter().map(|change| change.name());
    let mut kinds = Vec::new();
    for change in names.chain([ALL]) {
        for seen in seen {
            let is = |name: &str| change == ALL || change == name;
            let runs = || {
                let runs = formats.iter().flat_map(|of| &of.runs);
                runs.filter(|run| run.seen == *seen)
            };
            let mut tried = Tried::default();
            let mut of = 0;
            for run in runs() {
                let these = run.tried.iter().filter(|(name, _)| is(name));
                let before = tried.made;
                for (_, some) in these {
                    tried.made += some.made;
                    tried.no_description += some.no_description;
                    tried.not_read += some.not_read;
                    tried.gave_up += some.gave_up;
                }
                of += usize::from(tried.made > before);
            }
            if tried.made == 0 {
                continue;
            }
            let near = || {
                let near = runs().flat_map(|run| &run.near);
                near.filter(|near| is(&near.change))
            };
            let priced: Vec<&Figures> = near()
                .filter(|near| near.no_score.is_none())
                .map(|near| &near.ahead)
                .collect();
            kinds.push(Kind {
                change: change.into(),
                seen: *seen,
                formats: of,
                tried,
                no_score: near().filter(|near| near.no_score.is_some()).count(),
                kept: priced.len(),
                stands: Stands::all(priced.iter().copied()),
            });
        }
    }
    kinds
}

impl Document {
    /// What is told of the sealed battery: what is over several formats.
    /// No line of a format, no field, and no kind that one format alone
    /// has, which would be that format.
    pub fn sealed(mut self) -> Document {
        self.formats.clear();
        self.kinds.retain(|kind| kind.formats > 1);
        for one in &mut self.unpriced {
            (one.of, one.why) = (SEALED_FORMAT.into(), NO_PRICE.into());
        }
        for one in &mut self.failed {
            one.of = SEALED_FORMAT.into();
            let why = one.why.split(':').next().unwrap_or_default();
            one.why = why.into();
        }
        self.sealed_opened = true;
        self
    }

    /// The formats whose truth has no price, each with what the scorer has
    /// none for.
    pub fn no_price(&self) -> Vec<String> {
        let told = |one: &Unpriced| format!("{}: {}", one.of, one.why);
        self.unpriced.iter().map(told).collect()
    }

    /// What could not be measured, each with why.
    pub fn failures(&self) -> Vec<String> {
        let told = |one: &Failed| format!("{}, {} seen: {}", one.of, one.seen, one.why);
        self.failed.iter().map(told).collect()
    }

    /// The document as a table for people.
    pub fn table(&self) -> String {
        let mut text = String::new();
        if self.sealed_opened {
            let _ = writeln!(text, "The sealed battery was opened.\n");
        }
        let _ = writeln!(
            text,
            "Battery `{}`. A neighbour is a description made from the truth of a format by one change. Of the formats that have one of a kind: \"Made\" counts them; \"No description\" those that name a field that the change took away; \"Not read\" those that do not read a file seen; \"Given up on\" those of which that is not known, since the engine gave up on one; \"No score\" those that the scorer gives none, for the reasons that are listed below; \"Kept\" the others, which the truth is set against by each figure of the scorer. A format is measured during {} seconds at most: one that reaches it is listed with what gave nothing to measure, and is in no count. A neighbour that says as much of the files as the truth in fewer words is ahead of it, and is counted as the others are. The figures: {}.\n",
            self.battery,
            self.time_limit_seconds,
            ranking()
                .map(|figure| format!("\"{}\" is {}", figure.name, figure.says))
                .collect::<Vec<_>>()
                .join("; ")
        );
        let names = |of: &str| -> String {
            let name = |figure: &Figure| format!(" {of}{} |", figure.name);
            ranking().map(name).collect()
        };
        let figures = ranking().count();
        let _ = writeln!(
            text,
            "The share of the neighbours kept that the truth is ahead of, in a hundred, by each figure:\n\n| Change | Seen | Formats | Made | No description | Not read | Given up on | No score | Kept |{}\n|{}",
            names(""),
            "---|".repeat(9 + figures)
        );
        for kind in &self.kinds {
            let _ = write!(
                text,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                kind.change,
                kind.seen,
                kind.formats,
                kind.tried.made,
                kind.tried.no_description,
                kind.tried.not_read,
                kind.tried.gave_up,
                kind.no_score,
                kind.kept,
            );
            for figure in ranking() {
                let stands = kind.stands.get(figure.name).copied().unwrap_or_default();
                let _ = write!(text, " {} |", share(&stands));
            }
            text.push('\n');
        }
        let _ = writeln!(
            text,
            "\nThe others: how many have the figure of the truth, how many are ahead of it, and the median of the bits by which these are:\n\n| Change | Seen | Kept |{}\n|{}",
            ranking()
                .map(|figure| format!(" {}: same | behind | by |", figure.name))
                .collect::<String>(),
            "---|".repeat(3 + 3 * figures)
        );
        for kind in &self.kinds {
            let _ = write!(text, "| {} | {} | {} |", kind.change, kind.seen, kind.kept);
            for figure in ranking() {
                let stands = kind.stands.get(figure.name).copied().unwrap_or_default();
                let by = bits(stands.behind_by);
                let _ = write!(text, " {} | {} | {by} |", stands.same, stands.behind);
            }
            text.push('\n');
        }
        if !self.sealed_opened {
            self.lacks(&mut text);
            self.furthest(&mut text);
        }
        if !self.unpriced.is_empty() {
            let _ = writeln!(
                text,
                "\nThe truths that have no score, and whose neighbours are not made:\n\n| Of | Why |\n|---|---|"
            );
        }
        for one in &self.unpriced {
            let _ = writeln!(text, "| {} | {} |", one.of, one.why.replace('|', "\\|"));
        }
        if !self.failed.is_empty() {
            let _ = writeln!(
                text,
                "\nWhat gave nothing to measure:\n\n| Of | Seen | Why |\n|---|---|---|"
            );
        }
        for one in &self.failed {
            let why = one.why.replace('|', "\\|");
            let _ = writeln!(text, "| {} | {} | {why} |", one.of, one.seen);
        }
        text
    }

    /// Why some neighbours have no score, and how many have files kept out
    /// that were given up on: nothing when there is none.
    fn lacks(&self, text: &mut String) {
        let near = || {
            let runs = self.formats.iter().flat_map(|of| &of.runs);
            runs.flat_map(|run| run.near.iter().map(|near| (run.seen, near)))
        };
        let mut lacks: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for (_, near) in near() {
            if let Some(why) = &near.no_score {
                let lack = near.lack.map_or("", Lack::says);
                *lacks.entry((lack, why)).or_default() += 1;
            }
        }
        if !lacks.is_empty() {
            let _ = writeln!(
                text,
                "\nWhy neighbours have no score, over every count of files seen:\n\n| What | Why | Neighbours |\n|---|---|---|"
            );
        }
        for ((lack, why), count) in lacks {
            let _ = writeln!(text, "| {lack} | {} | {count} |", why.replace('|', "\\|"));
        }
        for seen in &self.seen {
            let of = near().filter(|(at, near)| at == seen && near.held_gave_up > 0);
            let files: Vec<usize> = of.map(|(_, near)| near.held_gave_up).collect();
            if !files.is_empty() {
                let _ = writeln!(
                    text,
                    "\nWith {seen} files seen, {} neighbours have files kept out that were given up on, {} in all: they save nothing under these, and whether they are read is not known.",
                    files.len(),
                    files.iter().sum::<usize>()
                );
            }
        }
    }

    /// The neighbours that are the furthest ahead of their truth, by each
    /// figure, of each kind and count of files seen.
    fn furthest(&self, text: &mut String) {
        let names: String = (ranking().map(|figure| format!(" {} |", figure.name))).collect();
        let _ = writeln!(
            text,
            "\nThe neighbour that is the furthest ahead of the truth by each figure, of each kind, with the bits by which the truth is ahead of it, below 0 where it is behind:\n\n| Change | Seen | Furthest by | Format | Field | Held read |{names}\n|{}",
            "---|".repeat(6 + ranking().count())
        );
        for change in Change::ALL {
            for seen in &self.seen {
                let runs = self.formats.iter().flat_map(|of| {
                    let runs = of.runs.iter().filter(|run| run.seen == *seen);
                    runs.map(move |run| (of, run))
                });
                let all: Vec<(&Of, &Near)> = runs
                    .flat_map(|(of, run)| run.near.iter().map(move |near| (of, near)))
                    .filter(|(_, near)| near.change == change.name())
                    .collect();
                for figure in ranking() {
                    let by = |near: &Near| near.ahead.get(figure.name).unwrap_or_default();
                    let least = (all.iter()).min_by(|one, other| by(one.1).total_cmp(&by(other.1)));
                    let Some((of, near)) = least.filter(|(_, near)| by(near) < 0.0) else {
                        continue;
                    };
                    let _ = write!(
                        text,
                        "| {} | {seen} | {} | {} | {} | {}/{} |",
                        near.change, figure.name, of.format, near.at, near.held_read, of.held,
                    );
                    for figure in ranking() {
                        let _ = write!(text, " {} |", bits(near.ahead.get(figure.name)));
                    }
                    text.push('\n');
                }
            }
        }
    }
}

/// The share of the others that a truth is ahead of, as so many in a
/// hundred, or a dash of none.
fn share(stands: &Stands) -> String {
    match stands.others() {
        0 => "-".into(),
        others => format!("{:.1}", 100.0 * stands.ahead as f64 / others as f64),
    }
}

/// Some bits with a digit after the point, or a dash for none.
fn bits(bits: Option<f64>) -> String {
    let text = bits.map_or_else(|| "-".into(), |bits| format!("{bits:.1}"));
    match text.as_str() {
        "-0.0" => "0.0".into(),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use trame_core::model::{Library, Type};

    use super::*;
    use crate::battery::say::{num, ty, user, when};

    /// A description that reads a number, then a type that has no end when
    /// the number is zero.
    fn endless(number: &str) -> Library {
        let fields = vec![num("a", number), when(user("b", "loops"), "a == 0")];
        Library::alone(Type {
            types: vec![ty("loops", vec![user("c", "loops")])],
            ..ty("t", fields)
        })
    }

    /// A neighbour that the engine gives up on for a file seen is not one
    /// that does not read it, and the files kept out that it gives up on
    /// are counted beside those that are read.
    #[test]
    fn what_is_given_up_on_is_neither_read_nor_not_read() {
        let neighbour = |number: &str| Neighbour {
            change: Change::Order,
            at: "t/a".into(),
            library: endless(number),
        };
        let on = |number: &str, seen: &[&[u8]], held: &[&[u8]]| {
            is(
                &neighbour(number),
                &Figures::default(),
                &Files { seen, held },
            )
        };
        assert!(matches!(on("u1", &[b"\x01", b"\0"], &[]), Is::GaveUp));
        // One file that is not read is enough to know.
        let seen: [&[u8]; 2] = [b"\0", b"\x01\x01"];
        assert!(matches!(on("u1", &seen, &[]), Is::NotRead));
        let held: [&[u8]; 4] = [b"\x02", b"\0", b"\x03", b"no"];
        let Is::Near(near) = on("u1", &[b"\x01"], &held) else {
            panic!("a neighbour that reads the file seen");
        };
        assert_eq!((near.held_read, near.held_gave_up), (2, 1));
        assert_eq!((near.no_score, near.lack), (None, None));
    }
}
