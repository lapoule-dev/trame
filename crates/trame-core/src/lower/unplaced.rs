//! Instances that are read and have no position.
//!
//! Kaitai's guide says that `pos` gives the position an instance is read
//! from, and nothing of an instance that has none; its test suite has no
//! such instance. Its compiler settles it: with no position the instance is
//! read where its stream stands when it is first asked for, and the stream
//! is left where the instance ends.
//!
//! One that takes no byte is the same wherever it is read: nothing, or a
//! structure with nothing in its sequence. That is what descriptions write
//! with no position: a size of 0 that only names a place, a structure that
//! is computed values of the numbers it is handed (`flags_obj`), structures
//! that go elsewhere by instances of their own. Such an instance is read
//! where the plan stands, or, with an `io`, at the start of the stream that
//! names: a structure it reads has that stream for its own, and its
//! instances count their positions there.
//!
//! One that takes bytes is read where Kaitai reads it when that can be
//! known ([`Stands`]):
//!
//! - before the field of the sequence that asks for it, which then starts
//!   where the instance ends. The field must ask whatever the file says,
//!   before it reads anything: in its `if`, or, where it has none, in its
//!   count, in what it switches on, in its size when it is not repeated, or
//!   in the arguments of a type read in the same stream. What chooses the
//!   byte order of a structure asks before its first field. Several that
//!   one field asks for are read one after the other, in the order in which
//!   its expressions are worked out;
//! - after the sequence, when nothing asks while the sequence is read. A
//!   parser that reads a file whole asks for each instance once the
//!   sequence is read, in the order they are written: the second starts
//!   where the first ends, and the third where the second does. What is
//!   read at a position puts the stream back. This is known when nothing
//!   else that is read in the stream has such an instance, and the
//!   structure has a stream of its own or is the last thing read of the
//!   stream it shares: the instances of what a field holds are asked for
//!   before those of the structure that has the field. Where the last field
//!   is a structure that has some too, they start where the last of these
//!   ended ([`super::went_on`]);
//! - right after the sequence, before what follows the structure in the
//!   stream, when the field that does asks for it ([`super::asked_next`]);
//! - where the run first asks for it, when a field may ask, as the file says
//!   ([`super::by_run`]).
//!
//! A field, or an instance, that starts by reading whole bytes passes what
//! is left of a byte. Where something else would go on from bits that an
//! instance leaves, or an instance from those that a field leaves, it is
//! refused.
//!
//! Anything else is refused, and the refusal says what is not known. An
//! instance with an `io` that is not its own stream, and that takes bytes,
//! stays refused under the name it had: what else moves that stream by then
//! is not looked for.
//!
//! One that takes no byte and is repeated to the end of its stream is as one
//! that takes some: none is there at the end, and there is no end to it
//! before.

use std::cell::Cell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::expr::{BinOp, Expr};
use crate::model::{
    Attr, Endian, Extent, Instance, InstanceBody, Process, Repeat, Size, Switch, Type, Valid, What,
};
use crate::plan::Num;
use crate::plan::build::{check, set, slot};

use super::cases::may_stand;
use super::instances::Away;
use super::instances::INSIDE;
use super::scope::Scope;
use super::turns::{Stood, Turns};
use super::{Instances, Lowerer, Node};

const TAKES: &str = "instance/with no position";

const SHARED: &str = "instance/with no position, in a stream that is not that of its structure";

pub(super) const BESIDE: &str =
    "instance/with no position, beside another in what is read of its stream";

pub(super) const IN_A_BYTE: &str = "instance/with no position, before or after part of a byte";

pub(super) const ELSEWHERE: &str =
    "instance/with no position, asked for where its stream may be elsewhere";

const PERHAPS: &str = "instance/with no position, asked for by a field that may not ask";

const WHERE: &str = "instance/with no position, beside an expression that asks where a stream is";

/// What is refused of an instance that asks where its stream stands.
pub(super) const MOVED: &str = "expr/where a stream stands after an instance with no position";

const SEVERAL: &str = "instance/with no position, one of several and asked for by an expression";

const NOT_READ: &str = "instance/with no position, after one that is not read";

/// Where an instance with no position is read, when it takes bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stands {
    /// Before this field of the sequence, which asks for it, and after
    /// this instance when it asks for one before. The one after the last is
    /// that which follows the structure ([`super::asked_next`]).
    Before { field: usize, last: Option<usize> },
    /// After the sequence, and after this instance when there is one.
    /// Whether something goes on from where it ends.
    After { last: Option<usize>, more: bool },
    /// Where a field that may ask for it does ([`super::by_run`]), and as
    /// one that is read after the sequence where none did.
    ByRun { last: Option<usize> },
}

/// What may ask for an instance: something of a type, with its place there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Asker {
    /// A field of the sequence, before it reads anything.
    Field(usize),
    /// A field that has begun to read.
    Reading(usize),
    /// What chooses the byte order.
    Order,
    /// An instance that is read, for its place or for its condition.
    Place(usize),
    /// An instance that is read, once the stream is where it is.
    Placed(usize),
    /// An instance that is computed.
    Value(usize),
}

impl Asker {
    /// The instance that asks, for whoever asks for it.
    pub(super) fn instance(self) -> Option<usize> {
        match self {
            Asker::Place(index) | Asker::Placed(index) | Asker::Value(index) => Some(index),
            Asker::Field(_) | Asker::Reading(_) | Asker::Order => None,
        }
    }
}

/// Askers, each in its type.
type Askers = Vec<(usize, Asker)>;

/// A type that a field reads.
struct Reads {
    /// The place of the field in its type: in its sequence, or after it for
    /// an instance.
    place: usize,
    ty: usize,
    /// Whether it is read in the stream of the type that has the field.
    shared: bool,
}

/// What the types of a library read, and what their expressions name.
#[derive(Default)]
pub(super) struct Asks<'a> {
    /// What each type reads.
    reads: Vec<Vec<Reads>>,
    /// A name, in the type that writes it.
    names: HashMap<(usize, &'a str), Askers>,
    /// A member of anything.
    members: HashMap<&'a str, Askers>,
    /// Where the stream of the type itself stands, or whether it ends.
    pub(super) here: HashMap<usize, Askers>,
    /// The same of anything else, straight or not.
    there: BTreeSet<(usize, Asker)>,
    /// The streams that these ask about, as each writes them.
    pub(super) streams: Vec<((usize, Asker), &'a Expr)>,
    /// The types that something reads in its own stream: which types do,
    /// each with the place of the field.
    pub(super) shared: HashMap<usize, Vec<(usize, usize)>>,
    /// The same for the types that something reads in bytes of their own.
    apart: HashMap<usize, Vec<(usize, usize)>>,
    /// Whether the stream of a structure is moved by an instance that names
    /// it with `io`, or something is read that no description of Kaitai
    /// has, whose expressions are not looked at.
    other: bool,
    /// How much was gone through.
    pub(super) seen: Cell<usize>,
}

/// What is known of the instances that have no position and take bytes.
#[derive(Default)]
pub(super) struct Unplaced<'a> {
    asks: Option<Rc<Asks<'a>>>,
    /// Those of each type that was looked at, by their places among its
    /// instances, each with where it is read or why that is not known.
    known: HashMap<usize, HashMap<usize, Result<Stands, &'static str>>>,
    /// Where the stream stands for the instances of the same types, once
    /// their sequence is read, when one of these is read by then.
    pub(super) turns: HashMap<usize, Rc<Turns>>,
    /// The fields that ask for one that is read when the run asks for it,
    /// each in its type.
    asking: HashSet<(usize, usize)>,
}

/// What is said of a field, and when it is worked out.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Said {
    Cond,
    Count,
    /// What is switched on.
    On,
    Size,
    /// The arguments of a type that is read in the same stream.
    Args,
    /// Whether the element that was read is the last.
    Until,
    /// What is checked of what was read.
    Valid,
    /// Once the field has begun to read, or whether it asks is not known.
    Later,
}

