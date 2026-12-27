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
//! # How the result is read
//!
//! This was written before the measure of the battery was made. One table
//! had been seen by then, that of the format `sized_1_131` alone with an
//! earlier scorer, to check how it is laid out: there the truth was behind
//! neighbours that join two fields and some that take the values seen for a
//! rule, so what is said below of these was not written blind.
//!
//! **What is counted.** For each figure, the share of its neighbours that
//! the truth of a format is ahead of, and the share that is ahead of the
//! truth; those that have as much as the truth are in neither. A format
//! counts once in a mean, whatever the number of its neighbours: the
//! formats are the independent draws, and the neighbours of one are not,
//! which share its truth and its files. The interval is that of the mean
//! over the formats, at 95 in a hundred, by bootstrap: the formats that
//! have such a neighbour are drawn again [`RESAMPLES`] times
//! ([`Share::least`]). It is one point where a few formats agree, which
//! would say more than they show: of five that all have the truth ahead,
//! the mean may still be 48 in a hundred. The document has beside it an
//! interval that holds for any number of them ([`Share::least_sure`]). The
//! formats whose truth has no price are in none of this, and are listed.
//!
//! **What may be said.** By a figure, against a kind of neighbour and on a
//! count of files seen:
//!
//! - the truth is ahead when the least of the interval of the first share is
//!   above a half and [`FORMATS`] formats at least have such a neighbour, and
//!   behind when that is so of the second share ([`Share::is_most`]). The
//!   table marks it;
//! - anything else says nothing, and is told as nothing;
//! - a table has many intervals, and one in twenty may be wrong. A kind
//!   that is behind on one count of files only is looked at in the
//!   document, neighbour by neighbour, before anything is made of it;
//! - two figures are compared on the same neighbours. That their intervals
//!   overlap does not say that they are the same.
//!
//! **What a truth that is behind means** depends on how the files tell the
//! neighbour from the truth ([`super::told`]), and so the shares are told
//! apart by that, over all the kinds and then by kind:
//!
//! - *told by no file*: the neighbour accepts every file of the format that
//!   was written, seen and kept out, and every one that its generator gives
//!   in [`DRAWN`] tries more, and refuses every wrong file. The files do
//!   not show what the truth says more, or that it says it better. A truth
//!   that is behind one of these is **no error of the scorer**, which sees
//!   files and nothing else; it is behind by the words that it takes. Such
//!   neighbours are never taken out of the shares of a kind: they are also
//!   given apart;
//! - *looser*: it accepts a wrong file, and no file of the format tells it.
//!   What the truth says more is so of every file, and that it always holds
//!   is all that the files seen show of it. On few files, a truth that is
//!   behind may only not have paid for its words yet. On the most files
//!   that are seen, it says that what holds in all of them is worth less
//!   than what it takes to say it: this is where an error of the scorer is
//!   looked for first;
//! - *tighter*: it refuses a file of the format, so that what it says more
//!   is not so. It may be nearly so: a generator draws few numbers evenly,
//!   and a field that seldom has another value than those seen has a
//!   structure that the truth does not say. The files kept out tell the two
//!   apart. Where the neighbour is ahead on the files seen and on those
//!   kept out, it has found such a structure, and a truth that is behind it
//!   is no error. Where it is ahead on the files seen and behind on those
//!   kept out, an accident of the files seen was taken for a rule and has
//!   not paid for how it was chosen: for the evidence, which is there not
//!   to be had by accident, that is an error of the scorer;
//! - *both* is read as *tighter*, and *not known* is not read.
//!
//! The result is one document, the same on any number of threads, which
//! says nothing of the time or of the machine. Of the sealed battery it
//! holds what is over several formats and nothing of any one, not even as
//! what is left when the others are taken from the whole.

use std::any::Any as Panic;
use std::cell::{OnceCell, RefCell};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::num::NonZero;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use trame_cli::{Parser, batch};
use trame_core::model::Library;
use trame_score::Files;

use super::figures::{Figures, Stands, ranking};
use super::format::{Unread, found, not_own, parser, read};
use super::measure::{Lack, scored};
use super::near::{Change, DRAW, MOST, Neighbour, Seen as Values, neighbours};
use super::run::{
    ALL, Failed, NO_PRICE, PANICKED, SEALED_FORMAT, SEALED_WHOLE, Sets, TWICE, Unpriced, files_of,
    formats, twice, words,
};
use super::table::Battery;
use super::told::{Any, DRAWN, FORMATS, RESAMPLED, RESAMPLES, Share, Told, drawn, told};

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

