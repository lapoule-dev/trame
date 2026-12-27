//! The evidence of descriptions on bytes that chance made.
//!
//! The evidence of a description on files promises something that can be
//! tried ([`trame_score::evidence`]): on bytes that chance made, that some
//! description has `k` bits of it or more happens once in `2^k` at most,
//! whichever is chosen and however. Here chance makes the bytes. The files
//! seen of a format keep their number and their lengths, other bytes are
//! put in them, [`DRAWS`] times, and the descriptions that the battery
//! measures are scored on them: the truth of the format, the best candidate
//! of the search on the files as they are, and every neighbour of the truth
//! ([`super::near`]), those that do not read the files seen among them,
//! since the bound is of every description.
//!
//! # Two draws, and what each is held against
//!
//! - [`Chance::Uniform`]: each byte is any of 256, whatever the others are.
//!   The bound of the evidence against bytes that are all as likely is
//!   proven of these, and of nothing else.
//! - [`Chance::Shuffled`]: the bytes of the files, shuffled over all of
//!   them. How often each byte comes is as it was, and nothing else is left.
//!   This is what a background of the frequencies of the files speaks of.
//!
//! A figure names the draw that its bound speaks of
//! ([`super::figures::Figure::chance`]), and only that pair can show a
//! fault. The other pairs are told and mean something else: a thousand
//! letters that are shuffled are still letters, and a description that says
//! that they are has thousands of bits of evidence against bytes that are
//! all as likely, rightly. What the first background gives on shuffled files
//! is what it gives for the frequencies alone.
//!
//! # What the counts say
//!
//! A background of the frequencies of the files gives `n` bytes `n H` bits,
//! where `H` is the entropy of these frequencies. A shuffle is one of the
//! orders of bytes whose counts are given, each as likely, and there are
//! fewer than `2^(n H)` of them. The mean of `2^evidence` over the orders,
//! summed over the descriptions, is then not one at most, but `2^(n H)` over
//! the number of orders: on shuffled files the evidence may pass its bound
//! by the logarithm of that ([`counts_say`]), which is what the counts say
//! by themselves. It is told beside the greatest evidence of a format, and
//! is taken off before the evidence is held against the bound: only what
//! passes both is a fault. Of bytes that are all as likely it is nothing.
//!
//! # What is counted
//!
//! A description that reads no file has no evidence, and is counted apart.
//! One that reads some is scored on these, and pays for saying which
//! ([`trame_score::Partial`]).
//!
//! In a draw, only the greatest evidence of the descriptions of a format is
//! taken: the bound holds for it as for one, since each description pays its
//! own bits, and the descriptions of one format on one draw are not
//! independent. The draws are, and so are the formats. Among `n` draws, the
//! count above `k` bits is held against a binomial law of `n` tries at
//! `2^-k`, which no true bound lets it exceed: [`surprise`] is the chance of
//! as many or more, by 5 bits, by 10 or by the greatest of all, times the
//! three ways that it was looked for. Below [`RARE`] it is a fault, named
//! with the description.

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

use super::figures::{FIGURES, Figure, Figures};
use super::format::parser;
use super::measure::{Lack, Reach, searched, where_read};
use super::near::{Change, neighbours};
use super::neighbours::{CLOCK, values};
use super::rng::{Rng, mix};
use super::run::{
    Failed, PANICKED, Sets, TWICE, Unpriced, files_of, formats, in_time, twice, words,
};
use super::table::Battery;

/// How many times chance makes the bytes of the files, in each way.
pub const DRAWS: usize = 20;

/// What the draws are made from, with the name of the format, the count of
/// files and the number of the draw.
pub const SEED: u64 = 0x6368_616e_6365;

/// The bits of evidence that are looked for.
pub const ABOVE: [u32; 3] = [0, 5, 10];

/// Below what chance an evidence is a fault of the scorer.
pub const RARE: f64 = 1e-3;

/// What is said of the sealed battery.
pub const NOT_SEALED: &str =
    "the scorer is tried on the battery that is worked on: the sealed one is not opened for it";

/// What an evidence is told of, over all the descriptions of a format.
pub const ANY: &str = "any description";
pub const TRUTH: &str = "the truth";
pub const CANDIDATE: &str = "the best candidate";

/// How chance makes the bytes of files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Chance {
    Uniform,
    Shuffled,
}

impl Chance {
    pub const ALL: [Chance; 2] = [Chance::Uniform, Chance::Shuffled];

