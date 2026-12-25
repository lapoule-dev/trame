//! Instances that depend on where a stream is, asked for by another
//! structure than their own.
//!
//! Kaitai works an instance out when it is first asked for and keeps it:
//! one that names `_io.pos` is where its stream stands then. In its own
//! structure a plan does the same, at the place that asks. From outside, a
//! plan knows two places only: a structure gives back what is so where its
//! sequence ends, and is handed what is so where it starts. Kaitai has
//! the same number:
//!
//! - of a structure that asked for the instance while it was read, or that
//!   has bytes of its own: its stream then stays where its sequence left it;
//! - of any other, asked by what comes right after it, before anything is
//!   read: the next field, or the condition that ends a repetition. Once it
//!   is asked there whatever the file says, it is known from there on;
//! - of a structure above, asked before anything is read of the one that
//!   asks, or by one that has bytes of its own: they are passed over by then.
//!
//! Asked from anywhere else, it is refused: which number Kaitai has depends
//! on what was read since.
//!
//! What a rule asks, and where, is learnt from one pass to the next as
//! what it is given and gives back is.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::expr::Expr;
use crate::model::{Instance, InstanceBody, What};
use crate::plan::{Num, Op};

use super::arrays::Array;
use super::at_last::{Asks, First};
use super::by_run::{Once, Rounds};
use super::paths::anchor;
use super::process::decodes;
use super::scope::Scope;
use super::unplaced::{Said, said};
use super::values::Sort;
use super::{Asked, Key, Lowerer, Node};

/// What is refused of an instance that another structure asks for.
pub(super) const ELSEWHERE: &str =
    "instance/that depends on where the stream is, asked for from another structure once it moved";

/// What is refused of an instance that is read, when what asks for it may
/// be reached once the field is begun, or once its bytes are passed over.
pub(super) const BEGUN: &str =
    "instance/that depends on where the stream is, asked for by a field that is begun";

/// What is known of the instances that depend on where a stream is.
#[derive(Default)]
pub(super) struct Wandering {
    /// The names of those that may, whichever type they are of. None in a
    /// description that never asks where a stream is.
    pub(super) names: HashSet<String>,
    /// Those with no position that are read when the run asks for them, by
    /// their types and their places there.
    placed: HashSet<(usize, usize)>,
    /// Whether an instance does, by its type and its place in it.
    known: RefCell<HashMap<(usize, usize), bool>>,
    /// The types that may be read in another stream than a structure above
    /// is.
    apart: OnceCell<HashSet<usize>>,
    /// The names of the instances that may move a stream when they are asked
    /// for, or depend on where one is by then.
    in_turn: OnceCell<HashSet<String>>,

    // What is learnt from one pass to the next.
    /// What a type gives back that is so where its sequence ends, and
    /// nothing asked for before: as the type and the value it writes.
    late: HashSet<(usize, String)>,
    /// The streams of structures above that a value which a type gives back
    /// says the place of, each by the names that lead from the type to the
    /// structure: as the type and the value it writes.
    above: HashMap<(usize, String), BTreeSet<Vec<String>>>,
    /// What a rule is given and asks for first once it has read something:
    /// as the rule and the place of the value among those it is given.
    once_moved: HashSet<(Key, usize)>,
    /// What a rule is given and asks for whatever the file says.
    sure: HashSet<(Key, usize)>,
    /// What a rule is given and asks for, once its sequence is read, from
    /// the bytes of an instance.
    from_bytes: HashSet<(Key, usize)>,
    /// What a rule is given and may ask for only once everything is read, for
    /// what gives back the place of a stream above.
    afterwards: HashSet<(Key, usize)>,
}

/// When what is being written is worked out.
#[derive(Clone, Copy, Default, PartialEq)]
enum When {
    /// Where it is written.
    #[default]
    Here,
    /// Once the bytes of the field are passed over.
    Passed,
    /// Once some of the structure that asks is read.
    Moved,
}