/// How the files of a format tell its neighbours from its truth, each
/// neighbour once, whatever the counts of files seen that it is met on.
struct Telling<'a> {
    seen: Vec<&'a [u8]>,
    wrong: Vec<&'a [u8]>,
    /// What the generator of the format gives beside what was written, or
    /// why it gives none: asked for once, and only of a truth that is
    /// measured.
    draw: &'a dyn Fn() -> Result<Vec<Vec<u8>>, String>,
    drawn: OnceCell<Result<Vec<Vec<u8>>, String>>,
    known: RefCell<Vec<(Library, Told)>>,
}

impl Telling<'_> {
    fn drawn(&self) -> Result<&[Vec<u8>], String> {
        match self.drawn.get_or_init(self.draw) {
            Ok(drawn) => Ok(drawn),
            Err(why) => Err(format!("no file of the format is drawn: {why}")),
        }
    }

    /// How a neighbour is told, that reads the first `seen` files seen and
    /// so many of the `held` files kept out.
    fn told(
        &self,
        library: &Library,
        with: &Parser,
        (seen, held): (usize, usize),
        near: &Near,
        drawn: &[Vec<u8>],
    ) -> Told {
        let mut known = self.known.borrow_mut();
        if let Some((_, told)) = known.iter().find(|(one, _)| one == library) {
            return *told;
        }
        let refused = Any {
            so: near.held_read + near.held_gave_up < held,
            unknown: near.held_gave_up > 0,
        };
        let drawn = drawn.iter().map(|file| &file[..]);
        let real = self.seen[seen..].iter().copied().chain(drawn);
        let told = told(with, refused, real, self.wrong.iter().copied());
        known.push((library.clone(), told));
        told
    }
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
    /// How the files of the format tell it from the truth: all of them, and
    /// not only those of this count of files seen. Nothing when there is no
    /// score, since it is then in no share.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<Told>,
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
    /// How many files of the format, beside those that were written, tell
    /// a neighbour from the truth: what [`DRAWN`] tries give.
    pub drawn: usize,
    pub runs: Vec<Run>,
}