    /// The word that a table has for it.
    pub fn name(self) -> &'static str {
        match self {
            Chance::Uniform => "uniform",
            Chance::Shuffled => "shuffled",
        }
    }

    /// As many files of the same lengths, with the bytes of a draw.
    pub fn files(self, files: &[&[u8]], seed: u64) -> Vec<Vec<u8>> {
        let mut rng = Rng::new(seed);
        let mut bytes = files.concat();
        match self {
            Chance::Uniform => {
                for byte in &mut bytes {
                    *byte = rng.below(256) as u8;
                }
            }
            Chance::Shuffled => {
                for at in (1..bytes.len()).rev() {
                    bytes.swap(at, rng.below(at as u64 + 1) as usize);
                }
            }
        }
        let mut rest = &bytes[..];
        let mut one = |file: &&[u8]| {
            let (one, more) = rest.split_at(file.len());
            rest = more;
            one.to_vec()
        };
        files.iter().map(&mut one).collect()
    }
}

/// The bits that the counts of the bytes of files say, all of them together:
/// how much longer the code of their frequencies is than what tells one
/// order of these bytes from the others.
pub fn counts_say(files: &[&[u8]]) -> f64 {
    let mut counts = [0usize; 256];
    for byte in files.iter().flat_map(|file| file.iter()) {
        counts[usize::from(*byte)] += 1;
    }
    let all: usize = counts.iter().sum();
    // The logarithm of the factorial of each number up to all.
    let mut factorial = vec![0.0; all + 1];
    for n in 1..=all {
        factorial[n] = factorial[n - 1] + (n as f64).log2();
    }
    let some = counts.iter().filter(|count| **count > 0);
    let code: f64 = some
        .map(|count| *count as f64 * (all as f64 / *count as f64).log2())
        .sum();
    let orders = factorial[all] - counts.iter().map(|count| factorial[*count]).sum::<f64>();
    // Below nothing by rounding only.
    f64::max(code - orders, 0.0)
}

/// The figures that a bound is stated of.
pub fn bounded() -> impl Iterator<Item = &'static Figure> {
    FIGURES.iter().filter(|figure| figure.chance.is_some())
}

/// What is asked of the measure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The counts of files seen.
    pub seen: Vec<usize>,
    /// The most candidates that the search verifies.
    pub budget: usize,
    /// How many formats are measured at the same time.
    pub jobs: NonZero<usize>,
    /// How long one format is measured at most, over all the counts.
    pub limit: Duration,
    /// One format alone.
    pub only: Option<String>,
}

/// A description that read a file in one draw at least.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct One {
    /// [`TRUTH`], [`CANDIDATE`], or the kind of the change of a neighbour.
    pub what: String,
    /// The field that was changed.
    pub at: String,
    /// How many files it read in each draw.
    pub read: Vec<usize>,
    /// Each figure in each draw: none where it read no file.
    pub figures: BTreeMap<String, Vec<Option<f64>>>,
}

/// The descriptions of a format on one way to draw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct On {
    pub seen: usize,
    pub drawn: Chance,
    /// The bits by which the evidence may pass its bound on such files
    /// ([`counts_say`]): nothing on bytes that are all as likely.
    pub counts_say: f64,
    /// How many descriptions were scored, by what they are.
    pub descriptions: BTreeMap<String, usize>,
    /// Those that read a file. The others read none in any draw.
    pub some: Vec<One>,
}

/// A format, and its descriptions on what chance made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Of {
    pub format: String,
    pub runs: Vec<On>,
}

/// One figure over some draws, one for each draw of each format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub what: String,
    pub seen: usize,
    pub drawn: Chance,
    pub figure: String,
    /// Whether the bound of the figure speaks of this draw.
    pub bound: bool,
    pub formats: usize,
    pub descriptions: usize,
    /// How many of these read no file in any draw.
    pub read_none: usize,
    /// How many draws there are, and in how many no description read a file.
    pub draws: usize,
    pub nothing: usize,
    /// The greatest evidence, and in how many draws the greatest of the draw
    /// is above each of [`ABOVE`].
    pub greatest: Option<f64>,
    pub above: [usize; 3],
    /// The chance of so much, at most, once what the counts say is taken off
    /// in each format.
    pub surprise: f64,
}

