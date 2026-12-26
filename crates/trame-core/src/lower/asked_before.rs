//! Whether an instance was asked for before, told from one structure to
//! another.
//!
//! Kaitai goes to where an instance is the first time that something asks
//! for it, and its stream then forgets the byte it had not finished (see
//! [`super::forgets`]). What asks may be another structure of the stream:
//!
//! ```text
//! seq: [{id: z, type: beg}, {id: y, type: b4, if: far == 5}]
//! instances: {far: {pos: 4, type: u1}}
//! types: {beg: {seq: [{id: a, type: b3}, {id: b, type: b5, if: _root.far == 3}]}}
//! ```
//!
//! So whether something asked for `far` is kept by the structure that has it,
//! handed to each one that may ask for it, and given back by that one where
//! it ends. Each says it for itself in between, and is told by those that it
//! reads: where one asks, it knows whether that is the first time.
//!
//! An instance is followed so where a byte may be begun as another structure
//! asks for it. That is learnt from one pass to the next: what is not
//! followed is written as if there were none of this. It is where all that
//! asks for it while sequences are read says so ([`Sites::lost`] has the
//! others):
//!
//! - the structure that has it, by its name, or by that of a value that it
//!   computes;
//! - one inside it, by the names that lead from there to it (`_root.far`,
//!   `_parent.far`), or by that of a value of its owner that asks for it
//!   whatever the file says.
//!
//! Anything else is refused by name: one that is asked for by what another
//! instance is read with, or by what is read there, through a structure that
//! was read, in what a type is handed, or by an element that is read again;
//! one that is in another stream, under an `if`, or that depends on where
//! the stream is; and one of a type that may be inside itself, as which of
//! them has it is then not known from the type alone.

use std::collections::{BTreeSet, HashSet};

use crate::expr::{BinOp, Expr};
use crate::model::{Attr, Endian, InstanceBody};
use crate::plan::build::{num, set, slot};
use crate::plan::{Num, Op};

use super::casts::seen;
use super::forgets::{BEFORE, elsewhere};
use super::paths::chain;
use super::process::decodes;
use super::scope::Scope;
use super::text::{held, read};
use super::unplaced::{Said, said};
use super::values::Sort;
use super::{Key, Lowerer};

/// An instance: its type, and its place among those of the type.
pub(super) type One = (usize, usize);

/// What some expressions of a type ask for, of what is read at a position.
#[derive(Default)]
pub(super) struct Asked {
    /// Instances of the structure itself.
    pub(super) own: BTreeSet<One>,
    /// Those of a structure above, by the names that lead to it: asked for
    /// wherever the expression that says so is reached.
    pub(super) above: BTreeSet<One>,
    /// Those of another structure that may be asked for in any other way.
    pub(super) lost: BTreeSet<One>,
    /// Those that all of these may ask for once they are asked for: by what
    /// they are read with.
    with: BTreeSet<One>,
    /// The types read in all of these.
    inside: BTreeSet<usize>,
}

/// How what is read at a position is asked for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum How {
    /// By the structure itself, wherever it is reached.
    Itself,
    /// Of a structure above, wherever what names it is reached.
    Above,
    /// Of another structure, which may not ask for it, or may not be the one
    /// that its type says.
    Perhaps,
    /// By what another instance is read with.
    With,
}

impl How {
    /// The same for what may not be reached. The structure itself says
    /// whether it is.
    fn perhaps(self) -> How {
        match self {
            How::Itself => self,
            _ => self.max(How::Perhaps),
        }
    }
}

/// What the types of a library ask for while their sequences are read.
#[derive(Default)]
pub(super) struct Sites {
    /// For each type, the instances of structures above it that it asks for,
    /// itself or by what it reads.
    within: Vec<BTreeSet<One>>,
    /// Those that may be asked for in a way that is not followed.
    lost: BTreeSet<One>,
}

/// The name under which a rule is told whether an instance of a structure
/// above was asked for. No field has such a name.
fn told_as((ty, index): One) -> String {
    format!("whether instance {index} of type {ty} was asked for")
}

/// Whether names lead to a structure above, and to nothing in it.
fn all_above(names: &[&str]) -> bool {
    names
        .iter()
        .all(|name| matches!(*name, "_parent" | "_root"))
}

