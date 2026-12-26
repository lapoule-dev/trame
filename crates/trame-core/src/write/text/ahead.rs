//! What a text that is not all written yet would be read as.

use std::cell::Cell;

use super::{Found, Frame, Has, Wait};
use crate::model::tree::Tree;
use crate::model::{Attr, Repeat, Text, What};

/// How many pieces are looked at for one thing that waits, and how deep.
/// Past them it waits on: the whole is read again when it is written.
const STEPS: u64 = 20_000;
const DEEP: usize = 64;

/// What reading at a place gives.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Match {
    No,
    /// That depends on what is not written yet.
    Maybe,
    /// It reads up to there, and this is what is found.
    Yes(usize, Found),
}

pub(super) struct Ahead<'p, 'a> {
    tree: &'p Tree<'a>,
    out: &'p [u8],
    /// Whether that is the whole text.
    ended: bool,
    steps: Cell<u64>,
    /// Those that were taken before what is looked at now.
    before: Cell<u64>,
}

impl<'p, 'a> Ahead<'p, 'a> {
    pub fn new(tree: &'p Tree<'a>, out: &'p [u8], ended: bool) -> Ahead<'p, 'a> {
        Ahead {
            tree,
            out,
            ended,
            steps: Cell::new(0),
            before: Cell::new(0),
        }
    }

    /// How many pieces were looked at.
    pub fn steps(&self) -> u64 {
        self.steps.get()
    }

    /// Whether what waits is as it has to be, when that is known.
    pub fn is_so(&self, wait: &Wait<'_>) -> Option<bool> {
        self.before.set(self.steps.get());
        let reads = |found: Match| match found {
            Match::No => Some(false),
            Match::Maybe => None,
            Match::Yes(..) => Some(true),
        };
        let (at, frame) = (wait.at, &*wait.frame);
        match &wait.has {
            Has::NoneOf(set) => match self.out.get(at) {
                Some(byte) => Some(!set.has(*byte)),
                None => self.ended.then_some(true),
            },
            Has::Read(what) => reads(self.what(what, frame, at, 0)),
            Has::Found(what, asked) => match self.what(what, frame, at, 0) {
                Match::Yes(_, found) => Some(found == *asked),
                found => reads(found),
            },
            Has::NotRead(what) => reads(self.what(what, frame, at, 0)).map(|is| !is),
            Has::NoField(attr) => reads(self.one_of(attr, frame, at, 0)).map(|is| !is),
            // What reads no byte ends the repetition too.
            Has::NoMore(attr) => match self.what(&attr.what, frame, at, 0) {
                Match::Yes(end, _) if end == at => Some(true),
                found => reads(found).map(|is| !is),
            },
        }
    }

    /// An alternative, which fails when its condition does.
    fn one_of(&self, attr: &Attr, frame: &Frame, at: usize, deep: usize) -> Match {
        match frame.holds(attr) {
            Some(true) => self.often(attr, frame, at, deep),
            Some(false) => Match::No,
            None => Match::Maybe,
        }
    }

    /// A field as many times as it is repeated.
    fn often(&self, attr: &Attr, frame: &Frame, at: usize, deep: usize) -> Match {
        let once = |at| self.what(&attr.what, frame, at, deep);
        let min = match &attr.repeat {
            None => return once(at),
            Some(Repeat::Times(times)) => {
                let Some(times) = frame.number(times) else {
                    return Match::Maybe;
                };
                let mut next = at;
                for _ in 0..times {
                    match once(next) {
                        Match::Yes(end, _) => next = end,
                        other => return other,
                    }
                }
                return Match::Yes(next, Found::Other);
            }
            Some(Repeat::Many { min }) => *min,
            Some(Repeat::ToEnd | Repeat::Until(_)) => return Match::Maybe,
        };
        let (mut next, mut count) = (at, 0);
        loop {
            match once(next) {
                Match::Yes(end, _) if end > next => (next, count) = (end, count + 1),
                Match::Maybe => return Match::Maybe,
                _ if count < min => return Match::No,
                _ => return Match::Yes(next, Found::Other),
            }
        }
    }

    fn what(&self, what: &What, frame: &Frame, at: usize, deep: usize) -> Match {
        self.steps.set(self.steps.get() + 1);
        if deep > DEEP || self.steps.get() - self.before.get() > STEPS {
            return Match::Maybe;
        }
        let left = self.out.get(at..).unwrap_or_default();
        match what {
            What::Magic(bytes) => {
                let there = left.len().min(bytes.len());
                match (left[..there] == bytes[..there], there == bytes.len()) {
                    (true, true) => Match::Yes(at + there, Found::Other),
                    (true, false) if !self.ended => Match::Maybe,
                    _ => Match::No,
                }
            }
            What::Text(Text::Run { set, min, max }) => {
                let as_size = |count: u64| usize::try_from(count).unwrap_or(usize::MAX);
                let most = max.map_or(usize::MAX, as_size);
                let bytes = left.iter().take(most);
                let long = bytes.take_while(|byte| set.has(**byte)).count();
                match long {
                    _ if long == left.len() && long < most && !self.ended => Match::Maybe,
                    _ if long < as_size(*min) => Match::No,
                    _ => Match::Yes(at + long, Found::Run(long)),
                }
            }
            What::Text(Text::Choice(all)) => {
                for one in all {
                    match self.one_of(one, frame, at, deep + 1) {
                        Match::No => {}
                        Match::Maybe => return Match::Maybe,
                        Match::Yes(end, _) => return Match::Yes(end, Found::Other),
                    }
                }
                Match::No
            }
            What::Text(Text::Ahead(what)) => match self.what(what, frame, at, deep + 1) {
                Match::Yes(_, found) => Match::Yes(at, found),
                other => other,
            },
            What::Text(Text::Not(what)) => match self.what(what, frame, at, deep + 1) {
                Match::Yes(..) => Match::No,
                Match::No => Match::Yes(at, Found::Other),
                Match::Maybe => Match::Maybe,
            },
            What::User { path, args } => {
                let Some(ty) = self.tree.find_type(frame.ty, path) else {
                    return Match::Maybe;
                };
                let of = self.tree.nodes()[ty].ty;
                match frame.inside(ty, &of.params, args) {
                    Some(inside) => self.fields(&of.seq, inside, at, deep + 1),
                    None => Match::Maybe,
                }
            }
            _ => Match::Maybe,
        }
    }

    fn fields(&self, seq: &[Attr], mut frame: Frame, at: usize, deep: usize) -> Match {
        let mut next = at;
        for attr in seq {
            match frame.holds(attr) {
                Some(true) => {}
                Some(false) => continue,
                None => return Match::Maybe,
            }
            match self.often(attr, &frame, next, deep) {
                Match::Yes(end, found) => {
                    next = end;
                    if let Some(id) = &attr.id {
                        frame.found.push((id.clone(), found));
                    }
                }
                other => return other,
            }
        }
        Match::Yes(next, Found::Fields(frame.found))
    }
}
