//! How the files of a format tell a description from its truth.
//!
//! A file tells two descriptions apart when one accepts it and the other
//! refuses it ([`super::format::accepted`]). Nothing here asks what a
//! description says, nor what it costs: a neighbour of the truth
//! ([`super::near`]) is told from it by two sorts of files, each of which
//! can tell it in one direction only.
//!
//! - **Files of the format**, which the truth accepts, all of them. A
//!   neighbour that refuses one is **tighter**: it says something that is
//!   not so of the format.
//! - **Wrong files** ([`super::wrong`]), which the truth refuses, all of
//!   them. A neighbour that accepts one is **looser**: the truth says
//!   something that it does not say.
//!
//! A neighbour may be both. One that is neither is told by no file: it
//! accepts the files of the format that were written, seen and kept out,
//! and as many more as the generator of the format gives in [`DRAWN`]
//! tries, and refuses every wrong file. It may still say something else
//! than the truth, of files that are rarer than that: a share of the files
//! of the format above `3 / n` would have shown itself among `n` with 19
//! chances in 20. The wrong files are a hundred changes of some sorts, and
//! not all that a format refuses.

use std::num::NonZero;

use serde::{Deserialize, Serialize};
use trame_cli::Parser;

use super::format::{Format, HELD, SEEN, Unread, accepted};
use super::rng::Rng;

/// How many times the generator of a format is asked for a file more than
/// those that were written.
pub const DRAWN: usize = 100;

/// How the files tell a description from the truth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Told {
    /// By no file.
    Same,
    /// It accepts a wrong file, and every file of the format.
    Looser,
    /// It refuses a file of the format, and every wrong file.
    Tighter,
    /// It accepts a wrong file and refuses a file of the format.
    Both,
    /// The engine gave up on a file, and no other file tells what that one
    /// would have.
    Unknown,
}

impl Told {
    pub const ALL: [Told; 5] = [
        Told::Same,
        Told::Looser,
        Told::Tighter,
        Told::Both,
        Told::Unknown,
    ];

    /// The word that a table has for it.
    pub fn name(self) -> &'static str {
        match self {
            Told::Same => "told by no file",
            Told::Looser => "looser",
            Told::Tighter => "tighter",
            Told::Both => "both",
            Told::Unknown => "not known",
        }
    }
}

/// Whether some file is so, and whether nobody knows it of one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Any {
    pub so: bool,
    pub unknown: bool,
}

impl Any {
    /// Goes through files until one is so.
    fn among<'a>(
        mut self,
        files: impl IntoIterator<Item = &'a [u8]>,
        so: impl Fn(&[u8]) -> Option<bool>,
    ) -> Any {
        for file in files {
            if self.so {
                break;
            }
            match so(file) {
                Some(so) => self.so = so,
                None => self.unknown = true,
            }
        }
        self
    }

    fn known(self) -> Option<bool> {
        match (self.so, self.unknown) {
            (true, _) => Some(true),
            (false, false) => Some(false),
            (false, true) => None,
        }
    }
}

/// How files tell a description from the truth: `refused` is what is known
/// already of the files of the format, `real` the others of them, and
/// `wrong` the wrong files.
pub fn told<'a>(
    with: &Parser,
    refused: Any,
    real: impl IntoIterator<Item = &'a [u8]>,
    wrong: impl IntoIterator<Item = &'a [u8]>,
) -> Told {
    let accepts = |file: &[u8]| match accepted(with, file) {
        Ok(_) => Some(true),
        Err(Unread::Refused(_)) => Some(false),
        Err(Unread::GaveUp(_)) => None,
    };
    let tighter = refused.among(real, |file| accepts(file).map(|accepts| !accepts));
    let looser = Any::default().among(wrong, accepts);
    match (tighter.known(), looser.known()) {
        (Some(false), Some(false)) => Told::Same,
        (Some(false), Some(true)) => Told::Looser,
        (Some(true), Some(false)) => Told::Tighter,
        (Some(true), Some(true)) => Told::Both,
        _ => Told::Unknown,
    }
}

