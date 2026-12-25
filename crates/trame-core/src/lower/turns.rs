//! Where the stream stands for each instance that nothing asks for before the
//! sequence is read.
//!
//! Whoever writes the data asks for the instances of a structure in the
//! order they are written, and each asks first for those that it names. One
//! with no position is read where the stream stands by then, and leaves it
//! where it ends. One that has a position puts the stream back where it was
//! when that was about to be worked out: what the position asks for is read
//! from there, and the stream goes back all the same. What a condition asks
//! for comes before, and stays read.
//!
//! This is gone through as Kaitai does, whatever the file says. Where the
//! file does say which instance is read first, or where one would start
//! elsewhere than where the last one read ended, it is not known
//! ([`Stood::Unsure`]).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::expr::{BinOp, Expr};
use crate::model::{Attr, InstanceBody};

use super::Lowerer;
use super::unplaced::{Said, said};
use super::wandering::is_where;

/// Through how many instances that ask for one another, and expressions
/// inside one another, it is looked for who asks first.
pub(super) const THROUGH: usize = 64;

/// Where the stream stands once the sequence is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Stood {
    /// Where the sequence ended.
    #[default]
    Ended,
    /// Where this instance ended, the last one read by then of those that
    /// have no position.
    After(usize),
    Unsure,
}

impl Stood {
    /// What two ways to the same place agree on.
    pub(super) fn and(self, other: Stood) -> Stood {
        match self == other {
            true => self,
            false => Stood::Unsure,
        }
    }
}

/// What is known of the instances of a type once its sequence is read.
#[derive(Default)]
pub(super) struct Turns {
    /// Where those that have no position start.
    pub(super) starts: BTreeMap<usize, Stood>,
    /// Where the stream stands for those that say it, before they go to
    /// their own place.
    pub(super) said: BTreeMap<usize, Stood>,
    /// Where it stands once each is read or worked out.
    pub(super) left: BTreeMap<usize, Stood>,
    /// Those that have no position, in the order in which they are read, and
    /// how many of them are by the turn of each instance of the type.
    pub(super) read: Vec<usize>,
    pub(super) before: BTreeMap<usize, usize>,
    /// Where it stands once all of the type had their turn.
    at_last: Stood,
}

impl Turns {
    /// Whether something is said from where this instance ends.
    pub(super) fn goes_on_from(&self, index: usize) -> bool {
        let from = |stood: &Stood| *stood == Stood::After(index);
        self.starts.values().chain(self.said.values()).any(from)
    }

    /// Whether something says where the stream stands after one of them.
    pub(super) fn says_so(&self) -> bool {
        let after = |stood: &Stood| matches!(stood, Stood::After(_));
        self.said.values().any(after)
    }

    /// Whether the stream stands where the last of them ended once all had
    /// their turn, or where the sequence did. Nothing where it is not known.
    pub(super) fn ends_after_one(&self) -> Option<bool> {
        match self.at_last {
            Stood::Ended => Some(false),
            Stood::After(one) if self.read.last() == Some(&one) => Some(true),
            _ => None,
        }
    }

    /// Says that it is not known where the stream stands for any.
    pub(super) fn forget(&mut self) {
        let all = self.said.values_mut().chain(self.left.values_mut());
        all.chain([&mut self.at_last])
            .for_each(|stood| *stood = Stood::Unsure);
    }

    /// Says that one of those that have no position may be read by the turn
    /// of `from`, or before that of any. The others still start where they do
    /// when it is the next of them by then, unless the stream may be put
    /// `back` once it is read.
    pub(super) fn or_before(&mut self, index: usize, from: Option<usize>, back: bool) {
        let read = from.and_then(|from| self.before.get(&from)).copied();
        let next = self.read.get(read.unwrap_or_default()) == Some(&index);
        if back || !next {
            self.forget();
            let others = self.starts.iter_mut();
            let others = others.filter(|(one, _)| !next || **one != index);
            return others.for_each(|(_, stood)| *stood = Stood::Unsure);
        }
        // What is said from where it starts may be from where it ends.
        let starts = self.starts.get(&index).copied();
        let after = |one: usize| from.is_none_or(|from| one > from);
        for (one, stood) in &mut self.said {
            if after(*one) && Some(*stood) == starts {
                *stood = Stood::Unsure;
            }
        }
    }

    /// Says that an instance may be asked for from elsewhere first, where
    /// the stream stands there.
    pub(super) fn or_from(&mut self, index: usize, stood: Stood) {
        for known in [self.said.get_mut(&index), self.left.get_mut(&index)] {
            known
                .into_iter()
                .for_each(|known| *known = known.and(stood));
        }
    }
}