/// The expressions of a field.
pub(super) fn said(attr: &Attr) -> Vec<(Said, &Expr)> {
    let mut all: Vec<(Said, &Expr)> = attr.cond.iter().map(|cond| (Said::Cond, cond)).collect();
    match &attr.repeat {
        Some(Repeat::Times(count)) => all.push((Said::Count, count)),
        Some(Repeat::Until(until)) => all.push((Said::Until, until)),
        Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
    }
    if let Some(Extent::Sized {
        size: Size::Bytes(size),
        ..
    }) = &attr.extent
    {
        // A choice asks for it in some of its cases.
        all.push(match may_stand(attr) {
            true => (Said::Later, size),
            false => (Said::Size, size),
        });
    }
    let same = attr.extent.is_none();
    let mut left = vec![(&attr.what, same)];
    while let Some((what, always)) = left.pop() {
        match what {
            What::User { args, .. } => {
                let when = if always { Said::Args } else { Said::Later };
                all.extend(args.iter().map(|arg| (when, arg)));
            }
            What::Switch(choice) => {
                all.push((Said::On, &choice.on));
                for (key, what) in &choice.cases {
                    all.extend(key.iter().map(|key| (Said::Later, key)));
                    left.push((what, false));
                }
            }
            _ => {}
        }
    }
    match &attr.process {
        Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => all.push((Said::Later, by)),
        Some(Process::Custom { args, .. }) => all.extend(args.iter().map(|arg| (Said::Later, arg))),
        Some(Process::Zlib) | None => {}
    }
    if let Some(Valid {
        eq,
        min,
        max,
        any_of,
        expr,
        ..
    }) = &attr.valid
    {
        let one = [eq, min, max, expr].into_iter().flatten();
        all.extend(one.chain(any_of).map(|valid| (Said::Valid, valid)));
    }
    all.extend(attr.parent.iter().map(|parent| (Said::Later, parent)));
    let codecs = attr.codec_choices().flat_map(Switch::exprs);
    all.extend(codecs.map(|expr| (Said::Later, expr)));
    let joined = attr.joined.iter();
    all.extend(joined.map(|joined| (Said::Later, &joined.of)));
    all
}

/// The expressions of a field that are worked out whatever the file says,
/// before it reads anything, in this order.
pub(super) fn said_first(attr: &Attr) -> impl Iterator<Item = &Expr> {
    let first: &[Said] = match (&attr.cond, &attr.repeat) {
        (Some(_), _) => &[Said::Cond],
        (None, Some(Repeat::Times(_))) => &[Said::Count],
        (None, Some(_)) => &[],
        (None, None) => &[Said::On, Said::Size, Said::Args],
    };
    first.iter().flat_map(|when| {
        let exprs = said(attr).into_iter().filter(move |(said, _)| said == when);
        exprs.map(|(_, expr)| expr)
    })
}

/// Whether a field is something that no description of Kaitai has.
fn is_other(attr: &Attr) -> bool {
    let mut left = vec![&attr.what];
    while let Some(what) = left.pop() {
        match what {
            What::Switch(choice) => left.extend(choice.cases.iter().map(|(_, what)| what)),
            What::Text(_) | What::Composite { .. } | What::TypeParam(_) => return true,
            _ => {}
        }
    }
    // A layer stands over counted bytes, as a `process` does.
    false
}