/// The greatest evidence of a format, by a figure whose bound speaks of the
/// draw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Most {
    pub format: String,
    pub seen: usize,
    pub drawn: Chance,
    pub figure: String,
    /// The description that has it.
    pub what: String,
    pub at: String,
    pub greatest: f64,
    /// By how much it may pass the bound.
    pub counts_say: f64,
    /// The chance of what the draws have, at most.
    pub surprise: f64,
}

/// Everything that a measure found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub battery: String,
    pub seen: Vec<usize>,
    pub budget: usize,
    pub draws: usize,
    pub seed: u64,
    pub time_limit_seconds: u64,
    /// What the descriptions have over all the formats, by what they are.
    pub lines: Vec<Line>,
    /// The greatest evidence of each format where a description read a file.
    pub most: Vec<Most>,
    /// What is above the bound by more than the draws explain.
    pub faults: Vec<String>,
    pub formats: Vec<Of>,
    /// The formats whose truth has no price: the candidate alone is there.
    pub unpriced: Vec<Unpriced>,
    pub failed: Vec<Failed>,
}

/// The chance that `n` tries at `p` give `least` or more.
pub fn tail(n: usize, p: f64, least: usize) -> f64 {
    // The logarithm of each term from the one before it.
    let mut term = n as f64 * (-p).ln_1p();
    let mut sum = 0.0;
    for count in 0..=n {
        if count >= least {
            sum += term.exp();
        }
        term += ((n - count) as f64 / (count + 1) as f64).ln() + p.ln() - (-p).ln_1p();
    }
    f64::min(sum, 1.0)
}

/// How likely it is, at most, that `draws` have as much evidence as these,
/// were the bound true: 1 of none.
pub fn surprise(greatest: &[Option<f64>]) -> f64 {
    let draws = greatest.len();
    let of = |bits: u32| {
        let above = greatest
            .iter()
            .flatten()
            .filter(|one| **one > f64::from(bits));
        tail(draws, (-f64::from(bits)).exp2(), above.count())
    };
    let most = greatest.iter().flatten().copied().max_by(f64::total_cmp);
    let most = most.map_or(1.0, |most| draws as f64 * (-most).exp2());
    f64::min(1.0, 3.0 * of(ABOVE[1]).min(of(ABOVE[2])).min(most))
}

/// The greatest of a figure in each draw, over some descriptions.
fn greatest<'a>(some: impl Iterator<Item = &'a One>, figure: &str) -> Vec<Option<f64>> {
    let mut greatest: Vec<Option<f64>> = vec![None; DRAWS];
    for one in some {
        let has = one.figures.get(figure).into_iter().flatten();
        for (most, has) in greatest.iter_mut().zip(has) {
            *most = match (*most, *has) {
                (Some(one), Some(other)) => Some(one.max(other)),
                (one, other) => one.or(other),
            };
        }
    }
    greatest
}

/// Evidences less some bits.
fn less(all: &[Option<f64>], bits: f64) -> Vec<Option<f64>> {
    all.iter().map(|one| Some((*one)? - bits)).collect()
}

/// One figure of the descriptions that are this, over the formats. None
/// when there is none.
fn line(formats: &[Of], what: &str, seen: usize, drawn: Chance, figure: &Figure) -> Option<Line> {
    let is = |name: &str| what == ANY || what == name;
    let mut line = Line {
        what: what.into(),
        seen,
        drawn,
        figure: figure.name.into(),
        bound: figure.chance == Some(drawn),
        formats: 0,
        descriptions: 0,
        read_none: 0,
        draws: 0,
        nothing: 0,
        greatest: None,
        above: [0; 3],
        surprise: 1.0,
    };
    let mut all: Vec<Option<f64>> = Vec::new();
    let mut past: Vec<Option<f64>> = Vec::new();
    for on in formats.iter().flat_map(|of| &of.runs) {
        let these = on.descriptions.iter().filter(|(name, _)| is(name));
        let count: usize = these.map(|(_, count)| count).sum();
        if (on.seen, on.drawn) != (seen, drawn) || count == 0 {
            continue;
        }
        let some = || on.some.iter().filter(|one| is(&one.what));
        line.formats += 1;
        line.descriptions += count;
        line.read_none += count - some().count();
        let these = greatest(some(), figure.name);
        past.extend(less(&these, on.counts_say));
        all.extend(these);
    }
    if line.formats == 0 {
        return None;
    }
    line.draws = all.len();
    line.nothing = all.iter().filter(|one| one.is_none()).count();
    line.greatest = all.iter().flatten().copied().max_by(f64::total_cmp);
    line.above = ABOVE.map(|bits| {
        let above = all.iter().flatten().filter(|one| **one > f64::from(bits));
        above.count()
    });
    line.surprise = surprise(&past);
    Some(line)
}