/// Where the stream stands for what is being gone through.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Now {
    At(Stood),
    /// There, or where this instance ends, as the file says.
    Perhaps(usize, Stood),
}

/// How an expression is worked out.
#[derive(Clone, Copy)]
struct How {
    /// The instance that is written with it.
    by: usize,
    /// Whether it is worked out whatever the file says.
    sure: bool,
    /// Whether the stream is gone elsewhere, to the place of an instance.
    away: bool,
    depth: usize,
}

/// What is left to go through of an expression, the last first.
enum Part<'e> {
    Of(&'e Expr, bool),
    /// An instance that is named, maybe of another structure.
    Asks(usize, bool),
    /// Where the stream stands is said.
    Says,
}

struct Walk<'w, 'a> {
    lowerer: &'w Lowerer<'a>,
    ty: usize,
    taking: &'w BTreeSet<usize>,
    turns: Turns,
    /// Those that were asked for whatever the file says.
    asked: BTreeSet<usize>,
    /// Those that may have been, with where the stream was, and whether it
    /// was gone elsewhere: what they ask for is the same another time.
    perhaps: HashSet<(usize, Now, bool)>,
    now: Now,
    /// The last one read that has no position, when that is known.
    last: Option<usize>,
    /// The instances that said where the stream stands since the turn that
    /// is being gone through started.
    since: Vec<usize>,
    steps: usize,
    /// Whether they go through too many of one another.
    lost: bool,
}

impl Lowerer<'_> {
    /// Goes through the instances of a type once its sequence is read:
    /// `taking` are those that have no position and are read then, and
    /// `asked` those that were asked for by then. Gives how much was gone
    /// through too.
    pub(super) fn turns_of(
        &self,
        ty: usize,
        taking: &BTreeSet<usize>,
        asked: BTreeSet<usize>,
    ) -> (Turns, usize) {
        let mut walk = Walk {
            lowerer: self,
            ty,
            taking,
            turns: Turns::default(),
            asked,
            perhaps: HashSet::new(),
            now: Now::At(Stood::Ended),
            last: None,
            since: Vec::new(),
            steps: 0,
            lost: false,
        };
        let all = 0..self.nodes[ty].ty.instances.len();
        for index in all.clone() {
            walk.turns.before.insert(index, walk.turns.read.len());
            walk.since.clear();
            walk.ask(index, (true, false), 0);
        }
        walk.turns.at_last = walk.stood();
        if walk.lost {
            let unsure = |index: usize| (index, Stood::Unsure);
            walk.turns.starts = taking.iter().copied().map(unsure).collect();
            walk.turns.left = all.map(unsure).collect();
            walk.turns.said.clear();
            walk.turns.at_last = Stood::Unsure;
        }
        (walk.turns, walk.steps)
    }
}

impl Walk<'_, '_> {
    /// Where the stream stands, for what is said of it.
    fn stood(&self) -> Stood {
        match self.now {
            Now::At(Stood::After(index)) if self.last != Some(index) => Stood::Unsure,
            Now::At(stood) => stood,
            Now::Perhaps(..) => Stood::Unsure,
        }
    }

    /// An instance is asked for: `sure` says whether it is whatever the file
    /// says, and `away` whether the stream is gone elsewhere.
    fn ask(&mut self, index: usize, (sure, away): (bool, bool), depth: usize) {
        self.steps += 1;
        // The try is over by then: whoever counts the steps says so.
        self.lost |= depth > THROUGH || self.steps > self.lowerer.left;
        if self.lost || self.asked.contains(&index) {
            return;
        }
        if !sure && !self.perhaps.insert((index, self.now, away)) {
            return;
        }
        let one = &self.lowerer.nodes[self.ty].ty.instances[index];
        let how = How {
            by: index,
            sure,
            away,
            depth: depth + 1,
        };
        match &one.body {
            InstanceBody::Value { value, cond, .. } => {
                cond.iter().for_each(|cond| self.expr(cond, how));
                let sure = sure && cond.is_none();
                self.expr(value, How { sure, ..how });
            }
            InstanceBody::Read { pos, io, attr } => {
                self.read(index, (pos.as_ref(), io.as_ref()), attr, how);
            }
        }
        let left = self.stood();
        self.turns.left.insert(index, left);
        if sure {
            self.asked.insert(index);
        }
    }