impl<'a> Asks<'a> {
    pub(super) fn of(lowerer: &Lowerer<'a>) -> Asks<'a> {
        let mut asks = Asks::default();
        for (index, node) in lowerer.nodes.iter().enumerate() {
            asks.of_type(lowerer, index, node.ty);
            let reads = lowerer.reads_of(index);
            for one in &reads {
                let readers = match one.shared {
                    true => &mut asks.shared,
                    false => &mut asks.apart,
                };
                readers.entry(one.ty).or_default().push((index, one.place));
            }
            asks.reads.push(reads);
        }
        let there = asks.streams.iter().map(|(by, _)| *by).collect();
        asks.there = asks.through(&lowerer.nodes, there);
        asks
    }

    /// The fields that read a type, each by its type and its place there.
    pub(super) fn readers(&self, ty: usize) -> impl Iterator<Item = (usize, usize)> {
        let all = [&self.shared, &self.apart].into_iter();
        all.flat_map(move |readers| readers.get(&ty).into_iter().flatten().copied())
    }

    /// The types that the fields of a type read, and those that these read,
    /// in turn: of the fields whose places `from` takes. With `shared`, only
    /// those that are read in the same stream. One that is read in another
    /// by the key `io` is taken for one of them.
    pub(super) fn below(
        &self,
        ty: usize,
        shared: bool,
        from: impl Fn(usize) -> bool,
    ) -> HashSet<usize> {
        let taken = |one: &&Reads| !shared || one.shared;
        let first = self.reads[ty].iter().filter(|one| from(one.place));
        let mut left: Vec<usize> = first.filter(taken).map(|one| one.ty).collect();
        let mut found = HashSet::new();
        while let Some(ty) = left.pop() {
            if found.insert(ty) {
                let reads = &self.reads[ty];
                self.seen.set(self.seen.get() + 1 + reads.len());
                left.extend(reads.iter().filter(taken).map(|one| one.ty));
            }
        }
        found
    }

    /// The types that one reads, and those that these read, each with the
    /// first place that does: what they compute is asked for by the turn of
    /// any instance after it.
    pub(super) fn first_read(&self, ty: usize) -> HashMap<usize, usize> {
        let reads = &self.reads[ty];
        let mut first: HashMap<usize, usize> = HashMap::new();
        for one in reads {
            let mut left = vec![one.ty];
            while let Some(ty) = left.pop() {
                self.seen.set(self.seen.get() + 1);
                if let Entry::Vacant(free) = first.entry(ty) {
                    free.insert(one.place);
                    left.extend(self.reads[ty].iter().map(|one| one.ty));
                }
            }
        }
        first
    }

    fn of_type(&mut self, lowerer: &Lowerer<'a>, index: usize, ty: &'a Type) {
        if let Some(Endian::Switch(choice)) = &ty.endian {
            self.named((index, Asker::Order), &choice.on);
            let keys = choice.cases.iter().filter_map(|(key, _)| key.as_ref());
            keys.for_each(|key| self.named((index, Asker::Order), key));
        }
        for (field, attr) in ty.seq.iter().enumerate() {
            self.other |= is_other(attr);
            for (when, expr) in said(attr) {
                let asker = match when {
                    Said::Until | Said::Valid | Said::Later => Asker::Reading(field),
                    _ => Asker::Field(field),
                };
                self.named((index, asker), expr);
            }
            self.shown(lowerer, (index, Asker::Reading(field)), attr);
        }
        for (nth, instance) in ty.instances.iter().enumerate() {
            match &instance.body {
                InstanceBody::Value { value, cond, .. } => {
                    for expr in [value].into_iter().chain(cond) {
                        self.named((index, Asker::Value(nth)), expr);
                    }
                }
                InstanceBody::Read { pos, io, attr } => {
                    self.other |= is_other(attr);
                    self.other |= lowerer.moves_another(index, instance);
                    for expr in pos.iter().chain(io) {
                        self.named((index, Asker::Place(nth)), expr);
                    }
                    for (when, expr) in said(attr) {
                        let asker = match when {
                            Said::Cond => Asker::Place(nth),
                            _ => Asker::Placed(nth),
                        };
                        self.named((index, asker), expr);
                    }
                    self.shown(lowerer, (index, Asker::Placed(nth)), attr);
                }
            }
        }
    }

    /// Notes the streams that a function is handed: it is told where they
    /// stand, though no expression asks.
    fn shown(&mut self, lowerer: &Lowerer<'a>, by: (usize, Asker), attr: &'a Attr) {
        let mut left: Vec<&'a Expr> = Vec::new();
        if let Some(Process::Custom { args, .. }) = &attr.process {
            left.extend(args);
        }
        let mut read = vec![&attr.what];
        while let Some(what) = read.pop() {
            match what {
                What::Switch(choice) => read.extend(choice.cases.iter().map(|(_, what)| what)),
                What::User { args, .. } => {
                    let outside = lowerer.structure_of(by.0, what);
                    if outside.is_some_and(|ty| lowerer.is_opaque(ty)) {
                        left.extend(args);
                    }
                }
                _ => {}
            }
        }
        while let Some(expr) = left.pop() {
            match expr {
                Expr::Array(items) => left.extend(items),
                Expr::Name(name) if name == "_io" => self.here.entry(by.0).or_default().push(by),
                expr if lowerer.is_one_stream(by.0, expr) => self.streams.push((by, expr)),
                _ => {}
            }
        }
    }

    /// Notes what an expression names.
    fn named(&mut self, by: (usize, Asker), expr: &'a Expr) {
        let mut left = vec![expr];
        while let Some(expr) = left.pop() {
            match expr {
                Expr::Name(name) => self.names.entry((by.0, name)).or_default().push(by),
                Expr::Member(base, name) => {
                    self.members.entry(name).or_default().push(by);
                    match (name.as_str(), &**base) {
                        ("pos" | "eof", Expr::Name(io)) if io == "_io" => {
                            self.here.entry(by.0).or_default().push(by);
                        }
                        ("pos" | "eof", stream) => self.streams.push((by, stream)),
                        _ => {}
                    }
                }
                _ => {}
            }
            left.extend(expr.parts());
        }
    }

    /// Everything that may ask for what these ask for: them, and what
    /// asks for the instances among them, in turn.
    pub(super) fn through(&self, nodes: &[Node<'a>], mut left: Askers) -> BTreeSet<(usize, Asker)> {
        let (mut seen, mut members) = (BTreeSet::new(), HashSet::new());
        while let Some((ty, asker)) = left.pop() {
            self.seen.set(self.seen.get() + 1);
            if !seen.insert((ty, asker)) {
                continue;
            }
            if let Some(index) = asker.instance() {
                left.extend(self.straight(nodes, ty, index, &mut members));
            }
        }
        seen
    }

    /// What asks for an instance by its name. Whoever asks for a member of
    /// that name was given once when `members` has it.
    fn straight(
        &self,
        nodes: &[Node<'a>],
        ty: usize,
        index: usize,
        members: &mut HashSet<&'a str>,
    ) -> Askers {
        let id = nodes[ty].ty.instances[index].id.as_str();
        let names = self.names.get(&(ty, id)).into_iter().flatten();
        let of_any = self.members.get(id).filter(|_| members.insert(id));
        names.chain(of_any.into_iter().flatten()).copied().collect()
    }

    /// Everything that may ask for an instance.
    pub(super) fn askers(
        &self,
        nodes: &[Node<'a>],
        ty: usize,
        index: usize,
    ) -> BTreeSet<(usize, Asker)> {
        self.through(nodes, self.straight(nodes, ty, index, &mut HashSet::new()))
    }
}

impl<'a> Lowerer<'a> {
    /// Where an instance with no position is read: `stream` is where the
    /// stream that `io` names starts and how many bytes it has, and `stands`
    /// what [`Lowerer::turn`] says of one that takes bytes.
    pub(super) fn wherever(
        &mut self,
        scope: &mut Scope,
        stream: Option<(Num, Num)>,
        attr: &Attr,
        turn: Option<Away>,
    ) -> Option<Away> {
        match (self.stands_somewhere(scope.ty, attr), &stream) {
            (Some(TAKES), None) => return turn,
            (Some(construct), _) => {
                self.refuse(scope, construct);
                return None;
            }
            (None, _) => {}
        }
        Some(match stream {
            None => Away::at(Num::Pos, Num::Pos + Num::Left),
            Some((start, size)) => Away {
                stream: Some(start.clone()),
                ..Away::at(start.clone(), start + size)
            },
        })
    }

    /// Why what an instance reads depends on where its stream stands.
    /// Nothing when it does not: it takes no byte, as many times as a
    /// number says.
    fn stands_somewhere(&self, ty: usize, attr: &Attr) -> Option<&'static str> {
        // A type that is not found is refused where it is read.
        let empty = |what: &What| match what {
            What::User { path, .. } => {
                let found = self.find_type(ty, path);
                let nothing = |callee: usize| self.nodes[callee].ty.seq.is_empty();
                found.is_none_or(|callee| nothing(callee) && !self.is_opaque(callee))
            }
            _ => false,
        };
        let nothing = match (&attr.extent, &attr.what) {
            (Some(_), What::Switch(_)) if may_stand(attr) => false,
            (Some(Extent::Sized { size, .. }), _) => matches!(size, Size::Bytes(Expr::Int(0))),
            (Some(Extent::Terminated(_)), _) => false,
            // With no case for the value nothing is read.
            (None, What::Switch(choice)) => choice.cases.iter().all(|(_, what)| empty(what)),
            (None, what) => empty(what),
        };
        match attr.repeat {
            _ if !nothing => Some(TAKES),
            None | Some(Repeat::Times(_) | Repeat::Until(_)) => None,
            // None is there at the end, and there is no end to it before.
            Some(Repeat::ToEnd | Repeat::Many { .. }) => Some(TAKES),
        }
    }

    /// Where an instance that has no position and takes bytes is read, if
    /// it is asked for when it is known to be: `scope` is what asks. Nothing
    /// for any other instance, and for one that is refused here.
    pub(super) fn turn(&mut self, scope: &mut Scope, index: usize) -> Option<Away> {
        let InstanceBody::Read {
            pos: None,
            io,
            attr,
        } = &self.nodes[scope.ty].ty.instances[index].body
        else {
            return None;
        };
        let own = self.other_stream(scope.ty, (None, io.as_ref())).is_none();
        if !own || self.stands_somewhere(scope.ty, attr) != Some(TAKES) {
            return None;
        }
        let known = self.unplaced_in(scope, scope.ty);
        let here = Num::Pos + Num::Left;
        let found = known.get(&index).copied().unwrap_or(Err(TAKES));
        let itself = scope.home.is_none() && scope.again.is_none() && scope.doubt.is_none();
        let ended = scope.read == self.nodes[scope.ty].ty.seq.len();
        let found = match found {
            Ok(Stands::ByRun { last }) if scope.is_over() => Ok(Stands::After { last, more: true }),
            found => found,
        };
        match found {
            Ok(Stands::Before { field, last })
                if itself
                    && scope.reading.is_none()
                    && scope.read == field
                    && last.is_none_or(|last| scope.done.contains(&last)) =>
            {
                Some(Away {
                    in_line: true,
                    ..Away::at(Num::Pos, here)
                })
            }
            Ok(Stands::ByRun { .. }) if itself && scope.reading.is_none() && !scope.is_over() => {
                Some(Away {
                    next: Some(scope.resumes()),
                    ..Away::at(Num::Pos, here)
                })
            }
            Ok(Stands::After { last, more })
                if ended && self.not_read_yet(scope, last).is_none() =>
            {
                scope.wanders.after = Some(index);
                let next = (more || self.goes_on(scope.ty)).then(|| scope.resumes());
                // Those of what the type reads last are read by then.
                let below = self.went_below(scope);
                let starts = below.clone().unwrap_or(Num::Pos);
                scope.first(next.map(|next| set(next, starts.clone())));
                Some(Away {
                    good: below.map(|below| check(below.at_least(0))),
                    next,
                    ..Away::at(starts, here)
                })
            }
            Ok(Stands::After { last, more })
                if ended && self.not_read_yet(scope, last) == scope.wanders.after =>
            {
                scope.wanders.after = Some(index);
                let next = scope.resumes();
                Some(Away {
                    good: Some(check(slot(next).at_least(0))),
                    next: (more || self.goes_on(scope.ty)).then_some(next),
                    ..Away::at(slot(next), here)
                })
            }
            found => {
                let construct = match found {
                    Err(construct) => construct,
                    Ok(Stands::After { .. }) if ended => NOT_READ,
                    Ok(_) => ELSEWHERE,
                };
                let at = std::mem::replace(&mut scope.at, self.path_of(scope.ty, index));
                self.refuse(scope, construct);
                scope.at = at;
                None
            }
        }
    }

    pub(super) fn path_of(&self, ty: usize, index: usize) -> String {
        let node = &self.nodes[ty];
        format!("{}/{}", node.path, node.ty.instances[index].id)
    }

    /// What is known of the instances of a type that have no position and
    /// take bytes.
    fn unplaced_in(
        &mut self,
        scope: &Scope,
        ty: usize,
    ) -> HashMap<usize, Result<Stands, &'static str>> {
        if let Some(known) = self.unplaced.known.get(&ty) {
            return known.clone();
        }
        let asks = self.who_asks();
        // It goes through what the type reads, and through what asks: each
        // a few times at most for each instance.
        let seen = asks.seen.get();
        let (known, turns) = self.all_stand(ty, &self.that_take(ty), &asks);
        let by_run = |(index, stands): (&usize, &Result<Stands, _>)| {
            matches!(stands, Ok(Stands::ByRun { .. })).then_some(*index)
        };
        let by_run: Vec<usize> = known.iter().filter_map(by_run).collect();
        for &index in &by_run {
            for (_, asker) in asks.askers(&self.nodes, ty, index) {
                if let Asker::Field(field) = asker {
                    self.unplaced.asking.insert((ty, field));
                }
            }
        }
        self.wait_for_the_run(ty, by_run);
        self.spend(&scope.at, 1 + asks.seen.get() - seen);
        self.unplaced
            .turns
            .extend(turns.map(|turns| (ty, Rc::new(turns))));
        self.unplaced.known.insert(ty, known.clone());
        known
    }

    /// The one with no position that is read after the sequence, and right
    /// after which the stream stands where it does after this one: what a
    /// field asked for whatever the file says is read by then, and the
    /// stream stands where it would have started.
    fn not_read_yet(&self, scope: &Scope, mut last: Option<usize>) -> Option<usize> {
        let (Some(turns), Some(by_then)) =
            (self.unplaced.turns.get(&scope.ty), scope.in_the_sequence())
        else {
            return last;
        };
        // Each starts after one that is read before it.
        for _ in 0..turns.read.len() {
            let Some(read) = last.filter(|one| by_then.contains(one)) else {
                break;
            };
            last = match turns.starts.get(&read) {
                Some(Stood::After(before)) => Some(*before),
                _ => None,
            };
        }
        last
    }

    /// Whether the field being written may ask for one that is read when the
    /// run asks for it: the stream is then moved while its expressions are
    /// worked out.
    pub(super) fn moves_as_it_asks(&self, scope: &Scope) -> bool {
        self.unplaced.asking.contains(&(scope.ty, scope.read))
    }

    pub(super) fn who_asks(&mut self) -> Rc<Asks<'a>> {
        let asks = match &self.unplaced.asks {
            Some(asks) => Rc::clone(asks),
            None => Rc::new(Asks::of(self)),
        };
        self.unplaced.asks = Some(Rc::clone(&asks));
        asks
    }

    /// The same, where they were gathered before.
    pub(super) fn known_asks(&self) -> Option<&Asks<'a>> {
        self.unplaced.asks.as_deref()
    }