/// The part of a value of a structure above that says of which member of it
/// it is: `_root.far` of `_root.far.len`.
fn member_above(value: &Expr) -> Option<&Expr> {
    let mut at = value;
    loop {
        at = match at {
            Expr::Member(of, _) => match chain(of) {
                Some(names) if all_above(&names) => return Some(at),
                _ => of,
            },
            Expr::Index(of, _) | Expr::Call(of, ..) | Expr::Cast(of, _) => of,
            _ => return None,
        };
    }
}

impl<'a> Lowerer<'a> {
    /// What expressions of a type ask for.
    pub(super) fn asked_in(&self, ty: usize, exprs: Vec<&Expr>) -> Asked {
        let mut asked = Asked::default();
        // Each with the type that writes it, and how it is asked for.
        let mut left: Vec<_> = exprs
            .into_iter()
            .map(|expr| (ty, How::Itself, expr))
            .collect();
        let mut known = HashSet::new();
        while let Some((from, how, expr)) = left.pop() {
            let mut parts = expr.parts();
            if matches!(
                expr,
                Expr::Binary(BinOp::And | BinOp::Or, ..) | Expr::Ternary(..)
            ) {
                let others = parts.split_off(1).into_iter();
                left.extend(others.map(|part| (from, how.perhaps(), part)));
            }
            left.extend(parts.into_iter().map(|part| (from, how, part)));
            let (of, how, name) = match expr {
                Expr::Name(name) => (Some(from), how, name),
                Expr::Member(base, name) if self.is_itself(from, base) => (Some(from), how, name),
                Expr::Member(_, name) if seen(name).is_some() => continue,
                Expr::Member(base, name)
                    if let Some(names) = chain(base).filter(|names| all_above(names)) =>
                {
                    let names: Vec<_> = names.iter().map(|name| name.to_string()).collect();
                    match self.structure_above(from, &names) {
                        Some(of) if of != ty => (Some(of), how.max(How::Above), name),
                        of => (of, how.max(How::Perhaps), name),
                    }
                }
                Expr::Member(base, name) => match self.sort_in_type(from, base) {
                    Sort::Structure(of) => (Some(of), how.max(How::Perhaps), name),
                    Sort::Text | Sort::Bytes | Sort::Many(_) => continue,
                    // Of which structure it is not known.
                    Sort::Other => (None, how.max(How::Perhaps), name),
                },
                _ => continue,
            };
            for of in of.map_or(0..self.nodes.len(), |of| of..of + 1) {
                let node = self.nodes[of].ty;
                let Some(index) = node.instances.iter().position(|one| one.id == *name) else {
                    continue;
                };
                let handed = node.params.iter().any(|param| param.id == *name);
                if handed || !known.insert((of, index, how)) {
                    continue;
                }
                match &node.instances[index].body {
                    InstanceBody::Value { value, cond, .. } => {
                        let under = if cond.is_some() { how.perhaps() } else { how };
                        left.extend(cond.iter().map(|cond| (of, how, cond)));
                        left.push((of, under, value));
                    }
                    body @ InstanceBody::Read { pos, io, attr } => {
                        if elsewhere(body) {
                            let found = match how {
                                How::Itself => &mut asked.own,
                                How::Above => &mut asked.above,
                                How::Perhaps => &mut asked.lost,
                                How::With => &mut asked.with,
                            };
                            found.insert((of, index));
                        }
                        let with = pos.iter().chain(io).chain(&attr.parent);
                        let with = with.chain(said(attr).into_iter().map(|(_, expr)| expr));
                        left.extend(with.map(|expr| (of, How::With, expr)));
                        asked.inside.extend(self.types_read(of, attr));
                    }
                }
            }
        }
        asked
    }

    /// The types that a field of a type may be read as.
    fn types_read(&self, ty: usize, attr: &'a Attr) -> impl Iterator<Item = usize> {
        let read = held([&attr.what]).into_iter();
        read.filter_map(move |(what, _)| self.structure_of(ty, what))
    }