    fn read(
        &mut self,
        index: usize,
        (pos, io): (Option<&Expr>, Option<&Expr>),
        attr: &Attr,
        how: How,
    ) {
        let starts = self.now;
        attr.cond.iter().for_each(|cond| self.expr(cond, how));
        let sure = how.sure && attr.cond.is_none();
        io.iter().for_each(|io| self.expr(io, How { sure, ..how }));
        let own = self.lowerer.other_stream(self.ty, (pos, io)).is_none();
        let back = (own && pos.is_some()).then_some(self.now);
        pos.iter()
            .for_each(|pos| self.expr(pos, How { sure, ..how }));
        let keys = said(attr);
        let last = [Said::Until, Said::Valid, Said::Later];
        let first = [Said::Count, Said::On, Said::Size, Said::Args];
        for when in first.chunks(1).chain([&last[..]]) {
            let sure = match when {
                [Said::Count] => sure,
                [_] => sure && attr.repeat.is_none(),
                _ => false,
            };
            let there = How {
                sure,
                away: how.away || back.is_some(),
                ..how
            };
            let keys = keys.iter().filter(|(one, _)| when.contains(one));
            keys.for_each(|(_, key)| self.expr(key, there));
        }
        if self.taking.contains(&index) {
            self.takes(index, (how.sure, how.away), starts);
        }
        if let Some(back) = back {
            self.now = back;
        }
    }

    /// An instance with no position is read, or left out by its condition:
    /// it was asked for where the stream was at `starts`.
    fn takes(&mut self, index: usize, (sure, away): (bool, bool), starts: Now) {
        let start = match self.now {
            // What it asks for itself is read before it.
            _ if away || starts != self.now => Stood::Unsure,
            Now::Perhaps(one, stood) if one == index => stood,
            _ => self.stood(),
        };
        let known = self.turns.starts.get(&index).copied();
        let start = known.map_or(start, |known| known.and(start));
        self.turns.starts.insert(index, start);
        if known.is_none() {
            self.turns.read.push(index);
        }
        // What says where the last one ended says where this one does, but
        // for what this one says before it is read.
        for one in self.since.iter().filter(|one| **one != index) {
            let said = self.turns.said.get_mut(one);
            if let Some(said) = said.filter(|said| matches!(said, Stood::After(_))) {
                *said = Stood::Unsure;
            }
        }
        let (now, last) = match (sure, self.now) {
            (true, Now::Perhaps(one, _)) if one == index => (Now::At(Stood::After(index)), true),
            (true, _) if known.is_none() => (Now::At(Stood::After(index)), true),
            (false, Now::At(stood)) => (Now::Perhaps(index, stood), false),
            (false, Now::Perhaps(one, _)) if one == index => (self.now, false),
            // It may have been read before, and the stream put back.
            _ => (Now::At(Stood::Unsure), false),
        };
        self.now = now;
        self.last = last.then_some(index);
    }

    /// Goes through an expression in the order in which it is worked out.
    fn expr(&mut self, expr: &Expr, how: How) {
        let mut left = vec![Part::Of(expr, how.sure)];
        while let Some(part) = left.pop().filter(|_| !self.lost) {
            self.steps += 1;
            let (part, sure) = match part {
                Part::Of(part, sure) => (part, sure),
                Part::Asks(index, sure) => {
                    self.ask(index, (sure, how.away), how.depth);
                    continue;
                }
                Part::Says => {
                    self.says(how);
                    continue;
                }
            };
            let named = |name: &str| self.lowerer.instance_named(self.ty, name);
            match part {
                Expr::Name(name) => left.extend(named(name).map(|one| Part::Asks(one, sure))),
                Expr::Binary(BinOp::And | BinOp::Or, first, then) => {
                    left.extend([Part::Of(then, false), Part::Of(first, sure)]);
                }
                Expr::Ternary(cond, yes, no) => {
                    left.extend([Part::Of(no, false), Part::Of(yes, false)]);
                    left.push(Part::Of(cond, sure));
                }
                Expr::Member(of, name) => {
                    let own = matches!(&**of, Expr::Name(io) if io == "_io");
                    let of_it = || self.lowerer.struct_named(self.ty, of);
                    if own && is_where(of, name) {
                        left.push(Part::Says);
                    } else if let Some(one) = named(name)
                        && of_it().is_none_or(|ty| ty == self.ty)
                    {
                        left.push(Part::Asks(one, false));
                    }
                    left.push(Part::Of(of, sure));
                }
                _ => {
                    let parts = part.parts().into_iter().rev();
                    left.extend(parts.map(|part| Part::Of(part, sure)));
                }
            }
        }
    }

    /// Where the stream stands is said by the instance being gone through.
    fn says(&mut self, how: How) {
        // At the place of an instance, it stands there.
        if how.away {
            return;
        }
        let stood = self.stood();
        let known = self.turns.said.get(&how.by).copied();
        let stood = known.map_or(stood, |known| known.and(stood));
        self.turns.said.insert(how.by, stood);
        self.since.push(how.by);
    }
}
