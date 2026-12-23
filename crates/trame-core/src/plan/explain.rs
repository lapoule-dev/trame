//! Where a run stopped, for an input that does not match.
//!
//! [`run_explained`] is the reference engine's run, watched. It gives the
//! answer of [`run`](super::run) and, when that answer is that the input
//! does not match, **the furthest place reached and why the run could not
//! go on there**. It is the slow path, asked for after the fact.
//!
//! - An operation that cannot go on by itself is a failure: a leaf that
//!   does not match, a switch with no case, a length that does not fit, a
//!   repetition with no count that does not move, a
//!   [`Op::Sub`](super::Op::Sub) that is not used up, a position that is in
//!   no stream. An operation that fails because one it holds failed adds
//!   nothing.
//! - Failures that were caught count too: of all those met, the ones at the
//!   furthest position are kept, as an ordered-choice parser does. The
//!   position is where the failing operation stands, except for a run of
//!   bytes that meets a byte it does not take: that byte's.
//! - A repetition of any number of rounds that stops because its body
//!   matched without moving is noted, though it may go on to match: it is
//!   often why what follows does not.
//! - What fails under [`Op::Not`](super::Op::Not) is how it matches and
//!   does not count. Its own failure, that its body matched, does.
//! - What fails under [`Op::Ahead`](super::Op::Ahead) or
//!   [`Op::Also`](super::Op::Also) counts as anywhere else, at its
//!   position, though these do not move.
//! - [`Op::At`](super::Op::At) reads somewhere else, where a position says
//!   nothing of how far the run went. When its body matches, what failed
//!   in it is forgotten. When it fails, what failed in it is kept before
//!   anything met elsewhere, however far that was.
//! - The body of an [`Op::Decode`](super::Op::Decode) reads in a stream of
//!   its own, and is told as that of an `Op::At` is. Bytes that cannot be
//!   decoded are a failure where they start, and bytes that cannot be made
//!   ([`Op::Make`](super::Op::Make)) one where the operation stands.
//!   [`Stopped::stream`] is the stream the run stopped in.

use super::function::Functions;
use super::reader::Left;
use super::run::{Bounds, Error, Parsed, Ran, Ready, Watch, run_watched};
use super::{ByteSet, Plan, Stream, Undecoded, Unmade};
use std::ops::Range;

/// The most failures told for one place.
pub const TRIES: usize = 8;

/// One field on the way to a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Index into [`Plan::fields`].
    pub field: u32,
    /// How many fields were found before this one in the field that holds
    /// it: in a repeated field, which element this is.
    pub nth: usize,
}

/// Why an operation could not go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The bytes are not this constant.
    NotBytes(Vec<u8>),
    /// The byte is not one of the set.
    NotInSet(ByteSet),
    /// The view, or the input, ends too soon: so many bytes were wanted
    /// and so many were left.
    Short { wanted: u64, left: u64 },
    /// More rounds asked for than there are bytes left, where each takes
    /// one at least.
    Rounds { rounds: u64, left: u64 },
    /// A length or a number of rounds that is negative.
    BadLength(i64),
    /// A check that does not hold.
    Check,
    /// A switch with no case for this number.
    NoCase(i64),
    /// A repetition with no count whose body matched without moving.
    Stuck,
    /// Something read at a position that is not in the stream being read:
    /// from `pos`, in a view that ends at `end`, which are not in any other
    /// stream of the run either. `field` is the first field that would have
    /// been read there, when the operation says one.
    Outside {
        pos: i64,
        end: i64,
        field: Option<u32>,
    },
    /// The same where the view would end in another stream of the run than
    /// the one being read: `stream` is its addresses, from its first byte
    /// to its end, and `pos` is not one of them, or comes after `end`.
    /// `made` says whether its bytes were made ([`Stream::is_made`]).
    OutsideAnother {
        pos: i64,
        end: i64,
        stream: Range<u64>,
        made: bool,
        field: Option<u32>,
    },
    /// So many bytes are left where the view should end.
    Left(u64),
    /// What must not be there was found.
    Excluded,
    /// Bytes that could not be decoded.
    Undecoded(Undecoded),
    /// Bytes that could not be made.
    Unmade(Unmade),
}

/// One way the run could not go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Try {
    /// The fields being read, outermost first.
    pub fields: Vec<Step>,
    /// The field last read before that, inside the innermost of those.
    pub after: Option<Step>,
    pub why: Reason,
}

/// Where a run stopped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stopped {
    /// The position: an address, in the input or in a stream of the run.
    pub at: usize,
    /// The stream that address is in, when it is not in the input: it
    /// says where it starts and which bytes it was decoded from, if any.
    pub stream: Option<Stream>,
    /// What could not go on there, each once, in the order met: at least
    /// one, at most [`TRIES`].
    pub tries: Vec<Try>,
}

/// Runs a plan with the reference engine, as [`run`](super::run) does, and
/// says, when the input does not match, where the run stopped.
pub fn run_explained(
    plan: &Plan,
    input: &[u8],
) -> (Result<Option<Parsed>, Error>, Option<Stopped>) {
    run_explained_with(plan, input, &Functions::new())
}