/// The part of a [`Scope`] that says when things are asked for.
#[derive(Default)]
pub(super) struct Where {
    /// The instances that were asked for while the sequence was read, once
    /// it is read whole.
    ended: Option<BTreeSet<usize>>,
    /// Whether what is being given back is so where the sequence ends, and
    /// nothing asked for it before.
    late: bool,
    /// The value being given back, and the streams above that it says the
    /// place of.
    giving: Option<(Expr, BTreeSet<Vec<String>>)>,
    /// What was asked of structures right where they ended, each with its
    /// field, and whether it was of every element of an array.
    settled: Vec<(usize, Asked, bool)>,
    /// The strings and the bytes that are made from where the stream is and
    /// were asked for whatever the file says.
    made: BTreeSet<usize>,
    /// What the rule is given that it asked for before it read anything.
    at_start: BTreeSet<usize>,
    /// The computed instances that say where a stream stands and that were
    /// asked for while the sequence was read, each with whether it was
    /// whatever the file says.
    pub(super) in_sequence: BTreeMap<usize, bool>,
    /// Whether something said where a stream above stands.
    pub(super) above: bool,
    when: When,
    /// Whether what is being written is an instance, asked for by a field
    /// that is begun.
    pub(super) begun: bool,
    /// What writes the instances that a round of the repetition being
    /// written read, once it is over.
    pub(super) once_over: Vec<Op>,
    /// What says where the sequence ended, for a structure that is read in an
    /// instance: it comes before the plan goes to the place of that.
    ended_at: Vec<Op>,
    /// For a value handed to a structure: whether that asks for it whatever
    /// the file says.
    used: Option<bool>,
    /// For the same: whether it is asked for once a sequence is read, from
    /// the bytes of an instance. The stream does not stand where it ended.
    from_bytes: bool,
    /// For the same: whether it may be asked for only once everything is
    /// read.
    afterwards: bool,
    /// What reads the instances that are read when the run asks for them,
    /// by their places among those of the type.
    pub(super) once: HashMap<usize, Once>,
    /// The instance that is read in its turn once the sequence is, for what
    /// it asks for too.
    pub(super) turn: Option<usize>,
    /// The slots that say where the one that is about to be read starts, and
    /// where its stream ends.
    pub(super) place: Option<[usize; 2]>,
    /// Those that are read wherever what is being written is reached: a way
    /// that may not be taken forgets what it asked for.
    pub(super) known: BTreeSet<usize>,
    /// Whether what is being written runs only where such an instance is
    /// first asked for.
    pub(super) runs: bool,
    /// What the rounds of the repetition being written ask of them.
    pub(super) rounds: Rounds,
    /// The last instance with no position that is read once the sequence
    /// is.
    pub(super) after: Option<usize>,
}

impl Where {
    /// Whether what is being written may be used by nothing: a value handed
    /// to a structure that may not ask for it.
    pub(super) fn unused(&self) -> bool {
        self.used == Some(false)
    }

    /// When what is being written is worked out, and whether it is used.
    pub(super) fn around(&self) -> Around {
        Around(self.when, self.used, self.from_bytes, self.afterwards)
    }

    /// Whether it is a value handed to a structure whose bytes, or those of
    /// one that reads it, are those of an instance that is read by then.
    pub(super) fn is_from_bytes(&self) -> bool {
        self.from_bytes
    }

    /// Whether it is one that may be asked for only once everything is read.
    pub(super) fn is_afterwards(&self) -> bool {
        self.afterwards
    }

    /// Whether it is a value handed to a structure that asks for it.
    pub(super) fn used(&self) -> bool {
        self.used == Some(true)
    }
}

impl Scope {
    /// Whether what is being written is what the rule gives back.
    pub(super) fn gives_back(&self) -> bool {
        self.wanders.ended.is_some() && self.reading.is_none()
    }

    /// The instances that were asked for while the sequence was read,
    /// whatever the file says, once it is read.
    pub(super) fn in_the_sequence(&self) -> Option<&BTreeSet<usize>> {
        self.wanders.ended.as_ref()
    }