    /// Which of the instances left aside may ask for one from where their
    /// bytes are: in a key of their own, or in what is read there. With
    /// `anywhere`, those that ask for it to know their place too. How much
    /// was gone through to know.
    pub(super) fn asked_by_aside(
        &mut self,
        (ty, index): (usize, usize),
        anywhere: bool,
    ) -> (Instances, usize) {
        let asks = self.who_asks();
        let seen = asks.seen.get();
        let (mut keys, mut inside) = (Instances::new(), HashSet::new());
        for (of, asker) in asks.askers(&self.nodes, ty, index) {
            let of = self.first_of(of);
            match asker {
                Asker::Place(index) if anywhere => _ = keys.insert((of, index)),
                Asker::Place(_) | Asker::Value(_) => {}
                Asker::Placed(index) => _ = (keys.insert((of, index)), inside.insert(of)),
                Asker::Field(_) | Asker::Reading(_) | Asker::Order => _ = inside.insert(of),
            }
        }
        let asking = |&&(of, index): &&(usize, usize)| {
            let place = self.nodes[of].ty.seq.len() + index;
            let below = asks.below(of, false, |one| one == place);
            keys.contains(&(of, index))
                || below.iter().any(|ty| inside.contains(&self.first_of(*ty)))
        };
        let found = self.aside.iter().filter(asking).copied().collect();
        (found, asks.seen.get() - seen)
    }

    /// Which instances of a type read structures that may ask for this one of
    /// it. Counts what it goes through.
    pub(super) fn asked_inside(
        &self,
        ty: usize,
        index: usize,
        steps: &mut usize,
    ) -> BTreeSet<usize> {
        let Some(asks) = self.unplaced.asks.as_deref() else {
            return BTreeSet::new();
        };
        let (seen, after) = (asks.seen.get(), self.nodes[ty].ty.seq.len());
        let askers = asks.askers(&self.nodes, ty, index);
        let askers: HashSet<usize> = askers.iter().map(|(of, _)| self.first_of(*of)).collect();
        let asks_inside = |one: &usize| {
            let below = asks.below(ty, false, |place| place == after + one);
            below.iter().any(|ty| askers.contains(&self.first_of(*ty)))
        };
        let all = 0..self.nodes[ty].ty.instances.len();
        let found = all.filter(asks_inside).collect();
        *steps += asks.seen.get() - seen;
        found
    }

    /// Whether a structure above a type, as these names lead to it from the
    /// type, is read from the same stream. Nothing when that is not known:
    /// it is so for some of what reads the type and not for the rest, or a
    /// key says which structure is `_parent`.
    pub(super) fn is_in_stream_of(&mut self, scope: &Scope, above: &[&str]) -> Option<bool> {
        let asks = self.who_asks();
        let mut level = BTreeSet::from([scope.ty]);
        for name in above {
            let (mut left, mut seen) = (level, BTreeSet::new());
            let mut next = BTreeSet::new();
            let (mut apart, mut steps) = (false, 1);
            while let Some(ty) = left.pop_first() {
                // A type that is not nested is its own `_root`.
                if *name == "_root" && self.nodes[ty].parent.is_none() {
                    next.insert(ty);
                    continue;
                }
                if !seen.insert(ty) {
                    continue;
                }
                let shared = asks.shared.get(&ty).into_iter().flatten();
                apart |= asks.apart.contains_key(&ty);
                for &(reader, place) in shared {
                    steps += 1;
                    let said = self.attr_at(reader, place).parent.is_some();
                    let named = self.stream_named_by(reader, place).is_some();
                    if named || said && *name == "_parent" {
                        return None;
                    }
                    match *name {
                        "_root" => left.insert(reader),
                        _ => next.insert(reader),
                    };
                }
            }
            self.spend(&scope.at, steps);
            // Read apart, whichever way leads there.
            if apart {
                return next.is_empty().then_some(false);
            }
            level = next;
        }
        Some(true)
    }

    /// The same of a structure of the type `above` that a field names, as
    /// `_root.p` does in what `p` reads: it is above when all that reads the
    /// type that asks is in one of its type, and that is the one named when
    /// nothing else reads its type.
    pub(super) fn is_in_stream_with(&mut self, scope: &Scope, above: usize) -> Option<bool> {
        let asks = self.who_asks();
        let (mut left, mut seen) = (BTreeSet::from([scope.ty]), BTreeSet::new());
        let (mut inside, mut outside, mut steps) = (false, false, 1);
        while let Some(ty) = left.pop_first() {
            if ty == above {
                inside = true;
                continue;
            }
            if !seen.insert(ty) {
                continue;
            }
            outside |= self.nodes[ty].parent.is_none() || asks.apart.contains_key(&ty);
            for &(reader, place) in asks.shared.get(&ty).into_iter().flatten() {
                steps += 1;
                match self.stream_named_by(reader, place) {
                    Some(_) => outside = true,
                    None => _ = left.insert(reader),
                }
            }
        }
        self.spend(&scope.at, steps);
        match (inside, outside) {
            (false, _) => Some(false),
            (true, false) if self.readers[above] == 1 => Some(true),
            (true, _) => None,
        }
    }

    /// Whether the stream was moved by an instance with no position when an
    /// instance that is read once the sequence is asks where it stands,
    /// before it goes to its own place: by one that is written before it,
    /// or in what the sequence holds.
    pub(super) fn was_moved(&mut self, scope: &Scope) -> bool {
        scope.ahead && self.moved_by_then(scope)
    }

    /// The same wherever the plan goes for that instance.
    pub(super) fn moved_by_then(&mut self, scope: &Scope) -> bool {
        let after = self.nodes[scope.ty].ty.seq.len();
        let index = match scope.reading {
            Some(place) if scope.read == after => place - after,
            _ => return false,
        };
        let own = match self.stood_for(scope, index) {
            Some((_, Some(stood))) => stood != Stood::Ended,
            Some(_) => true,
            None => false,
        };
        own || self.moves_below(scope, scope.ty, after)
    }