/// The neighbours of one kind on a count of files seen, over all the
/// formats.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    /// The kind of the change, or [`ALL`].
    pub change: String,
    /// How the files tell the neighbours of the line: nothing for all of
    /// them, however they are told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<Told>,
    pub seen: usize,
    /// How many formats have a neighbour of the kind.
    pub formats: usize,
    /// What became of all that were made. Those that do not read the files
    /// seen are told by them, and are on no line by how files tell them.
    pub tried: Tried,
    /// How many read every file seen and have no score.
    pub no_score: usize,
    /// How many read every file seen and have one.
    pub kept: usize,
    /// How many formats have one of those.
    pub kept_formats: usize,
    /// Over these formats, the share of the neighbours of a format that its
    /// truth is ahead of, and the share that is ahead of it, by each figure.
    pub ahead: BTreeMap<String, Share>,
    pub behind: BTreeMap<String, Share>,
    /// How the truth stands to all of those together, by each figure.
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
    /// The most neighbours of one kind that are made of a truth, and the
    /// seed that they are drawn from when there are more.
    pub most: usize,
    pub seed: u64,
    /// How many times the generator of a format is asked for one file more.
    pub tries: usize,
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
pub(super) fn values(truth: &Parser, seen: &[&[u8]]) -> Result<Values, Unread> {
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

fn is(
    neighbour: &Neighbour,
    truth: &Figures,
    files: &Files<'_>,
    told: impl Fn(&Parser, &Near) -> Option<Told>,
) -> Is {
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
        told: None,
        lack: score.as_ref().err().map(|no| no.lack),
        no_score: score.as_ref().err().map(|no| no.why.clone()),
    };
    match &score {
        Ok(score) => {
            let mut near = near(score.held.possible, score.held.gave_up);
            near.told = told(&with, &near);
            return Is::Near(near);
        }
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
fn run_of(
    files: &Sets,
    seen: usize,
    telling: &Telling<'_>,
    late: &dyn Fn() -> bool,
) -> Result<Done, String> {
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
    let drawn = telling.drawn()?;
    let given = (seen, held.len());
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
        let library = &neighbour.library;
        let told =
            |with: &Parser, near: &Near| Some(telling.told(library, with, given, near, drawn));
        match is(neighbour, &score, &on, told) {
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
    let entries = battery.entries();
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
            drawn: 0,
            runs: Vec::new(),
        });
    }
    // The files that the generator of a format gives beside those that were
    // written, when it is still the one that they were written by.
    let more = |name: &str, files: &Sets| -> Result<Vec<Vec<u8>>, String> {
        let entry = entries.iter().find(|entry| entry.name() == name);
        let format = entry.ok_or("no generator of the battery has its name")?;
        let format = format.format().map_err(|why| why.to_string())?;
        match format.truth == files.truth {
            true => Ok(drawn(&format)),
            false => Err("its generator has another truth than the one that was written".into()),
        }
    };
    // A format is measured on one thread, and all the counts of files seen
    // share its time. The most files come first: what they told of a
    // neighbour is not asked again.
    let mut order: Vec<usize> = (0..asked.seen.len()).collect();
    order.sort_by_key(|at| Reverse(asked.seen[*at]));
    let one = |at: usize| -> Result<(usize, Vec<Result<Done, String>>), String> {
        let name = &formats[at].0;
        let files = files_of(out, battery, name).map_err(unread)?;
        let start = Instant::now();
        let late = || start.elapsed() >= asked.limit;
        let draw = || more(name, &files);
        let telling = Telling {
            seen: files.seen.bytes(),
            wrong: files.wrong.bytes(),
            draw: &draw,
            drawn: OnceCell::new(),
            known: RefCell::default(),
        };
        let mut done: Vec<(usize, Result<Done, String>)> = Vec::new();
        for at in &order {
            let piece = || run_of(&files, asked.seen[*at], &telling, &late);
            let one = catch_unwind(AssertUnwindSafe(piece));
            let panicked =
                |panic: Box<dyn Panic + Send>| Err(format!("{PANICKED}: {}", words(&*panic)));
            done.push((*at, one.unwrap_or_else(panicked)));
        }
        done.sort_by_key(|(at, _)| *at);
        let count = telling
            .drawn
            .get()
            .map(|drawn| drawn.as_ref().map_or(0, Vec::len));
        let done = done.into_iter().map(|(_, done)| done).collect();
        Ok((count.unwrap_or_default(), done))
    };
    let (mut unpriced, mut failed): (Vec<Unpriced>, Vec<Failed>) = (Vec::new(), Vec::new());
    let mut broken = None;
    batch::in_order(formats.len(), asked.jobs, one, |at, done| {
        let format = &formats[at].0;
        let done = match done {
            Ok((drawn, done)) => {
                of[at].drawn = drawn;
                done
            }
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
        most: MOST,
        seed: DRAW,
        tries: DRAWN,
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

/// The neighbours of a line of the tables: those of a kind of change, or of
/// all, that the files tell so, or however they are told. None when there
/// is none.
fn line(formats: &[Of], change: &str, how: Option<Told>, seen: usize) -> Option<Kind> {
    let is = |name: &str| change == ALL || change == name;
    let mut kind = Kind {
        change: change.into(),
        told: how,
        seen,
        formats: 0,
        tried: Tried::default(),
        no_score: 0,
        kept: 0,
        kept_formats: 0,
        ahead: BTreeMap::new(),
        behind: BTreeMap::new(),
        stands: BTreeMap::new(),
    };
    let mut kept: Vec<Vec<&Figures>> = Vec::new();
    for run in formats.iter().flat_map(|of| &of.runs) {
        if run.seen != seen {
            continue;
        }
        let before = kind.tried.made;
        for (_, some) in run.tried.iter().filter(|(name, _)| is(name)) {
            kind.tried.made += some.made;
            kind.tried.no_description += some.no_description;
            kind.tried.not_read += some.not_read;
            kind.tried.gave_up += some.gave_up;
        }
        let so = |near: &&Near| is(&near.change) && (how.is_none() || near.told == how);
        let near: Vec<&Near> = run.near.iter().filter(so).collect();
        kind.formats += usize::from(match how {
            None => kind.tried.made > before,
            Some(_) => !near.is_empty(),
        });
        let priced = near.iter().filter(|near| near.no_score.is_none());
        let priced: Vec<&Figures> = priced.map(|near| &near.ahead).collect();
        kind.no_score += near.len() - priced.len();
        kind.kept += priced.len();
        if !priced.is_empty() {
            kept.push(priced);
        }
    }
    if kind.formats == 0 {
        return None;
    }
    if how.is_some() {
        kind.tried = Tried::default();
    }
    kind.kept_formats = kept.len();
    kind.stands = Stands::all(kept.iter().flatten().copied());
    let of_each: Vec<BTreeMap<String, Stands>> = (kept.iter())
        .map(|near| Stands::all(near.iter().copied()))
        .collect();
    for figure in ranking() {
        let share = |of: fn(&Stands) -> usize| {
            let stands = of_each.iter().filter_map(|all| all.get(figure.name));
            let some = stands.filter(|stands| stands.others() > 0);
            let shares: Vec<f64> = some
                .map(|stands| of(stands) as f64 / stands.others() as f64)
                .collect();
            Share::of(&shares)
        };
        let name = || figure.name.to_string();
        if let Some(ahead) = share(|stands| stands.ahead) {
            kind.ahead.insert(name(), ahead);
        }
        if let Some(behind) = share(|stands| stands.behind) {
            kind.behind.insert(name(), behind);
        }
    }
    Some(kind)
}

/// The neighbours by the kind of the change and by the count of files
/// seen, then those of all the kinds; then the same by how the files tell
/// them from the truth.
pub fn kinds(formats: &[Of], seen: &[usize]) -> Vec<Kind> {
    let names = || Change::ALL.iter().map(|change| change.name()).chain([ALL]);
    let how = [None].into_iter().chain(Told::ALL.map(Some));
    let lines = how.flat_map(|how| names().map(move |name| (how, name)));
    let on = |(how, name)| (seen.iter()).filter_map(move |seen| line(formats, name, how, *seen));
    lines.flat_map(on).collect()
}

impl Document {
    /// What is told of the sealed battery: what is over several formats, and
    /// no line of a format nor any field.
    ///
    /// The lines of a table are parts of a whole that is told too. Where one
    /// of them is of one format alone, taking the others from the whole
    /// would give that format: none of the parts is then told, and the whole
    /// is. Of how the files tell the neighbours of each kind of change, a
    /// part of a part, nothing is.
    pub fn sealed(mut self) -> Document {
        self.formats.clear();
        let alone = |kind: &Kind| kind.formats == 1 || kind.kept_formats == 1;
        let by_change = |kind: &Kind| kind.change != ALL && kind.told.is_none();
        let by_told = |kind: &Kind| kind.change == ALL && kind.told.is_some();
        let mut told = Vec::new();
        for kind in &self.kinds {
            let parts = |of: &dyn Fn(&Kind) -> bool| {
                let mut parts = self.kinds.iter().filter(|part| part.seen == kind.seen);
                of(kind) && !parts.any(|part| of(part) && alone(part))
            };
            let whole = kind.change == ALL && kind.told.is_none() && !alone(kind);
            if whole || parts(&by_change) || parts(&by_told) {
                told.push(kind.clone());
            }
        }
        self.kinds = told;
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
            "Battery `{}`. A neighbour is a description made from the truth of a format by one change, {} of a kind at most of a truth, drawn from the seed {:#x} where there are more. Of the formats that have one of a kind: \"Made\" counts them; \"No description\" those that name a field that the change took away; \"Not read\" those that do not read a file seen; \"Given up on\" those of which that is not known, since the engine gave up on one; \"No score\" those that the scorer gives none, for the reasons that are listed below; \"Kept\" the others, which the truth is set against by each figure of the scorer. A format is measured during {} seconds at most: one that reaches it is listed with what gave nothing to measure, and is in no count.\n",
            self.battery, self.most, self.seed, self.time_limit_seconds,
        );
        let figures: Vec<String> = ranking()
            .map(|figure| format!("\"{}\" is {}", figure.name, figure.says))
            .collect();
        let _ = writeln!(
            text,
            "A share is a mean over the formats, each of which counts once, in a hundred, with its interval at 95 in a hundred: the formats are drawn independently, and the neighbours of one are not. \"Ahead\" is the share of the neighbours of a format that its truth is above, \"behind\" the share that is above the truth; those that have as much are in neither. The interval is by bootstrap: the formats are drawn again {} times, from the seed {:#x}. A truth is said to be ahead, or behind, where the least of the interval is above 50 and {} formats at least are in it, which a star marks; nothing is said elsewhere. The figures: {}.\n",
            RESAMPLES,
            RESAMPLED,
            FORMATS,
            figures.join("; ")
        );
        let _ = writeln!(
            text,
            "How the files tell a neighbour from the truth: it is \"tighter\" when it refuses a file of the format, seen, kept out or among those that its generator gives in {} tries more; \"looser\" when it accepts a wrong file, which the truth refuses; and \"told by no file\" when it does neither. A truth that is behind one of these last is behind what the files do not tell from it, which is no error of the scorer.\n",
            self.tries
        );
        let _ = writeln!(text, "What was made, by the kind of the change:\n");
        let _ = writeln!(
            text,
            "| Change | Seen | Formats | Made | No description | Not read | Given up on | No score | Kept |"
        );
        let _ = writeln!(text, "|{}", "---|".repeat(9));
        for kind in self.kinds.iter().filter(|kind| kind.told.is_none()) {
            let _ = writeln!(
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
        }
        self.shares(&mut text, "\nBy the kind of the change:", |kind| {
            kind.told.is_none()
        });
        self.shares(
            &mut text,
            "\nThe same neighbours, by how the files tell them from the truth:",
            |kind| kind.told.is_some() && kind.change == ALL,
        );
        self.shares(
            &mut text,
            "\nBy the kind of the change and by how the files tell them:",
            |kind| kind.told.is_some() && kind.change != ALL,
        );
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

    /// The shares of some lines, by each figure: that of the neighbours that
    /// the truth is ahead of, then that of those that are ahead of it with
    /// the median of the bits by which they are, over all of them.
    fn shares(&self, text: &mut String, title: &str, of: impl Fn(&Kind) -> bool) {
        let kinds: Vec<&Kind> = self.kinds.iter().filter(|kind| of(kind)).collect();
        if kinds.is_empty() {
            return;
        }
        let names: String = ranking()
            .map(|figure| {
                let name = figure.name;
                format!(" {name}: ahead | behind | by |")
            })
            .collect();
        let _ = writeln!(
            text,
            "{title}\n\n| Change | Told | Seen | Formats | Kept |{names}\n|{}",
            "---|".repeat(5 + 3 * ranking().count())
        );
        for kind in kinds {
            let _ = write!(
                text,
                "| {} | {} | {} | {} | {} |",
                kind.change,
                kind.told.map_or("all", Told::name),
                kind.seen,
                kind.kept_formats,
                kind.kept
            );
            for figure in ranking() {
                let by = kind.stands.get(figure.name).and_then(|all| all.behind_by);
                let _ = write!(
                    text,
                    " {} | {} | {} |",
                    share(kind.ahead.get(figure.name)),
                    share(kind.behind.get(figure.name)),
                    bits(by)
                );
            }
            text.push('\n');
        }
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
            "\nThe neighbour that is the furthest ahead of the truth by each figure, of each kind, with the bits by which the truth is ahead of it, below 0 where it is behind:\n\n| Change | Told | Seen | Furthest by | Format | Field | Held read |{names}\n|{}",
            "---|".repeat(7 + ranking().count())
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
                        "| {} | {} | {seen} | {} | {} | {} | {}/{} |",
                        near.change,
                        near.told.map_or("-", Told::name),
                        figure.name,
                        of.format,
                        near.at,
                        near.held_read,
                        of.held,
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

/// A share in a hundred with its interval, or a dash of no format.
fn share(share: Option<&Share>) -> String {
    match share {
        None => "-".into(),
        Some(share) => {
            let [mean, least, most] =
                [share.mean, share.least, share.most].map(|share| (100.0 * share).round());
            let star = if share.is_most() { " *" } else { "" };
            format!("{mean} ({least} to {most}){star}")
        }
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
    use trame_core::model::Type;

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
            let files = Files { seen, held };
            is(&neighbour(number), &Figures::default(), &files, |_, _| None)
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