/// What the descriptions have over all the formats: all of them together,
/// then each kind of them, on each count of files seen, on each way to draw
/// and by each figure.
pub fn lines(formats: &[Of], seen: &[usize]) -> Vec<Line> {
    let on = formats.iter().flat_map(|of| &of.runs);
    let changes = Change::ALL.iter().map(|change| change.name());
    let mut whats = vec![ANY, TRUTH, CANDIDATE];
    whats.extend(changes.filter(|name| on.clone().any(|on| on.descriptions.contains_key(*name))));
    let mut lines = Vec::new();
    for what in whats {
        for seen in seen {
            for drawn in Chance::ALL {
                lines.extend(
                    bounded().filter_map(|figure| line(formats, what, *seen, drawn, figure)),
                );
            }
        }
    }
    lines
}

/// The greatest evidence of each format, by each figure on the draw that its
/// bound speaks of.
pub fn most(formats: &[Of]) -> Vec<Most> {
    let mut all = Vec::new();
    for (of, on) in (formats.iter()).flat_map(|of| of.runs.iter().map(move |on| (of, on))) {
        for figure in bounded().filter(|figure| figure.chance == Some(on.drawn)) {
            let has = |one: &One| {
                let has = one.figures.get(figure.name).into_iter().flatten().flatten();
                has.copied().max_by(f64::total_cmp)
            };
            let some = on.some.iter().filter_map(|one| Some((one, has(one)?)));
            let Some((one, greatest_of)) = some.max_by(|one, other| one.1.total_cmp(&other.1))
            else {
                continue;
            };
            let past = less(&greatest(on.some.iter(), figure.name), on.counts_say);
            all.push(Most {
                format: of.format.clone(),
                seen: on.seen,
                drawn: on.drawn,
                figure: figure.name.into(),
                what: one.what.clone(),
                at: one.at.clone(),
                greatest: greatest_of,
                counts_say: on.counts_say,
                surprise: surprise(&past),
            });
        }
    }
    all
}

/// What is above the bound by more than the counts and the draws explain, in
/// each format and over all of them, with the description that has the most.
pub fn faults(formats: &[Of], seen: &[usize]) -> Vec<String> {
    let rare = |most: &Most| {
        let Most {
            format,
            seen,
            figure,
            what,
            at,
            greatest,
            counts_say,
            surprise,
            ..
        } = most;
        let drawn = most.drawn.name();
        (*surprise < RARE).then(|| format!(
            "{format}, {seen} seen, {drawn}: {what} at {at} has {greatest:.1} bits of \"{figure}\", of which the counts say {counts_say:.1}, and the chance of what the draws have is {surprise:.1e} at most",
        ))
    };
    let mut faults: Vec<String> = most(formats).iter().filter_map(rare).collect();
    for line in lines(formats, seen) {
        if line.bound && line.what == ANY && line.surprise < RARE {
            faults.push(format!(
                "all the formats, {} seen, {}: {} of {} draws are above {} bits of \"{}\" and {} above {}, of which the chance is {:.1e} at most once what the counts say is taken off",
                line.seen, line.drawn.name(), line.above[1], line.draws, ABOVE[1], line.figure,
                line.above[2], ABOVE[2], line.surprise,
            ));
        }
    }
    faults
}

/// A description that is scored.
struct Description {
    what: &'static str,
    at: String,
    parser: Parser,
}

/// The descriptions of a format on the first files seen, and why its truth
/// has no price when it has none.
fn descriptions(
    files: &Sets,
    seen: &[&[u8]],
    reach: &Reach,
) -> Result<(Vec<Description>, Option<String>), String> {
    let of = |what: &'static str, at: &str, library: &Library| {
        let parser = parser(library).map_err(|why| format!("{what} gives no parser: {why}"))?;
        // What has no rule has none on any file.
        Ok::<_, String>(match where_read(&parser, &[]) {
            Ok(_) => Ok(Description {
                what,
                at: at.into(),
                parser,
            }),
            Err(no) if no.lack == Lack::Rule => Err(no.why),
            Err(no) => {
                return Err(format!(
                    "{what} has no score: {}: {}",
                    no.lack.says(),
                    no.why
                ));
            }
        })
    };
    let found = searched(seen, reach).map_err(|why| format!("the search failed: {why}"))?;
    let candidate = of(CANDIDATE, "", &in_time(found)?.best)?
        .map_err(|why| format!("the best candidate has no score: {why}"))?;
    let truth = match of(TRUTH, "", &files.truth)? {
        Ok(truth) => truth,
        Err(why) => return Ok((vec![candidate], Some(why))),
    };
    let values = values(&truth.parser, seen).map_err(|why| format!("the truth: {why}"))?;
    let mut all = vec![truth, candidate];
    for near in &neighbours(&files.truth, &values).0 {
        // One that names a field that the change took away is none.
        if let Ok(Ok(one)) = of(near.change.name(), &near.at, &near.library) {
            all.push(one);
        }
    }
    Ok((all, None))
}