    /// The instance that asks where the stream stands, and what is known of
    /// that for it: for what is read in it, where it left the stream. Nothing
    /// where none of those of the type moves the stream then.
    fn stood_for(&mut self, scope: &Scope, reading: usize) -> Option<(usize, Option<Stood>)> {
        let ty = scope.ty;
        if self.that_take(ty).is_empty() {
            return None;
        }
        let known = self.unplaced_in(scope, ty);
        let before = |stands: &Result<Stands, _>| matches!(stands, Ok(Stands::Before { .. }));
        if known.values().all(before) {
            return None;
        }
        let inside = scope.expanding.last().is_some_and(|one| one == INSIDE);
        let instances = &self.nodes[ty].ty.instances;
        let named = |id: &String| instances.iter().position(|one| one.id == *id);
        let index = scope.expanding.iter().rev().find_map(named);
        let index = index.unwrap_or(reading);
        let turns = self.unplaced.turns.get(&ty);
        let stood = turns.and_then(|turns| match turns.said.get(&index) {
            Some(stood) if !inside => Some(*stood),
            _ => turns.left.get(&index).copied(),
        });
        let stood = stood.map(|stood| match stood {
            Stood::After(last) => match self.not_read_yet(scope, Some(last)) {
                Some(last) => Stood::After(last),
                None => Stood::Ended,
            },
            stood => stood,
        });
        Some((index, stood))
    }

    /// Where the stream of the type stands, or whether it is at its end, as
    /// `name` says, for an instance that says it once the sequence is read
    /// and after one that has no position. Nothing where none was read by
    /// then.
    pub(super) fn where_one_ended(&mut self, scope: &mut Scope, name: &str) -> Option<Num> {
        let after = self.nodes[scope.ty].ty.seq.len();
        let place = scope
            .reading
            .filter(|_| scope.ahead && scope.read == after)?;
        let index = place - after;
        let (_, Some(Stood::After(last))) = self.stood_for(scope, index)? else {
            return None;
        };
        // One with no position that is being read starts there.
        let starts = |index| {
            let starts = self.unplaced.turns[&scope.ty].starts.get(&index);
            matches!(starts, Some(Stood::After(one)) if self.not_read_yet(scope, Some(*one)) == Some(last))
        };
        let read = match scope.wanders.after {
            Some(one) => one == last || one == index && starts(index),
            None => false,
        };
        if !read {
            return Some(self.bad(scope, MOVED));
        }
        let ended = slot(scope.resumes());
        scope.demand(ended.clone().at_least(0), Vec::new());
        Some(match name {
            "eof" => ended.is(Num::Pos + Num::Left),
            _ => ended - self.start(scope),
        })
    }

    /// The instances with no position that are read before the turn of this
    /// one, once the sequence is read: one that is computed may ask for them,
    /// or one that is written after them.
    pub(super) fn read_before(&mut self, scope: &Scope, index: usize) -> Vec<usize> {
        if self.that_take(scope.ty).is_empty() {
            return Vec::new();
        }
        let known = self.unplaced_in(scope, scope.ty);
        let Some(turns) = self.unplaced.turns.get(&scope.ty) else {
            return Vec::new();
        };
        if known.values().any(Result::is_err) || !(known.contains_key(&index) || turns.says_so()) {
            return Vec::new();
        }
        let before = turns.before.get(&index).copied().unwrap_or_default();
        let read = turns.read.iter().take(before);
        let left = read.filter(|one| **one != index && !scope.done.contains(one));
        left.copied().collect()
    }

    /// Whether an instance of a type with no position, of those written
    /// before this one, is read once the sequence is, or is not read.
    fn moves_late(&mut self, scope: &Scope, ty: usize, before: usize) -> bool {
        !self.that_take(ty).is_empty() && {
            let known = self.unplaced_in(scope, ty);
            let mut known = known.iter().filter(|(one, _)| **one < before);
            known.any(|(_, stands)| !matches!(stands, Ok(Stands::Before { .. })))
        }
    }

    /// Whether any is, in what the first fields of a type read of its
    /// stream.
    fn moves_below(&mut self, scope: &Scope, ty: usize, fields: usize) -> bool {
        let asks = self.who_asks();
        let seen = asks.seen.get();
        let below = asks.below(ty, true, |place| place < fields);
        self.spend(&scope.at, 1 + asks.seen.get() - seen);
        // In one order, for what is spent to be the same each time.
        let below = BTreeSet::from_iter(below);
        below
            .into_iter()
            .any(|ty| self.moves_late(scope, ty, usize::MAX))
    }

    /// Whether an instance that is read once the sequence is, or what is
    /// read in it, asks where the stream of another structure stands when an
    /// instance with no position may have moved that: `named` is the
    /// structure, as it is named from the type.
    pub(super) fn is_moved_there(&mut self, scope: &Scope, named: &Expr) -> bool {
        let reading = scope.reading.filter(|_| scope.is_over());
        let Some(place) = reading.filter(|_| self.any_unplaced()) else {
            return false;
        };
        let index = place - self.nodes[scope.ty].ty.seq.len();
        let named = self.structure_at(scope.ty, named);
        let (moved, steps) = self.has_moved(named, (scope.ty, index));
        self.spend(&scope.at, steps);
        moved
    }

    /// Those instances of a type.
    pub(super) fn that_take(&self, ty: usize) -> Vec<usize> {
        let takes = |one: &Instance| match &one.body {
            InstanceBody::Read {
                pos: None,
                io,
                attr,
            } => {
                let own = self.other_stream(ty, (None, io.as_ref())).is_none();
                own && self.stands_somewhere(ty, attr) == Some(TAKES)
            }
            _ => false,
        };
        let all = self.nodes[ty].ty.instances.iter().enumerate();
        all.filter(|(_, one)| takes(one))
            .map(|(index, _)| index)
            .collect()
    }

    /// Whether a type has one.
    pub(super) fn takes_unplaced(&self, ty: usize) -> bool {
        !self.that_take(ty).is_empty()
    }

    /// The instance of a type that is read once its sequence is for the field
    /// after the structure.
    pub(super) fn read_for_the_next(&mut self, scope: &Scope) -> Option<usize> {
        if self.that_take(scope.ty).is_empty() {
            return None;
        }
        // What is gone through to know is for an instance to spend, where no
        // field may ask.
        self.who_asks();
        self.is_followed(scope.ty)?;
        let after = self.nodes[scope.ty].ty.seq.len();
        let known = self.unplaced_in(scope, scope.ty);
        known.into_iter().find_map(|(index, stands)| match stands {
            Ok(Stands::Before { field, .. }) if field == after => Some(index),
            _ => None,
        })
    }

    /// Whether an instance with no position is read for a field that asks
    /// for it whatever the file says.
    pub(super) fn is_before(&self, ty: usize, index: usize) -> bool {
        let known = self.unplaced.known.get(&ty);
        let stands = known.and_then(|known| known.get(&index));
        matches!(stands, Some(Ok(Stands::Before { .. })))
    }

    /// Whether any type has one, in its own stream or in another.
    pub(super) fn any_unplaced(&self) -> bool {
        self.nodes.iter().enumerate().any(|(ty, node)| {
            let mut instances = node.ty.instances.iter();
            self.takes_unplaced(ty) || instances.any(|one| self.moves_another(ty, one))
        })
    }

    /// Where the instances with no position of a type are read, and what is
    /// known of the others by then.
    fn all_stand(
        &self,
        ty: usize,
        taking: &[usize],
        asks: &Asks<'a>,
    ) -> (HashMap<usize, Result<Stands, &'static str>>, Option<Turns>) {
        let (mut known, turns) = self.by_themselves(ty, taking, asks);
        let left_unknown = |one: usize| {
            let (known, turns) = self.by_themselves(one, &self.that_take(one), asks);
            let known = known.values().all(|stands| match stands {
                Ok(Stands::ByRun { .. }) | Err(_) => false,
                Ok(_) => true,
            });
            !known || turns.is_some_and(|turns| turns.ends_after_one().is_none())
        };
        // One that is not read leaves the stream nobody knows where.
        if turns.is_some() && self.below_too(ty, asks).into_iter().any(left_unknown) {
            let after = known.values_mut();
            let after = after.filter(|stands| matches!(stands, Ok(Stands::After { .. })));
            after.for_each(|stands| *stands = Err(BESIDE));
        }
        (known, turns)
    }