    /// Whether the sequence of the type is read.
    pub(super) fn is_over(&self) -> bool {
        self.wanders.ended.is_some()
    }

    /// Puts something before the plan goes to the place of the instance that
    /// is being written, whatever is written of it by then.
    pub(super) fn goes_elsewhere(&mut self, op: Op) {
        self.wanders.ended_at.push(op);
    }

    /// Writes what was put aside so.
    pub(super) fn has_gone_elsewhere(&mut self) {
        let ops = std::mem::take(&mut self.wanders.ended_at);
        self.first(ops);
    }

    /// Says that the sequence of the type starts: for each byte order that
    /// it may be read in.
    pub(super) fn is_begun(&mut self) {
        self.wanders.ended = None;
        self.wanders.after = None;
        self.wanders.once.clear();
    }

    /// Says that the sequence of the type is read.
    pub(super) fn is_read(&mut self) {
        self.wanders.ended = Some(self.done.clone());
    }

    /// Whether the stream stands where the field being written starts, for
    /// what is being written. The first element starts where its field does.
    pub(super) fn stands(&self) -> bool {
        self.ahead && !self.wanders.begun && self.wanders.when == When::Here
    }

    /// Whether what is being written is of the bytes of an instance that is
    /// read once the sequence is, and not of its place.
    fn is_in_bytes(&self) -> bool {
        self.is_over() && !self.ahead
    }

    /// Whether what is being written is asked for whatever the file says.
    pub(super) fn surely(&self) -> bool {
        !(self.perhaps || self.tried || self.leaving || self.wanders.unused())
    }
}

/// The names of the instances that may depend on where a stream is: those
/// that say so, and those that name one of them, whatever its type.
fn by_name(nodes: &[Node], placed: &HashSet<(usize, usize)>) -> HashSet<String> {
    let mut namers: HashMap<&str, Vec<&str>> = HashMap::new();
    let one = |&(ty, index): &(usize, usize)| nodes[ty].ty.instances[index].id.as_str();
    let mut left: Vec<&str> = placed.iter().map(one).collect();
    for one in nodes.iter().flat_map(|node| &node.ty.instances) {
        let parts = written_with(one).into_iter();
        let mut parts: Vec<&Expr> = parts.map(|(part, _)| part).collect();
        while let Some(part) = parts.pop() {
            match part {
                Expr::Member(of, name) if is_where(of, name) => left.push(one.id.as_str()),
                Expr::Name(name) | Expr::Member(_, name) => {
                    namers.entry(name).or_default().push(&one.id);
                }
                _ => {}
            }
            parts.extend(part.parts());
        }
    }
    let mut names = HashSet::new();
    while let Some(name) = left.pop() {
        if names.insert(name.to_string()) {
            left.extend(namers.get(name).into_iter().flatten());
        }
    }
    names
}

/// What an instance is written with, and whether `_io` stands there where
/// it does for whoever asks: in the position and the condition, and in every
/// key of one that is read in another stream, as `_io` is still that of its
/// type.
pub(super) fn written_with(one: &Instance) -> Vec<(&Expr, bool)> {
    match &one.body {
        InstanceBody::Value { value, cond, .. } => {
            let both = [value].into_iter().chain(cond);
            both.map(|part| (part, true)).collect()
        }
        InstanceBody::Read { pos, io, attr } => {
            let place = pos.iter().chain(io).map(|part| (part, true));
            let inside = said(attr).into_iter();
            let own = io.is_none();
            let inside = inside.map(|(when, part)| (part, !own || when == Said::Cond));
            place.chain(inside).collect()
        }
    }
}

impl Wandering {
    pub(super) fn of(nodes: &[Node]) -> Wandering {
        Wandering {
            names: by_name(nodes, &HashSet::new()),
            ..Wandering::default()
        }
    }

    /// Whether a value names an instance that may depend on where a stream
    /// is.
    pub(super) fn roams(&self, value: &Expr) -> bool {
        let mut left = match self.names.is_empty() {
            true => Vec::new(),
            false => vec![value],
        };
        while let Some(part) = left.pop() {
            match part {
                Expr::Name(name) | Expr::Member(_, name) if self.names.contains(name) => {
                    return true;
                }
                _ => left.extend(part.parts()),
            }
        }
        false
    }
}