    /// The types that some of these read, and those that these read, in turn.
    fn read_from(&self, mut left: Vec<usize>) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        while let Some(ty) = left.pop() {
            for (what, _) in read(self.nodes[ty].ty) {
                left.extend(self.structure_of(ty, what).filter(|ty| found.insert(*ty)));
            }
        }
        found
    }

    /// What the types ask for while their sequences are read.
    fn sites(&self) -> &Sites {
        self.forgets.sites.get_or_init(|| {
            let count = self.nodes.len();
            let (mut lost, mut inside) = (BTreeSet::new(), BTreeSet::new());
            let mut readers = vec![BTreeSet::new(); count];
            // What a type is found to ask for, for those that read it.
            let mut found = Vec::new();
            // What is read of the first type, and nothing else.
            let first = self.roots.first().copied();
            let mut reached = self.read_from(first.into_iter().collect());
            reached.extend(first);
            for ty in reached {
                let node = self.nodes[ty].ty;
                let (mut told, mut others) = (Vec::new(), Vec::new());
                if let Some(Endian::Switch(choice)) = &node.endian {
                    others.push(&choice.on);
                    others.extend(choice.cases.iter().filter_map(|(key, _)| key.as_ref()));
                }
                for attr in &node.seq {
                    others.extend(&attr.parent);
                    for (when, expr) in said(attr) {
                        match when {
                            Said::Args | Said::Later => others.push(expr),
                            _ => told.push(expr),
                        }
                    }
                    for read in self.types_read(ty, attr) {
                        readers[read].insert(ty);
                    }
                }
                let (told, others) = (self.asked_in(ty, told), self.asked_in(ty, others));
                lost.extend(told.lost.iter().chain(&told.with));
                lost.extend(others.own.iter().chain(&others.above));
                lost.extend(others.lost.iter().chain(&others.with));
                inside.extend(told.inside.iter().chain(&others.inside));
                found.extend(told.above.into_iter().map(|one| (ty, one)));
            }
            let mut within = vec![BTreeSet::new(); count];
            while let Some((ty, one)) = found.pop() {
                if one.0 != ty && within[ty].insert(one) {
                    found.extend(readers[ty].iter().map(|reader| (*reader, one)));
                }
            }
            lost.extend(inside.iter().flat_map(|ty: &usize| within[*ty].iter()));
            Sites { within, lost }
        })
    }

    /// Whether all that asks for an instance while sequences are read can say
    /// so.
    fn can_be_followed(&self, one: One) -> bool {
        let (ty, index) = one;
        let InstanceBody::Read { pos, io, attr } = &self.nodes[ty].ty.instances[index].body else {
            return false;
        };
        let here = self.other_stream(ty, (pos.as_ref(), io.as_ref())).is_none();
        let plain = here && attr.cond.is_none() && !self.wanders(ty, index);
        plain && !self.sites().lost.contains(&one) && !self.read_from(vec![ty]).contains(&ty)
    }

    /// Follows an instance from now on, when it can be. Says whether it is.
    pub(super) fn follow(&mut self, one: One) -> bool {
        let known = self.forgets.followed.contains(&one);
        if !known && self.can_be_followed(one) {
            self.forgets.followed.insert(one);
            self.changed = true;
            return true;
        }
        known
    }

    pub(super) fn follows_any(&self) -> bool {
        !self.forgets.followed.is_empty()
    }

    pub(super) fn follows(&self, one: One) -> bool {
        self.forgets.followed.contains(&one)
    }

    /// The instance that a rule is told of by this name.
    fn told_of(&self, need: &Expr) -> Option<One> {
        let Expr::Name(name) = need else {
            return None;
        };
        let mut followed = self.forgets.followed.iter().copied();
        followed.find(|one| told_as(*one) == *name)
    }

    /// The slot that says whether something asked for an instance so far, in
    /// the rule being written. Only the structure that has it knows by
    /// itself: any other is told where it starts.
    pub(super) fn asked_already(&mut self, scope: &mut Scope, one: One) -> usize {
        if one.0 == scope.ty {
            let id = &self.nodes[one.0].ty.instances[one.1].id;
            return scope.hold(Some(&super::forgets::asked_as(id)));
        }
        let name = told_as(one);
        self.need(scope, Expr::Name(name.clone()));
        scope.hold(Some(&name))
    }

    /// What a rule is told of the instances that are followed is its own from
    /// where it starts.
    pub(super) fn told_first(&mut self, scope: &mut Scope, key: Key) -> Vec<Op> {
        if self.forgets.followed.is_empty() {
            return Vec::new();
        }
        let params = self.nodes[key.0].ty.params.len();
        let needs = self.needs.get(&key).map_or(&[][..], Vec::as_slice);
        let told = needs.iter().enumerate().filter_map(|(place, need)| {
            let name = told_as(self.told_of(need)?);
            Some(set(scope.hold(Some(&name)), slot(params + place)))
        });
        told.collect()
    }

    /// What a structure that the rule being written reads is told, when it is
    /// asked for by this need of it.
    pub(super) fn tells(&mut self, scope: &mut Scope, need: &Expr) -> Option<Num> {
        let one = self.told_of(need)?;
        if scope.home.is_some() || scope.again.is_some() || scope.reading.is_some() {
            // Who asked by then is not known.
            self.refuse(scope, BEFORE);
            return Some(num(0));
        }
        Some(slot(self.asked_already(scope, one)))
    }

    /// What a rule gives back of an instance that is followed.
    pub(super) fn tells_back(&mut self, scope: &mut Scope, value: &Expr) -> Option<Num> {
        let one = self.told_of(value)?;
        Some(slot(self.asked_already(scope, one)))
    }

    /// After a structure that may ask for some of them: what it says of each.
    pub(super) fn told_by(&mut self, scope: &mut Scope, callee: usize) -> Vec<Op> {
        if self.forgets.followed.is_empty() || scope.home.is_some() || scope.reading.is_some() {
            return Vec::new();
        }
        let within = &self.sites().within[callee];
        let asked: Vec<One> = within
            .intersection(&self.forgets.followed)
            .copied()
            .collect();
        let mut ops = Vec::new();
        for one in asked {
            let value = (callee, Expr::Name(told_as(one)));
            self.gives_back(scope, callee, &value.1);
            let of_field = self.asked.entry((scope.ty, scope.place())).or_default();
            if !of_field.contains(&value) {
                of_field.push(value.clone());
                self.changed = true;
            }
            let given = scope.member(scope.place(), &value);
            ops.push(set(self.asked_already(scope, one), slot(given)));
        }
        ops
    }

    /// Says that what is being written names a value of a structure above.
    /// Where that asks for instances that are followed, and for the first
    /// time, the byte that is begun is passed.
    pub(super) fn asks_one_above(&mut self, scope: &mut Scope, value: &Expr) {
        // What is handed on is asked for by whoever is handed it, and nothing
        // that is read once the sequence is, or again, asks first.
        let reads = scope.read < self.nodes[scope.ty].ty.seq.len() && scope.reading.is_none();
        let again = scope.again.is_some() || scope.home.is_some();
        if self.forgets.followed.is_empty() || !reads || again || scope.doubt.is_some() {
            return;
        }
        let Some(member) = member_above(value) else {
            return;
        };
        let asked = self.asked_in(scope.ty, vec![member]).above;
        let asked: Vec<One> = asked
            .intersection(&self.forgets.followed)
            .copied()
            .collect();
        for one in asked {
            let forgets = scope.taken != Num::Const(0) && self.may_share(scope.ty, one.0);
            if forgets && (scope.calling || !self.surely_shares(scope.ty, one.0)) {
                self.refuse(scope, BEFORE);
                continue;
            }
            self.asks_followed(scope, one, forgets);
        }
    }

    /// Whether two types may be read in one stream.
    pub(super) fn may_share(&self, ty: usize, owner: usize) -> bool {
        let streams = self.streams_shared();
        streams[ty] == streams[owner]
    }

    /// Whether a type is read in the stream of a structure of this type above
    /// it, whatever reads it.
    fn surely_shares(&mut self, ty: usize, owner: usize) -> bool {
        self.who_asks();
        let (mut left, mut known) = (vec![ty], BTreeSet::new());
        while let Some(ty) = left.pop() {
            if ty == owner || !known.insert(ty) {
                continue;
            }
            for (reader, place) in self.readers_of(ty, true) {
                let attr = self.attr_at(reader, place);
                if attr.extent.is_some() || decodes(attr) {
                    return false;
                }
                left.push(reader);
            }
        }
        true
    }
}