    /// The same as if those of what the type reads were all read.
    fn by_themselves(
        &self,
        ty: usize,
        taking: &[usize],
        asks: &Asks<'a>,
    ) -> (HashMap<usize, Result<Stands, &'static str>>, Option<Turns>) {
        let all = taking
            .iter()
            .map(|index| (*index, asks.askers(&self.nodes, ty, *index)));
        let all: Vec<(usize, BTreeSet<(usize, Asker)>)> = all.collect();
        let mut known = HashMap::new();
        let mut after = Vec::new();
        for (index, askers) in all.iter().cloned() {
            let field = askers.iter().filter_map(|&(of, asker)| match asker {
                Asker::Field(field) | Asker::Reading(field) if of == ty => Some(field),
                _ => None,
            });
            // What chooses the byte order asks where the first field starts.
            let ordered = askers.contains(&(ty, Asker::Order)).then_some(Asker::Order);
            let stands = match ordered.or(field.min().map(Asker::Field)) {
                Some(first) => self.before(ty, index, first, &askers, asks),
                None if self.is_asked_next(ty, index, &askers, asks) => Ok(Stands::Before {
                    field: self.nodes[ty].ty.seq.len(),
                    last: None,
                }),
                None => {
                    after.push((index, askers));
                    continue;
                }
            };
            known.insert(index, stands);
        }
        self.in_turn(ty, &mut known);
        // Where the file says whether one is asked for, the run does.
        let unsure = |stands: &Result<Stands, _>| matches!(stands, Err(PERHAPS | WHERE));
        let by_run = known.values().any(unsure)
            && self.may_be_by_run(ty, &all, asks)
            && self.not_after(ty, &all, asks).is_none();
        if by_run {
            (known, after) = (HashMap::new(), all);
        }
        if after.is_empty() {
            return (known, None);
        }
        let refused = self.not_after(ty, &after, asks);
        // One that is refused moves the stream all the same.
        let refused = refused.or(known.values().find_map(|stands| stands.err()));
        let asked = known.keys().copied().collect();
        let turns = self.after_in_turn(ty, &after, asked, asks);
        let refused = refused.or_else(|| {
            let bits = self.goes_on_in_a_byte(ty, &turns.read, by_run, asks);
            bits.then_some(IN_A_BYTE)
        });
        let unsure = |(index, _): &&(usize, _)| turns.starts.get(index) == Some(&Stood::Unsure);
        let refused = refused.or_else(|| {
            let any = after.iter().find(unsure);
            any.map(|_| if after.len() > 1 { SEVERAL } else { ELSEWHERE })
        });
        for (index, _) in &after {
            let last = match turns.starts.get(index) {
                Some(Stood::After(last)) => Some(*last),
                _ => None,
            };
            let more = turns.goes_on_from(*index);
            let stands = match (refused, by_run) {
                (Some(construct), _) => Err(construct),
                (None, true) => Ok(Stands::ByRun { last }),
                (None, false) => Ok(Stands::After { last, more }),
            };
            known.insert(*index, stands);
        }
        (known, Some(turns))
    }

    /// Whether the instances of a type that have no position may all be read
    /// where the run first asks for them: only its fields ask for them while
    /// the sequence is read, each before it reads anything, and nothing
    /// starts or ends inside a byte. Where the stream stands is said by these
    /// fields themselves, or by others.
    fn may_be_by_run(
        &self,
        ty: usize,
        all: &[(usize, BTreeSet<(usize, Asker)>)],
        asks: &Asks<'a>,
    ) -> bool {
        let entered = asks.shared.contains_key(&ty) && self.has_bits() && !self.starts_whole(ty);
        let mut said = asks.here.get(&ty).cloned().unwrap_or_default();
        said.retain(|(_, one)| one.instance().is_some());
        let said = asks.through(&self.nodes, said);
        !entered
            && self.below_too(ty, asks).is_empty()
            && all.iter().all(|(index, askers)| {
                let ends = self.ends_in_a_byte(ty, *index);
                askers.iter().all(|&(of, asker)| match asker {
                    _ if of != ty => false,
                    Asker::Value(_) | Asker::Place(_) | Asker::Placed(_) => true,
                    Asker::Field(field) => {
                        !(ends || self.begun_before(ty, field) || said.contains(&(ty, asker)))
                    }
                    Asker::Reading(_) | Asker::Order => false,
                })
            })
    }

    /// In which order these are read once the sequence is, and where the
    /// stream stands for the other instances of the type by then.
    fn after_in_turn(
        &self,
        ty: usize,
        after: &[(usize, BTreeSet<(usize, Asker)>)],
        asked: BTreeSet<usize>,
        asks: &Asks<'a>,
    ) -> Turns {
        let taking = after.iter().map(|(index, _)| *index).collect();
        let (mut turns, steps) = self.turns_of(ty, &taking, asked);
        asks.seen.set(asks.seen.get() + steps);
        let holders = self.last_there(ty, asks).unwrap_or_default();
        let (read, seq) = (asks.first_read(ty), self.nodes[ty].ty.seq.len());
        // Where the stream stands for what asks first from outside.
        let outside = |index: usize, askers: &BTreeSet<(usize, Asker)>| {
            let first = askers.iter().filter_map(|(of, asker)| match asker {
                _ if *of == ty => None,
                Asker::Value(_) => match read.get(of)? {
                    place if *place < seq => Some(Stood::Ended),
                    place => (*place < seq + index).then_some(Stood::Unsure),
                },
                // Whoever reads the structure in bytes of its own may right
                // where it ended.
                _ => (!holders.contains(of)).then_some(Stood::Ended),
            });
            first.reduce(Stood::and)
        };
        if after
            .iter()
            .any(|(index, askers)| outside(*index, askers).is_some())
        {
            turns.forget();
        }
        // So may what is computed in another structure, before the turn of
        // this one.
        let beside = |index: usize, askers: &BTreeSet<(usize, Asker)>| {
            let mut computed = askers.iter().filter_map(|(of, asker)| match asker {
                Asker::Value(one) => Some((*of, *one)),
                _ => None,
            });
            computed.any(|one| one.0 != ty && self.has_turn_before(one, (ty, index), asks))
        };
        // Or for one of the type itself, that names what is computed there.
        let through = |index: usize, askers: &BTreeSet<(usize, Asker)>| {
            let mut through = BTreeSet::new();
            for (of, asker) in askers.iter().filter(|(of, _)| *of != ty) {
                if let Asker::Value(one) = asker {
                    through.extend(asks.askers(&self.nodes, *of, *one));
                }
            }
            let through = through.into_iter().filter_map(|(of, asker)| {
                let one = asker.instance().filter(|one| of == ty && *one < index);
                Some((one?, asker))
            });
            through.collect::<Vec<_>>()
        };
        for (index, askers) in after {
            if beside(*index, askers) {
                turns.or_before(*index, None, false);
            }
            for (one, asker) in through(*index, askers) {
                turns.or_before(*index, Some(one), !matches!(asker, Asker::Value(_)));
                // It is asked for from another place.
                if let Asker::Placed(_) = asker {
                    turns.starts.insert(*index, Stood::Unsure);
                }
            }
        }
        let said: Vec<usize> = turns.said.keys().copied().collect();
        for index in said {
            let askers = asks.askers(&self.nodes, ty, index);
            let first = outside(index, &askers);
            let first = first.or_else(|| beside(index, &askers).then_some(Stood::Ended));
            if let Some(first) = first {
                turns.or_from(index, first);
            }
        }
        turns
    }