impl Lowerer<'_> {
    /// Says that an instance depends on where the stream is when it is first
    /// asked for: it has no position.
    pub(super) fn wander_too(&mut self, ty: usize, index: usize) {
        self.wandering.placed.insert((ty, index));
        self.wandering.names = by_name(&self.nodes, &self.wandering.placed);
        self.wandering.known.take();
    }

    /// Whether an instance depends on where the stream is when it is first
    /// asked for: by its value, by its position or its condition, or by
    /// another instance that does, of its type or of a structure that its
    /// type reads. One of a structure that is named in another way is taken
    /// to, when any of that name does.
    pub(super) fn wanders(&self, ty: usize, index: usize) -> bool {
        if self.wandering.names.is_empty() {
            return false;
        }
        if let Some(known) = self.wandering.known.borrow().get(&(ty, index)) {
            return *known;
        }
        let found = self.finds_where(ty, index, &BTreeSet::new());
        let mut known = self.wandering.known.borrow_mut();
        known.insert((ty, index), found);
        found
    }

    /// Whether an instance still does, once these of its type are worked
    /// out: they no longer change.
    pub(super) fn still_wanders(&self, ty: usize, index: usize, done: &BTreeSet<usize>) -> bool {
        self.wanders(ty, index) && self.finds_where(ty, index, done)
    }

    fn finds_where(&self, ty: usize, index: usize, done: &BTreeSet<usize>) -> bool {
        let of = ty;
        let (mut left, mut seen) = (vec![(ty, index)], HashSet::from([(ty, index)]));
        while let Some((ty, index)) = left.pop() {
            if self.wandering.placed.contains(&(ty, index)) {
                return true;
            }
            let mut parts = written_with(&self.nodes[ty].ty.instances[index]);
            while let Some((part, before)) = parts.pop() {
                let one = match part {
                    Expr::Member(of, name)
                        if is_where(of, name) && (before || self.is_above(ty, of)) =>
                    {
                        return true;
                    }
                    Expr::Member(of, name) if self.wandering.names.contains(name) => {
                        match self.struct_named(ty, of) {
                            Some(inner) => self.instance_named(inner, name).map(|at| (inner, at)),
                            None => return true,
                        }
                    }
                    Expr::Name(name) => self.instance_named(ty, name).map(|at| (ty, at)),
                    _ => None,
                };
                let one = one.filter(|(inner, at)| *inner != of || !done.contains(at));
                left.extend(one.filter(|one| seen.insert(*one)));
                parts.extend(part.parts().into_iter().map(|part| (part, before)));
            }
        }
        false
    }

    /// Whether a stream that a type names is that of a structure above, and
    /// may not be its own: what the type reads elsewhere does not move it.
    fn is_above(&self, ty: usize, stream: &Expr) -> bool {
        matches!(anchor(stream), "_parent" | "_root")
            && self
                .wandering
                .apart
                .get_or_init(|| self.apart())
                .contains(&ty)
    }

    /// Whether it matters when a condition is worked out: it may ask for an
    /// instance that moves a stream, or that keeps where one was when it was
    /// first asked for.
    pub(super) fn asks_in_turn(&self, ty: usize, cond: &Expr) -> bool {
        let find = || {
            let all = 0..self.nodes.len();
            let taking = all.flat_map(|ty| self.that_take(ty).into_iter().map(move |at| (ty, at)));
            by_name(&self.nodes, &taking.collect())
        };
        let names = self.wandering.in_turn.get_or_init(find);
        let mut left = match names.is_empty() {
            true => Vec::new(),
            false => vec![cond],
        };
        while let Some(part) = left.pop() {
            let named = match part {
                Expr::Name(name) if names.contains(name) => self.instance_named(ty, name).is_some(),
                Expr::Member(of, name) if names.contains(name) => self
                    .struct_named(ty, of)
                    .is_none_or(|inner| self.instance_named(inner, name).is_some()),
                _ => false,
            };
            if named {
                return true;
            }
            left.extend(part.parts());
        }
        false
    }

    /// The instance of a type that a name is, when no parameter and no field
    /// has it.
    pub(super) fn instance_named(&self, ty: usize, name: &str) -> Option<usize> {
        let this = self.nodes[ty].ty;
        let shadowed = this.params.iter().any(|param| param.id == name)
            || this.seq.iter().any(|attr| attr.id.as_deref() == Some(name));
        let index = this.instances.iter().position(|one| one.id == name)?;
        (!shadowed).then_some(index)
    }

    /// The type of the structure that names lead to, through fields that
    /// hold one each: nothing when that is not known.
    pub(super) fn struct_named(&self, ty: usize, named: &Expr) -> Option<usize> {
        let (of, name) = match named {
            Expr::Name(name) => (ty, name),
            Expr::Member(of, name) => (self.struct_named(ty, of)?, name),
            _ => return None,
        };
        let mut seq = self.nodes[of].ty.seq.iter();
        let field = seq.position(|attr| attr.id.as_ref() == Some(name));
        let field = field.or_else(|| self.instance_at(of, name))?;
        self.read_by(of, field)
    }

    /// Says that what is given back names an instance that was read before:
    /// that is what it is wherever it is asked for, when the sequence asked
    /// for it, and not when another value that is given back did.
    pub(super) fn asked_late(&self, scope: &mut Scope, index: usize) {
        let ended = scope.wanders.ended.as_ref();
        if scope.reading.is_none()
            && let Some(ended) = ended
            && !ended.contains(&index)
            && self.still_wanders(scope.ty, index, ended)
        {
            scope.wanders.late = true;
        }
    }

    /// Whether an instance that depends on where the stream is by then is
    /// read where it is named, and not before the field: nothing where it
    /// cannot be written. One that the run says when it is read has in
    /// `by_run` whether what asks for it is used.
    pub(super) fn read_in_place(
        &self,
        scope: &mut Scope,
        in_line: bool,
        by_run: Option<bool>,
    ) -> Result<bool, &'static str> {
        if let Some(construct) = self.first_named(scope) {
            return Err(construct);
        }
        let begun = !scope.ahead && !scope.gives_back();
        let own = scope.home.is_none() && scope.again.is_none();
        let unsure = scope.leaving || scope.perhaps || scope.tried || scope.doubt.is_some();
        // In a round, its field would be written among the elements.
        let unsure = match by_run {
            Some(_) if scope.index.is_some() && (begun || unsure && !scope.is_each()) => {
                return Err(BEGUN);
            }
            Some(used) => !used,
            None => unsure,
        };
        match begun || scope.wanders.when == When::Passed {
            true if unsure || in_line || !own || scope.wanders.when != When::Here => Err(BEGUN),
            begun => Ok(begun),
        }
    }

    /// Looks at when an instance that depends on where the stream is, and
    /// that nothing asked for yet, is worked out. Gives why it is refused,
    /// when it is.
    pub(super) fn first_named(&self, scope: &mut Scope) -> Option<&'static str> {
        if scope.gives_back() {
            scope.wanders.late = true;
        }
        (scope.wanders.when == When::Moved).then_some(ELSEWHERE)
    }

    /// The same for a string or bytes, that are kept from where they are
    /// made: `always` says that they are, wherever they are asked for.
    pub(super) fn made_first(
        &self,
        scope: &mut Scope,
        index: usize,
        always: bool,
    ) -> Option<&'static str> {
        if scope.wanders.made.contains(&index) {
            return None;
        }
        // Another value that is given back was not asked for before either.
        if always && scope.surely() && !scope.gives_back() {
            scope.wanders.made.insert(index);
        }
        self.first_named(scope)
    }

    /// Whether the value that the structure of a field gave back is the one
    /// that Kaitai has here.
    pub(super) fn is_still_so(&mut self, scope: &mut Scope, field: usize, asked: &Asked) -> bool {
        if self.has_gone_on(scope, asked) {
            // A field may have asked for it by then.
            return self.is_asked_there((scope.ty, field), asked);
        }
        let moves = self.asks_above(scope, field, asked);
        let late = moves || self.is_late(scope.ty, field, asked);
        if !late {
            // It is the same from there on: it was asked for by then. It may
            // have asked for others.
            if !self.wandering.names.is_empty() && !self.had_its_turn(scope, field) {
                self.asked_now(scope, field, asked);
            }
            return true;
        }
        if is_settled(scope, field, asked, false) {
            return true;
        }
        let own = field == scope.place() && scope.index.is_some();
        let giving = scope.gives_back();
        let there = match own {
            // The element that was just read, or the one before the element
            // about to be.
            true => scope.added || scope.ahead,
            // What comes after the first round is further on.
            false => {
                let round = scope.index.is_some() && !scope.surely();
                scope.read == field + 1 && (scope.ahead || giving) && !round
            }
        };
        let elsewhere = scope.home.is_some() || scope.again.is_some();
        let moved = scope.wanders.when != When::Here || self.takes_unplaced(scope.ty);
        if !there || elsewhere || moved {
            // It is refused: where the instance is read is of no use.
            self.asked_at_its_end((scope.ty, field), asked, Asks::Surely);
            return false;
        }
        if giving {
            scope.wanders.late = true;
        } else if scope.surely() && (!own || scope.added) {
            scope.wanders.settled.push((field, asked.clone(), own));
        }
        self.asked_now(scope, field, asked);
        true
    }

    /// Whether the instances of the structure of a field were asked for by
    /// then: what asks is an instance written after it, that has its turn once
    /// everything is read.
    fn had_its_turn(&mut self, scope: &Scope, field: usize) -> bool {
        scope.wanders.turn.is_some_and(|turn| {
            let (first, steps) = self.asked_outside(scope.ty, turn);
            self.spend(&scope.at, steps);
            field < self.nodes[scope.ty].ty.seq.len() + turn && first == First::AtLast
        })
    }

    /// Notes that a value is asked of the structure of a field where it is
    /// what it was where that ended.
    fn asked_now(&mut self, scope: &Scope, field: usize, asked: &Asked) {
        let sure = scope.surely() && (field != scope.place() || scope.added);
        let asks = match &scope.wanders.giving {
            Some((value, _)) if sure => Asks::For(value.clone()),
            _ if sure => Asks::Surely,
            _ => Asks::Perhaps,
        };
        self.asked_at_its_end((scope.ty, field), asked, asks);
    }

    /// Looks at the streams above the structure of a field that a value which
    /// it gives back says the place of. Gives whether the type that has the
    /// field may still read one: it is where the structure left it only right
    /// after that. Another stands still, and is there wherever it is asked.
    fn asks_above(&mut self, scope: &mut Scope, field: usize, (callee, value): &Asked) -> bool {
        let known = self.wandering.above.get(&(*callee, value.to_string()));
        let Some(known) = known.cloned() else {
            return false;
        };
        let from: Vec<&[String]> = known.iter().map(|names| Self::from_above(names)).collect();
        if let Some((_, above)) = &mut scope.wanders.giving {
            let named = from.iter().filter(|names| !names.is_empty());
            above.extend(named.map(|names| names.to_vec()));
        }
        let moves = from.iter().any(|names| self.may_move(scope, names));
        if !moves {
            self.asked_now(scope, field, &(*callee, value.clone()));
        }
        moves
    }

    /// Whether the stream above whose place a structure gave back may have
    /// moved since: it stands still only while the type is read, and what
    /// asks may do so once everything is.
    fn has_gone_on(&mut self, scope: &Scope, (callee, value): &Asked) -> bool {
        let known = (*callee, value.to_string());
        self.wandering.above.contains_key(&known)
            && self.may_be_afterwards(scope)
            && !self.ends_the_stream(scope, scope.ty, true)
    }

    /// The same for what the type gives back to itself: what asks for it does
    /// so by then, or it would not be there.
    pub(super) fn has_gone_on_above(&mut self, scope: &Scope, value: &Expr) -> bool {
        let known = (scope.key.0, value.to_string());
        self.wandering.above.contains_key(&known) && !self.ends_the_stream(scope, scope.ty, true)
    }

    /// The same for an element of an array that is read again, seen as one
    /// type or as the only one it can be: `member` is what it is asked for.
    pub(super) fn is_element_so(
        &mut self,
        scope: &mut Scope,
        array: &Array,
        member: &Expr,
    ) -> bool {
        let Some(asked) = self.asked_of(array.owner, array.field, member) else {
            return true;
        };
        if self.has_gone_on(scope, &asked) {
            return false;
        }
        let here = array.of.is_none();
        let moves = here && self.asks_above(scope, array.field, &asked);
        let mut all = array.all().into_iter();
        !(moves || all.any(|(owner, field)| self.is_late(owner, field, &asked)))
            || here && is_settled(scope, array.field, &asked, true)
    }

    /// Whether what the structure of a field gives back is what was so where
    /// it ended, and its stream goes on.
    fn is_late(&self, owner: usize, field: usize, (callee, value): &Asked) -> bool {
        if self.wandering.late.is_empty() {
            return false;
        }
        let attr = self.attr_at(owner, field);
        let shared = attr.extent.is_none() && !decodes(attr);
        shared && self.wandering.late.contains(&(*callee, value.to_string()))
    }

    /// Asks for an argument that names a structure of one type among others:
    /// nothing says here where it was read, so what asks for it from another
    /// field is refused. Gives whether the argument is one.
    pub(super) fn asks_unseen(&mut self, scope: &mut Scope, arg: &Expr) -> bool {
        let (ty, name) = match arg {
            Expr::Name(name) => (scope.ty, name),
            Expr::Member(of, name) => match self.sort_here(scope, of) {
                Sort::Structure(ty) => (ty, name),
                _ => return false,
            },
            _ => return false,
        };
        let seq = &self.nodes[ty].ty.seq;
        let field = seq.iter().position(|attr| attr.id.as_ref() == Some(name));
        let Some(field) = field.or_else(|| self.instance_at(ty, name)) else {
            return false;
        };
        let read_there = field.checked_sub(seq.len());
        if !matches!(self.attr_at(ty, field).what, What::Switch(_)) {
            return false;
        }
        if let Some(index) = read_there.filter(|index| self.wanders(ty, *index)) {
            match arg {
                Expr::Name(_) if scope.done.contains(&index) => {}
                Expr::Name(_) => self.asked_perhaps(scope, index),
                _ => self.refuse(scope, ELSEWHERE),
            }
        }
        true
    }

    /// Works out what a type gives back, where its sequence ends, and keeps
    /// whether nothing asked for it before.
    pub(super) fn given_back(&mut self, scope: &mut Scope, ty: usize, give: &Expr) -> Num {
        scope.wanders.late = false;
        let above = match self.wandering.names.is_empty() {
            true => BTreeSet::new(),
            false => self.places_above(ty, give),
        };
        scope.wanders.giving = Some((give.clone(), above));
        let value = self.handed(scope, ty, give, give);
        let given = (ty, give.to_string());
        if let Some((_, above)) = scope
            .wanders
            .giving
            .take()
            .filter(|(_, above)| !above.is_empty())
        {
            let known = self.wandering.above.entry(given.clone()).or_default();
            let before = known.len();
            known.extend(above);
            self.changed |= known.len() > before;
        }
        if scope.wanders.late {
            self.changed |= self.wandering.late.insert(given);
        }
        value
    }

    /// Notes where the rule being written asks for what it is given, by its
    /// place among what it is.
    pub(super) fn asks_where(&mut self, scope: &mut Scope, place: usize, value: &Expr) {
        if !self.wandering.roams(value) {
            return;
        }
        let known = (scope.key, place);
        let own = scope.wanders.used.is_none() && scope.is_in_bytes();
        if own || scope.wanders.from_bytes {
            self.changed |= self.wandering.from_bytes.insert(known);
        }
        if !self.wandering.above.is_empty() && self.may_be_afterwards(scope) {
            self.changed |= self.wandering.afterwards.insert(known);
        }
        let sure = scope.surely() && scope.wanders.ended.is_none();
        if sure {
            self.changed |= self.wandering.sure.insert(known);
        }
        let here = scope.read == 0
            && scope.ahead
            && scope.wanders.when == When::Here
            && scope.wanders.ended.is_none()
            && !self.takes_unplaced(scope.ty);
        if here && sure {
            scope.wanders.at_start.insert(place);
        } else if !(here && scope.index.is_none() || scope.wanders.at_start.contains(&place)) {
            self.changed |= self.wandering.once_moved.insert(known);
        }
    }

    /// Starts working out what a rule is given, by its place among what it
    /// is, or an argument that is written: `passed` says that the bytes it
    /// is read in are found first, and `now` that it is asked for while the
    /// structure is read. Gives what was so, for [`Lowerer::has_handed`].
    pub(super) fn hands(
        &self,
        scope: &mut Scope,
        given: Option<(Key, usize)>,
        (passed, now): (bool, bool),
    ) -> Around {
        let around = scope.wanders.around();
        let moved = given.is_some_and(|given| self.wandering.once_moved.contains(&given));
        scope.wanders.when = match around.0 {
            When::Here if passed => When::Passed,
            When::Here if moved => When::Moved,
            around => around,
        };
        let unused = around.1 == Some(false);
        // An argument is worked out whatever the structure does with it.
        let sure = given.is_none_or(|given| self.wandering.sure.contains(&given));
        scope.wanders.used = Some(sure && !unused);
        let below = given.is_some_and(|given| self.wandering.from_bytes.contains(&given));
        scope.wanders.from_bytes = below || now && scope.is_in_bytes();
        scope.wanders.afterwards |=
            given.is_some_and(|given| self.wandering.afterwards.contains(&given));
        around
    }

    pub(super) fn has_handed(&self, scope: &mut Scope, around: Around) {
        let wanders = &mut scope.wanders;
        (wanders.when, wanders.used, wanders.from_bytes) = (around.0, around.1, around.2);
        wanders.afterwards = around.3;
    }

    /// What `write` writes, worked out once the bytes of the field are
    /// passed over: what its numbers need is put before the next operation,
    /// and not before the field.
    pub(super) fn once_read<T>(
        &mut self,
        scope: &mut Scope,
        write: impl FnOnce(&mut Self, &mut Scope) -> T,
    ) -> T {
        let around = std::mem::replace(&mut scope.wanders.when, When::Passed);
        let ahead = std::mem::replace(&mut scope.ahead, false);
        let written = write(self, scope);
        (scope.wanders.when, scope.ahead) = (around, ahead);
        written
    }

    /// Whether a value handed or given back names what may not be the same
    /// each time it is worked out.
    pub(super) fn may_wander(&self, value: &Expr) -> bool {
        self.wandering.roams(value)
    }
}

/// When what was being written was worked out, whether it is used, whether it
/// is asked for from the bytes of an instance, and whether it may be only once
/// everything is read.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Around(When, Option<bool>, bool, bool);

/// Whether a value was asked of the structure of a field where it ended:
/// of each of them when it is an array and `every` says so.
fn is_settled(scope: &Scope, field: usize, asked: &Asked, every: bool) -> bool {
    let mut settled = scope.wanders.settled.iter();
    settled.any(|(at, of, each)| *at == field && of == asked && (*each || !every))
}

/// Whether a member is one of a stream that changes as it is read.
pub(super) fn is_where(of: &Expr, name: &str) -> bool {
    let stream = match of {
        Expr::Name(stream) | Expr::Member(_, stream) => stream,
        _ => return false,
    };
    stream == "_io" && matches!(name, "pos" | "eof")
}