/// The descriptions of a format on one way to draw.
fn on(
    all: &[Description],
    files: &[&[u8]],
    drawn: Chance,
    seed: u64,
    late: &dyn Fn() -> bool,
) -> Result<On, String> {
    let mut descriptions = BTreeMap::new();
    for one in all {
        *descriptions.entry(one.what.to_string()).or_default() += 1;
    }
    let mut some: Vec<One> = Vec::new();
    for one in all {
        some.push(One {
            what: one.what.into(),
            at: one.at.clone(),
            read: Vec::new(),
            figures: BTreeMap::new(),
        });
    }
    for draw in 0..DRAWS {
        let made = drawn.files(files, mix(seed, draw as u64));
        let made: Vec<&[u8]> = made.iter().map(|file| &file[..]).collect();
        for (one, has) in all.iter().zip(&mut some) {
            if late() {
                return Err(format!("{CLOCK}: {draw} of {DRAWS} draws were made"));
            }
            let score = where_read(&one.parser, &made);
            let score = score.map_err(|no| {
                format!("{} at {}: {}: {}", one.what, one.at, no.lack.says(), no.why)
            })?;
            let figures = score
                .as_ref()
                .map(|score| Figures::of(score, 0))
                .unwrap_or_default();
            has.read.push(score.map_or(0, |score| score.files));
            for figure in bounded() {
                let of = has.figures.entry(figure.name.into()).or_default();
                of.push(figures.get(figure.name));
            }
        }
    }
    some.retain(|one| one.read.iter().any(|read| *read > 0));
    let counts_say = match drawn {
        Chance::Uniform => 0.0,
        Chance::Shuffled => counts_say(files),
    };
    Ok(On {
        seen: files.len(),
        drawn,
        counts_say,
        descriptions,
        some,
    })
}