    /// Whether an instance is read before what may ask for it first: a
    /// field, or what chooses the byte order.
    fn before(
        &self,
        ty: usize,
        index: usize,
        first: Asker,
        askers: &BTreeSet<(usize, Asker)>,
        asks: &Asks<'a>,
    ) -> Result<Stands, &'static str> {
        let this = self.nodes[ty].ty;
        let (field, asks_first) = match (first, &this.endian) {
            (Asker::Field(field), _) => (field, self.asks_first(ty, &this.seq[field], index)),
            (_, Some(Endian::Switch(choice))) => {
                (0, self.always_asked(ty, &choice.on).contains(&index))
            }
            _ => (0, false),
        };
        // What was read before the field, and what an instance reads that was
        // asked for by then, may have asked before it.
        let after = this.seq.len();
        let read = asks.below(ty, false, |place| {
            self.may_be_read_by(ty, place, field, asks)
        });
        let elsewhere =
            |&(of, asker): &(usize, Asker)| read.contains(&of) && !matches!(asker, Asker::Value(_));
        let itself = asks.below(ty, false, |place| place == after + index);
        let stands = asks.here.get(&ty).cloned().unwrap_or_default();
        let stands = asks.through(&self.nodes, stands);
        // The bits left where the field starts, and those that the
        // instance leaves: both start with whole bytes, or nothing is said.
        // Those left are forgotten when the first one that is read there
        // starts with whole bytes.
        let entered = asks.shared.contains_key(&ty) && self.has_bits() && !self.starts_whole(ty);
        let left = entered || self.begun_before(ty, field);
        let next = this
            .seq
            .get(field)
            .is_some_and(|attr| self.closes(ty, attr));
        let over = next || self.is_passed_over(ty, field);
        let passed = !left || over && self.instance_closes(ty, index);
        let passes = !self.ends_in_a_byte(ty, index) || next;
        if asks.other || itself.contains(&ty) || askers.iter().any(elsewhere) {
            Err(ELSEWHERE)
        } else if !asks_first {
            Err(PERHAPS)
        } else if stands.union(&asks.there).any(|one| *one == (ty, first)) {
            Err(WHERE)
        } else if !passed || !passes {
            Err(IN_A_BYTE)
        } else {
            Ok(Stands::Before { field, last: None })
        }
    }

    /// Whether what is at this place of a type may have been read before one
    /// of its fields has, or before all of them have where that is how many
    /// there are: a field before it, or an instance that one of these asks
    /// for, or something that is read elsewhere.
    fn may_be_read_by(&self, ty: usize, place: usize, field: usize, asks: &Asks<'a>) -> bool {
        let Some(index) = place.checked_sub(self.nodes[ty].ty.seq.len()) else {
            return place < field;
        };
        // Who asks for an instance that asks is among them too.
        let askers = asks.askers(&self.nodes, ty, index);
        askers.iter().any(|&(of, asker)| match asker {
            Asker::Value(_) => false,
            Asker::Place(_) | Asker::Placed(_) if of == ty => false,
            Asker::Field(one) | Asker::Reading(one) if of == ty => one <= field,
            _ => true,
        })
    }

    /// Puts the instances that one field asks for in the order in which it
    /// does.
    fn in_turn(&self, ty: usize, known: &mut HashMap<usize, Result<Stands, &'static str>>) {
        let this = self.nodes[ty].ty;
        let mut fields: HashMap<usize, Vec<usize>> = HashMap::new();
        for (&index, stands) in &*known {
            if let Ok(Stands::Before { field, .. }) = *stands {
                fields.entry(field).or_default().push(index);
            }
        }
        for (field, some) in fields.into_iter().filter(|(_, some)| some.len() > 1) {
            // What chooses the byte order asks before the first field.
            let mut asked = Vec::new();
            if let Some(Endian::Switch(choice)) = this.endian.as_ref().filter(|_| field == 0) {
                asked.extend(self.always_asked(ty, &choice.on));
            }
            if let Some(attr) = this.seq.get(field) {
                let exprs = said_first(attr);
                asked.extend(exprs.flat_map(|expr| self.always_asked(ty, expr)));
            }
            // One that two of them ask for is read for the first.
            let mut seen = HashSet::new();
            asked.retain(|index| some.contains(index) && seen.insert(*index));
            let mut last: Option<usize> = None;
            for index in asked {
                let inside = last.is_some_and(|last| self.ends_in_a_byte(ty, last));
                let stands = match inside && !self.instance_closes(ty, index) {
                    true => Err(IN_A_BYTE),
                    false => Ok(Stands::Before { field, last }),
                };
                known.insert(index, stands);
                last = Some(index);
            }
        }
    }

    /// Whether an instance starts by reading whole bytes, whatever happens.
    pub(super) fn instance_closes(&self, ty: usize, index: usize) -> bool {
        self.closes(ty, self.attr_at(ty, self.nodes[ty].ty.seq.len() + index))
    }

    /// Whether one of these, read after the sequence in this order, may go on
    /// from bits that are left of a byte: those of the sequence, or of the
    /// one before it. With `by_run`, any may have been read before.
    fn goes_on_in_a_byte(&self, ty: usize, order: &[usize], by_run: bool, asks: &Asks<'a>) -> bool {
        let shares = asks.shared.contains_key(&ty) && self.has_bits() && !self.starts_whole(ty);
        let ended = shares || self.ends_inside_a_byte(ty);
        let mut inside = ended;
        order.iter().any(|&index| {
            let goes_on = inside && !self.instance_closes(ty, index);
            inside = self.ends_in_a_byte(ty, index) || by_run && ended;
            goes_on
        })
    }

    /// Why these instances are not read after the sequence, one after the
    /// other.
    fn not_after(
        &self,
        ty: usize,
        after: &[(usize, BTreeSet<(usize, Asker)>)],
        asks: &Asks<'a>,
    ) -> Option<&'static str> {
        if asks.other {
            return Some(ELSEWHERE);
        }
        let holders = match self.last_there(ty, asks) {
            Ok(holders) => holders,
            Err(construct) => return Some(construct),
        };
        if let Some(construct) = self.not_after_below(ty, after, asks) {
            return Some(construct);
        }
        if after
            .iter()
            .any(|(index, _)| self.is_moved_before(ty, *index, asks))
        {
            return Some(ELSEWHERE);
        }
        let asked = |(_, asker): &(usize, Asker)| !matches!(asker, Asker::Value(_));
        // Those that the instances of the type ask for are gone through
        // ([`Turns`]), with what is computed anywhere, and what holds the
        // structure asks once all of these are read. Anything else asks in
        // an order of its own.
        let early = |(of, asker): &(usize, Asker)| match asker {
            _ if *of == ty => false,
            Asker::Value(_) => false,
            Asker::Place(_) | Asker::Placed(_) => !holders.contains(of),
            _ => true,
        };
        if after.len() > 1 && after.iter().any(|(_, askers)| askers.iter().any(early)) {
            return Some(SEVERAL);
        }
        // What is read in the structure asks before the structure is read
        // whole, and an instance once its place is found asks from there: but
        // for what those read that come after, and that no field asks for.
        let seq = self.nodes[ty].ty.seq.len();
        let elsewhere = |last: usize, askers: &BTreeSet<(usize, Asker)>| {
            let read = asks.below(ty, false, |place| {
                place <= seq + last || self.may_be_read_by(ty, place, seq, asks)
            });
            askers.iter().any(|&(of, asker)| match asker {
                Asker::Value(_) => false,
                Asker::Place(index) | Asker::Placed(index) if of == ty && index > last => false,
                _ => read.contains(&of),
            })
        };
        if after.iter().any(|(last, askers)| elsewhere(*last, askers)) {
            return Some(ELSEWHERE);
        }
        // Where a stream stands is told as if nothing had moved it, but to
        // the instances that are read after these ([`MOVED`]).
        let here = asks.here.get(&ty).cloned().unwrap_or_default();
        let here = asks.through(&self.nodes, here);
        let moved = |&(of, asker): &(usize, Asker)| match asker {
            Asker::Value(_) => false,
            Asker::Field(_) | Asker::Reading(_) | Asker::Order => of != ty,
            Asker::Place(_) | Asker::Placed(_) => of != ty,
        };
        // Neither is it where the structure is the last field of others:
        // their fields are read before.
        let around = holders.iter().any(|&holder| {
            let here = asks.here.get(&holder).cloned().unwrap_or_default();
            let here = asks.through(&self.nodes, here);
            let asked = |(_, asker): &(usize, Asker)| !matches!(asker, Asker::Value(_));
            here.iter().any(|one| asked(one) && one.0 != holder)
        });
        let any = around || here.iter().any(moved) || asks.there.iter().any(asked);
        any.then_some(WHERE)
    }

    /// The types that read this one in their own stream, and those that read
    /// these, when nothing else is read in the stream once the sequence of
    /// this one is, and nothing beside it has an instance that stands
    /// nowhere; why that is not so otherwise. What this one reads itself is
    /// looked at apart ([`super::went_on`]).
    fn last_there(&self, ty: usize, asks: &Asks<'a>) -> Result<BTreeSet<usize>, &'static str> {
        let has_one = |ty: &usize| !self.that_take(*ty).is_empty();
        let mut holders = BTreeSet::new();
        let mut left = vec![ty];
        while let Some(ty) = left.pop() {
            for &(holder, place) in asks.shared.get(&ty).into_iter().flatten() {
                asks.seen.set(asks.seen.get() + 1);
                let seq = &self.nodes[holder].ty.seq;
                let last = place + 1 == seq.len() && seq[place].repeat.is_none();
                if !last {
                    return Err(SHARED);
                }
                if !holders.insert(holder) {
                    continue;
                }
                let beside = asks.below(holder, true, |other| other != place);
                if beside.iter().any(has_one) {
                    return Err(BESIDE);
                }
                left.push(holder);
            }
        }
        Ok(holders)
    }

    /// The fields that read a type in their own stream, each by its type and
    /// its place there; with `any`, those that read it in bytes of its own
    /// too.
    pub(super) fn readers_of(&self, ty: usize, any: bool) -> Vec<(usize, usize)> {
        let asks = self.unplaced.asks.as_deref();
        let apart = asks.and_then(|asks| asks.apart.get(&ty).filter(|_| any));
        let shared = asks.and_then(|asks| asks.shared.get(&ty));
        shared.into_iter().chain(apart).flatten().copied().collect()
    }

    /// Whether something reads a type in its own stream, and whether
    /// something reads it in one of its own, as the first type of all is.
    pub(super) fn how_read(&mut self, ty: usize) -> (bool, bool) {
        let asks = self.who_asks();
        let first = self.roots.first() == Some(&ty);
        let apart = first || asks.apart.contains_key(&ty);
        (asks.shared.contains_key(&ty), apart)
    }

    /// Whether a type is the last thing read of its stream, whatever reads
    /// it: a stream of its own, or one that ends with it. With `above`, the
    /// same of each stream that a structure around it has.
    pub(super) fn ends_the_stream(&mut self, scope: &Scope, ty: usize, above: bool) -> bool {
        self.who_asks();
        let (mut left, mut seen, mut steps) = (vec![ty], BTreeSet::new(), 1);
        let mut last = true;
        while let Some(ty) = left.pop().filter(|_| last) {
            for (reader, place) in self.readers_of(ty, above) {
                steps += 1;
                let seq = &self.nodes[reader].ty.seq;
                last &= place + 1 == seq.len() && seq[place].repeat.is_none();
                left.extend(seen.insert(reader).then_some(reader));
            }
        }
        self.spend(&scope.at, steps);
        last
    }

    /// What a type reads, field by field.
    fn reads_of(&self, ty: usize) -> Vec<Reads> {
        let this = self.nodes[ty].ty;
        let fields = this.seq.iter().enumerate();
        let placed = this.instances.iter().enumerate();
        let placed = placed.filter_map(|(index, one)| match &one.body {
            InstanceBody::Read { attr, .. } => Some((this.seq.len() + index, &**attr)),
            InstanceBody::Value { .. } => None,
        });
        let mut reads = Vec::new();
        for (place, attr) in fields.chain(placed) {
            let shared = attr.extent.is_none();
            let paths = Self::types_of(attr).into_iter();
            let types = paths.filter_map(|path| self.find_type(ty, path));
            reads.extend(types.map(|ty| Reads { place, ty, shared }));
        }
        reads
    }

    /// The types that something reads in bytes of their own, and those read in
    /// the same as one of these: a structure above may have another stream.
    pub(super) fn apart(&self) -> HashSet<usize> {
        let mut left = Vec::new();
        let mut inside: HashMap<usize, Vec<usize>> = HashMap::new();
        for ty in 0..self.nodes.len() {
            for read in self.reads_of(ty) {
                match read.shared {
                    true => inside.entry(ty).or_default().push(read.ty),
                    false => left.push(read.ty),
                }
            }
        }
        let mut apart = HashSet::new();
        while let Some(ty) = left.pop() {
            if apart.insert(ty) {
                left.extend(inside.get(&ty).into_iter().flatten());
            }
        }
        apart
    }

    /// Whether an instance may end inside a byte.
    pub(super) fn ends_in_a_byte(&self, ty: usize, index: usize) -> bool {
        let attr = self.attr_at(ty, self.nodes[ty].ty.seq.len() + index);
        self.leaves_bits(ty, attr)
    }

    /// Whether a field asks for an instance whatever the file says, before
    /// it reads anything.
    fn asks_first(&self, ty: usize, attr: &Attr, index: usize) -> bool {
        said_first(attr).any(|expr| self.always_asked(ty, expr).contains(&index))
    }

    /// The instances that a field asks for in that way, in the order in
    /// which it does.
    pub(super) fn asked_first(&self, ty: usize, attr: &Attr) -> Vec<usize> {
        let asked = said_first(attr).flat_map(|expr| self.always_asked(ty, expr));
        asked.collect()
    }

    /// The instances of its type that working an expression out asks for,
    /// whatever its other values are, in the order in which it does: that
    /// of its operands.
    fn always_asked(&self, ty: usize, expr: &Expr) -> Vec<usize> {
        let this = self.nodes[ty].ty;
        let mut found = Vec::new();
        let (mut left, mut seen) = (vec![expr], HashSet::new());
        while let Some(expr) = left.pop() {
            match expr {
                Expr::Name(name) if self.instance_at(ty, name).is_some() => {
                    let index = self.instance_at(ty, name).map(|at| at - this.seq.len());
                    found.extend(index.filter(|index| !found.contains(index)));
                }
                Expr::Name(name) => {
                    let shadowed = this.params.iter().any(|param| param.id == *name)
                        || this.seq.iter().any(|attr| attr.id.as_ref() == Some(name));
                    let one = this.instances.iter().position(|one| one.id == *name);
                    let one = one.filter(|one| !shadowed && seen.insert(*one));
                    if let Some(InstanceBody::Value { value, cond, .. }) =
                        one.map(|one| &this.instances[one].body)
                    {
                        left.push(cond.as_ref().unwrap_or(value));
                    }
                }
                Expr::Binary(BinOp::And | BinOp::Or, first, _) => left.push(first),
                Expr::Ternary(cond, ..) => left.push(cond),
                _ => left.extend(expr.parts().into_iter().rev()),
            }
        }
        found
    }
}