/// As [`run_explained`], with the functions that the plan names.
pub fn run_explained_with(
    plan: &Plan,
    input: &[u8],
    functions: &Functions,
) -> (Result<Option<Parsed>, Error>, Option<Stopped>) {
    let bounds = Bounds {
        functions,
        ..Bounds::usual(input)
    };
    told(run_watched(plan, input, bounds, Told::new()), input)
}

impl Ready {
    /// As [`Ready::run_inside`], and says where the run stopped, as
    /// [`run_explained`] does.
    pub fn run_explained_inside(
        &self,
        input: &[u8],
        functions: &Functions,
        left: &mut Left,
    ) -> (Result<Option<Parsed>, Error>, Option<Stopped>) {
        let ran = self.watched_inside(input, functions, left, Told::new());
        told(ran, input)
    }
}

/// What a run answered, and where it stopped when that is no match.
fn told(ran: Ran<Told>, input: &[u8]) -> (Result<Option<Parsed>, Error>, Option<Stopped>) {
    let stopped = matches!(ran.answer, Ok(None)).then(|| {
        let mut stopped = ran.watch.best.stopped;
        // Streams stand in the order of their addresses, past the input.
        let after = (ran.streams).partition_point(|stream| stream.start <= stopped.at as u64);
        stopped.stream = match stopped.at > input.len() {
            true => after.checked_sub(1).map(|index| ran.streams[index].clone()),
            false => None,
        };
        stopped
    });
    (ran.answer, stopped)
}

/// The furthest failures met so far.
#[derive(Default)]
struct Best {
    /// They were met in an [`Op::At`](super::Op::At) that failed: nothing
    /// met elsewhere takes their place.
    away: bool,
    stopped: Stopped,
}

impl Best {
    /// Takes in what failed in an `At` that did not match.
    fn take(&mut self, mut other: Best) {
        if other.stopped.tries.is_empty() {
            return;
        }
        other.away = true;
        let place = |best: &Best| (!best.stopped.tries.is_empty(), best.away, best.stopped.at);
        if place(&other) > place(self) {
            *self = other;
        } else if place(&other) == place(self) {
            for one in other.stopped.tries {
                if self.stopped.tries.len() < TRIES && !self.stopped.tries.contains(&one) {
                    self.stopped.tries.push(one);
                }
            }
        }
    }
}

/// A field being read, and what was found in it so far.
struct Open {
    step: Step,
    found: Found,
}

/// How many fields were found in another, and the last of them.
#[derive(Clone, Copy, Default)]
struct Found {
    count: usize,
    last: Option<u32>,
}

impl Found {
    fn last(self) -> Option<Step> {
        let step = |field| Step {
            field,
            nth: self.count - 1,
        };
        self.last.map(step)
    }
}

/// What a run tells.
struct Told {
    /// What was found outside every field.
    root: Found,
    open: Vec<Open>,
    /// How many [`Op::Not`](super::Op::Not) the run is under.
    muted: usize,
    best: Best,
}

impl Told {
    fn new() -> Told {
        Told {
            root: Found::default(),
            open: Vec::new(),
            muted: 0,
            best: Best::default(),
        }
    }

    /// What was found in the field being read.
    fn found(&mut self) -> &mut Found {
        match self.open.last_mut() {
            Some(open) => &mut open.found,
            None => &mut self.root,
        }
    }
}

impl Watch for Told {
    type Mark = Found;
    type Aside = Best;

    fn mark(&self) -> Found {
        self.open.last().map_or(self.root, |open| open.found)
    }

    fn back(&mut self, mark: Found) {
        *self.found() = mark;
    }

    fn enter(&mut self, field: u32) {
        let nth = self.found().count;
        self.open.push(Open {
            step: Step { field, nth },
            found: Found::default(),
        });
    }

    fn leave(&mut self, matched: bool) {
        let Some(open) = self.open.pop() else { return };
        if matched {
            let found = self.found();
            found.count += 1;
            found.last = Some(open.step.field);
        }
    }

    fn fail(&mut self, pos: usize, why: impl FnOnce() -> Reason) {
        if self.muted > 0 || self.best.away {
            return;
        }
        let stopped = &mut self.best.stopped;
        if !stopped.tries.is_empty() {
            if pos > stopped.at {
                stopped.tries.clear();
            } else if pos < stopped.at || stopped.tries.len() == TRIES {
                // Nearer, or no room for one more at the same place.
                return;
            }
        }
        let one = Try {
            fields: self.open.iter().map(|open| open.step).collect(),
            after: self.open.last().map_or(self.root, |open| open.found).last(),
            why: why(),
        };
        stopped.at = pos;
        if !stopped.tries.contains(&one) {
            stopped.tries.push(one);
        }
    }

    fn mute(&mut self, on: bool) {
        match on {
            true => self.muted += 1,
            false => self.muted -= 1,
        }
    }

    fn leap(&mut self) -> Best {
        std::mem::take(&mut self.best)
    }

    fn land(&mut self, aside: Best, matched: bool) {
        let inside = std::mem::replace(&mut self.best, aside);
        if !matched {
            self.best.take(inside);
        }
    }
}