/// Tries the evidence of the descriptions of a battery that was written
/// under `out`, on what chance makes of the files seen.
pub fn measure(out: &Path, battery: Battery, asked: &Asked) -> Result<Document, String> {
    if battery == Battery::Sealed {
        return Err(NOT_SEALED.into());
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
    let reach = Reach {
        budget: asked.budget,
        threads: NonZero::<usize>::MIN,
    };
    let run_of = |name: &str, files: &Sets, seen: usize, late: &dyn Fn() -> bool| {
        let all = files.seen.bytes();
        let first = all.get(..seen);
        let first = first.ok_or(format!(
            "{} files are seen, and {seen} are asked for",
            all.len()
        ))?;
        let (all, unpriced) = descriptions(files, first, &reach)?;
        let seed = name
            .bytes()
            .fold(mix(SEED, seen as u64), |seed, byte| mix(seed, byte.into()));
        let on = |drawn| on(&all, first, drawn, mix(seed, drawn as u64), late);
        let runs: Result<Vec<On>, String> = Chance::ALL.into_iter().map(on).collect();
        Ok::<_, String>((runs?, unpriced))
    };
    // A format is measured on one thread, and all the counts of files seen
    // share its time.
    let one = |at: usize| {
        let name = &formats[at].0;
        let files = files_of(out, battery, name)?;
        let start = Instant::now();
        let late = || start.elapsed() >= asked.limit;
        let on = |seen: &usize| {
            let piece = || run_of(name, &files, *seen, &late);
            let done = catch_unwind(AssertUnwindSafe(piece));
            done.unwrap_or_else(|panic| Err(format!("{PANICKED}: {}", words(&*panic))))
        };
        Ok::<_, String>(asked.seen.iter().map(on).collect::<Vec<_>>())
    };
    let (mut of, mut unpriced, mut failed) = (Vec::<Of>::new(), Vec::<Unpriced>::new(), Vec::new());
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
        let mut runs = Vec::new();
        for (seen, done) in asked.seen.iter().zip(done) {
            match done {
                Ok((on, no_price)) => {
                    runs.extend(on);
                    // Said once for a format, whatever the count of files.
                    let said = unpriced.last().is_some_and(|last| last.of == *format);
                    if let Some(why) = no_price.filter(|_| !said) {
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
        if !runs.is_empty() {
            of.push(Of {
                format: format.clone(),
                runs,
            });
        }
        ControlFlow::Continue(())
    });
    if let Some(why) = broken {
        return Err(why);
    }
    Ok(Document {
        battery: battery.name().into(),
        seen: asked.seen.clone(),
        budget: asked.budget,
        draws: DRAWS,
        seed: SEED,
        time_limit_seconds: asked.limit.as_secs(),
        lines: lines(&of, &asked.seen),
        most: most(&of),
        faults: faults(&of, &asked.seen),
        formats: of,
        unpriced,
        failed,
    })
}

impl Document {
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

    /// The document as tables for people.
    pub fn table(&self) -> String {
        let mut text = String::new();
        let _ = writeln!(
            text,
            "Battery `{}`. The bytes of the files seen of each format are made by chance, {} times in each of two ways, from the seed {:#x}: \"uniform\", each byte any of 256; \"shuffled\", the bytes of the files, shuffled over all of them. The truth, the best candidate of a search of {} candidates at most, and the neighbours of the truth are scored on the files that they read of these. In each draw the greatest evidence of the descriptions of the line is taken. \"Read none\" counts the descriptions that read no file in any draw, and \"Nothing\" the draws in which none of them read one: there is no evidence there. Above {}, {} and {} bits, a bound that is true allows a share of 1, 1/32 and 1/1024 of the draws. It speaks of one of the two ways, which is marked: a number on another line is no fault. \"Chance\" is that of so much, at most, were the bound true. On shuffled files the evidence may pass its bound by what the counts of the bytes say, which is beside the greatest evidence of each format, and is taken off before the chance is told.\n",
            self.battery, self.draws, self.seed, self.budget, ABOVE[0], ABOVE[1], ABOVE[2],
        );
        let _ = writeln!(
            text,
            "| Descriptions | Seen | Drawn | Figure | Bound | Formats | Scored | Read none | Draws | Nothing | Greatest | Above {} | Above {} | Above {} | Chance |\n|{}",
            ABOVE[0],
            ABOVE[1],
            ABOVE[2],
            "---|".repeat(15)
        );
        for line in &self.lines {
            let most = line
                .greatest
                .map_or("-".into(), |most| format!("{most:.1}"));
            let (bound, chance) = match line.bound {
                true => ("yes", format!("{:.1e}", line.surprise)),
                false => ("no", "-".into()),
            };
            let [zero, five, ten] = line.above;
            let _ = writeln!(
                text,
                "| {} | {} | {} | {} | {bound} | {} | {} | {} | {} | {} | {most} | {zero} | {five} | {ten} | {chance} |",
                line.what,
                line.seen,
                line.drawn.name(),
                line.figure,
                line.formats,
                line.descriptions,
                line.read_none,
                line.draws,
                line.nothing,
            );
        }
        if !self.most.is_empty() {
            let _ = writeln!(
                text,
                "\nThe greatest evidence of each format in {} draws, where a description read a file:\n\n| Format | Seen | Drawn | Figure | Greatest | The counts say | Description | Field | Chance |\n|{}",
                self.draws,
                "---|".repeat(9)
            );
        }
        for most in &self.most {
            let _ = writeln!(
                text,
                "| {} | {} | {} | {} | {:.1} | {:.1} | {} | {} | {:.1e} |",
                most.format,
                most.seen,
                most.drawn.name(),
                most.figure,
                most.greatest,
                most.counts_say,
                most.what,
                most.at,
                most.surprise,
            );
        }
        let mut list = |title: &str, all: Vec<String>| {
            if !all.is_empty() {
                let _ = writeln!(text, "\n{title}\n\n- {}", all.join("\n- "));
            }
        };
        list(
            "Above the bound by more than the draws explain:",
            self.faults.clone(),
        );
        list(
            "No price of the truth, whose best candidate alone is measured:",
            self.no_price(),
        );
        list("Not measured:", self.failures());
        text
    }
}