/// The types whose stream may be moved by an instance that has no position,
/// for whoever says where a stream stands.
#[derive(Debug, Default)]
pub(super) struct Moved {
    types: HashSet<usize>,
    /// Those that read one of these in their stream.
    around: HashSet<usize>,
    /// One names the stream of another structure: any may be.
    any: bool,
}

impl Moved {
    pub(super) fn has(&self, ty: usize) -> bool {
        self.any || self.types.contains(&ty)
    }

    /// Whether it may be by what the type reads, or from elsewhere.
    pub(super) fn below(&self, ty: usize) -> bool {
        self.any || self.around.contains(&ty)
    }
}

impl Lowerer<'_> {
    /// Every type that has such an instance, or that reads one that does in
    /// its own stream.
    pub(super) fn moved(&self) -> Moved {
        let all = 0..self.nodes.len();
        let mut left: Vec<usize> = all
            .clone()
            .filter(|ty| !self.that_take(*ty).is_empty())
            .collect();
        let any = all.clone().any(|ty| {
            let mut instances = self.nodes[ty].ty.instances.iter();
            instances.any(|one| self.moves_another(ty, one))
        });
        let (mut types, mut around) = (HashSet::new(), HashSet::new());
        if left.is_empty() || any {
            return Moved { types, around, any };
        }
        let mut readers = vec![Vec::new(); self.nodes.len()];
        for reader in all {
            for one in self.reads_of(reader).iter().filter(|one| one.shared) {
                readers[one.ty].push(reader);
            }
        }
        while let Some(ty) = left.pop() {
            if types.insert(ty) {
                left.extend(&readers[ty]);
                around.extend(&readers[ty]);
            }
        }
        Moved { types, around, any }
    }

    /// Whether an instance takes bytes where the stream that its `io` names
    /// stands.
    pub(super) fn moves_another(&self, ty: usize, instance: &Instance) -> bool {
        match &instance.body {
            InstanceBody::Read {
                pos: None,
                io,
                attr,
            } => {
                self.other_stream(ty, (None, io.as_ref())).is_some()
                    && self.stands_somewhere(ty, attr) == Some(TAKES)
            }
            _ => false,
        }
    }
}