/// The files that the generator of a format gives in [`DRAWN`] tries, after
/// those that are written of it. A try that gives no file, or one that the
/// truth does not accept, is a fault of the generator, and none of them.
pub fn drawn(format: &Format) -> Vec<Vec<u8>> {
    let more = SEEN + HELD..SEEN + HELD + DRAWN;
    let file = |index: usize| {
        let file = format.file(index).ok()?;
        format.leaves(&file).is_ok().then_some(file)
    };
    more.filter_map(file).collect()
}

/// How many times the formats are drawn again for the interval of a share,
/// and the seed of the draws.
pub const RESAMPLES: usize = 10_000;
pub const RESAMPLED: u64 = 0x626f_6f74;

/// The least count of formats that a share says something of: with fewer,
/// even shares that are all 1 do not tell a mean of a half from the mean
/// of the formats that could have been drawn, at 95 in a hundred
/// ([`Share::least_sure`]).
pub const FORMATS: usize = 6;

/// A share that each of some formats has, over all of them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Share {
    pub formats: NonZero<usize>,
    /// The mean of the shares: each format counts once, however many
    /// neighbours it has.
    pub mean: f64,
    /// The interval of the mean at 95 in a hundred, by bootstrap over the
    /// formats: as many are drawn among them, each as likely each time,
    /// [`RESAMPLES`] times, and the interval leaves out the 25 thousandths
    /// of the means that are the least and as many that are the most.
    ///
    /// It says how the mean moves with the formats that were drawn, and
    /// nothing of those that were not: of a few formats that agree, it is
    /// one point.
    pub least: f64,
    pub most: f64,
    /// The interval that holds at 95 in a hundred for any shares of so many
    /// formats that are drawn independently, whatever they are and however
    /// few: every mean `q` such that `n` times the divergence between the
    /// mean that was found and `q` is `ln 40` at most (Hoeffding, 1963,
    /// theorem 1). It is the wider of the two, and the one that is right
    /// where the formats are few.
    pub least_sure: f64,
    pub most_sure: f64,
}

/// How surprising a mean has to be, on one side, to leave the interval that
/// always holds: the logarithm of 2 over 0.05.
const SURPRISE: f64 = 3.688_879_454_113_936;

/// The divergence between two chances.
fn divergence(of: f64, from: f64) -> f64 {
    let part = |of: f64, from: f64| match of > 0.0 {
        true => of * (of / from).ln(),
        false => 0.0,
    };
    part(of, from) + part(1.0 - of, 1.0 - from)
}

/// The means of as many of these as they are, each drawn among all of them,
/// [`RESAMPLES`] times: the least first.
fn resampled(shares: &[f64]) -> Vec<f64> {
    let mut rng = Rng::new(RESAMPLED);
    let of = shares.len() as u64;
    let mean = |_| {
        let some = shares.iter().map(|_| shares[rng.below(of) as usize]);
        some.sum::<f64>() / shares.len() as f64
    };
    let mut means: Vec<f64> = (0..RESAMPLES).map(mean).collect();
    means.sort_by(f64::total_cmp);
    means
}

impl Share {
    /// From the share of each format, from 0 to 1: none of no format.
    pub fn of(shares: &[f64]) -> Option<Share> {
        let formats = NonZero::new(shares.len())?;
        let mean = shares.iter().sum::<f64>() / shares.len() as f64;
        let mean = mean.clamp(0.0, 1.0);
        let allowed = SURPRISE / shares.len() as f64;
        // From the mean to the end, the divergence only grows.
        let far = |end: f64| {
            let (mut inside, mut outside) = (mean, end);
            for _ in 0..60 {
                let half = (inside + outside) / 2.0;
                match divergence(mean, half) <= allowed {
                    true => inside = half,
                    false => outside = half,
                }
            }
            inside
        };
        let means = resampled(shares);
        let out = RESAMPLES * 25 / 1000;
        Some(Share {
            formats,
            mean,
            least: means[out],
            most: means[RESAMPLES - 1 - out],
            least_sure: far(0.0),
            most_sure: far(1.0),
        })
    }

    /// Whether the mean may be said to be above a half: the least of its
    /// interval is, and there are formats enough ([`FORMATS`]).
    pub fn is_most(&self) -> bool {
        self.formats.get() >= FORMATS && self.least > 0.5
    }
}
