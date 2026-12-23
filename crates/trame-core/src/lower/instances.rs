//! Instances: those read at a position, once, before what needs them, and
//! the computed ones, written out where they are used.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::{Instance, InstanceBody};
use crate::plan::build::{check, set, slot};
use crate::plan::{Num, NumOp, Op};

use super::Lowerer;
use super::divisions::{divides, under};
use super::paths::{START, chain};
use super::scope::{It, Scope};

/// Where an instance is read.
pub(super) struct Away {
    pub(super) pos: Num,
    pub(super) end: Num,
    /// What the position must be, checked first.
    pub(super) good: Option<Op>,
    /// The start of its stream when it is not that of its type.
    pub(super) stream: Option<Num>,
}

impl Lowerer<'_> {
    /// Writes what reads an instance, once, before the field being written.
    pub(super) fn reach(&mut self, scope: &mut Scope, index: usize) {
        let ty = self.nodes[scope.ty].ty;
        let instance = &ty.instances[index];
        let InstanceBody::Read { pos, io, attr } = &instance.body else {
            unreachable!("only what is read is reached");
        };
        if scope.done.contains(&index) {
            return;
        }
        if scope.expanding.contains(&instance.id) {
            self.refuse(scope, "instance/defined by itself");
            return;
        }
        if self.wanted.insert((scope.ty, index)) {
            self.changed = true;
        }
        // Kaitai goes to where an instance is when an expression first
        // names it, and a stream that moves forgets the byte it had not
        // finished: when that happens cannot be said here.
        if scope.bits.is_some_and(|bits| bits.before.inside()) {
            self.refuse(scope, "bits/before an instance that an expression needs");
        }
        // An instance starts at a whole byte, and nothing goes on after it.
        let bits = self.alone(scope.ty, attr);
        let path = &self.nodes[scope.ty].path;
        // The instance is written from the same rule, and as if nothing
        // else was being written.
        let inner = Scope {
            key: scope.key,
            ty: scope.ty,
            order: scope.order,
            slots: scope.slots,
            held: std::mem::take(&mut scope.held),
            members: std::mem::take(&mut scope.members),
            kinds: std::mem::take(&mut scope.kinds),
            which: std::mem::take(&mut scope.which),
            among: BTreeSet::new(),
            read: scope.read,
            reading: Some(ty.seq.len() + index),
            done: std::mem::take(&mut scope.done),
            early: std::mem::take(&mut scope.early),
            away: None,
            ahead: true,
            stream: None,
            own: false,
            bits,
            shared: scope.shared,
            taken: Num::Const(0),
            past: false,
            it: It::Nothing,
            index: None,
            step: 0,
            at: format!("{path}/{}", instance.id),
            depth: scope.depth,
            expanding: std::mem::take(&mut scope.expanding),
            before: Vec::new(),
            busy: Vec::new(),
            lasting: Vec::new(),
            spare: std::mem::take(&mut scope.spare),
            places: std::mem::take(&mut scope.places),
            counts: std::mem::take(&mut scope.counts),
            added: false,
            again: None,
            home: None,
            doubt: None,
            handed: Vec::new(),
        };
        let outer = std::mem::replace(scope, inner);
        scope.expanding.push(instance.id.clone());
        scope.away = self.away(scope, pos.as_ref(), io.as_ref());
        if scope.away.is_some() {
            let ops = self.attr(scope, attr);
            scope.early.extend(ops);
        }
        scope.expanding.pop();
        scope.done.insert(index);
        scope.release();
        let inner = std::mem::replace(scope, outer);
        scope.slots = inner.slots;
        scope.shared = inner.shared;
        scope.held = inner.held;
        scope.members = inner.members;
        scope.kinds = inner.kinds;
        scope.which = inner.which;
        scope.done = inner.done;
        scope.early = inner.early;
        scope.expanding = inner.expanding;
        scope.spare = inner.spare;
        scope.places = inner.places;
        scope.counts = inner.counts;
    }

    /// Where an instance is read: its position in the stream of its type,
    /// or in the one that `io` names, up to the end of that stream.
    fn away(&mut self, scope: &mut Scope, pos: Option<&Expr>, io: Option<&Expr>) -> Option<Away> {
        let Some(pos) = pos else {
            self.refuse(scope, "instance/with no position");
            return None;
        };
        let pos = self.num(scope, pos);
        let good = match pos {
            Num::Const(0..) => None,
            _ => Some(check(pos.clone().at_least(0))),
        };
        let plain = io.and_then(|io| self.uncast(scope.ty, io));
        let Some(io) = self.other_stream(scope.ty, plain.as_ref().or(io)) else {
            return Some(Away {
                pos: self.start(scope) + pos,
                end: Num::Pos + Num::Left,
                good,
                stream: None,
            });
        };
        // A stream is named as one, or by a computed instance.
        let stands = |name: &str| {
            let mut instances = self.nodes[scope.ty].ty.instances.iter();
            instances.any(|one| one.id == name && matches!(one.body, InstanceBody::Value { .. }))
        };
        let named = match chain(io).as_deref() {
            Some([.., "_io"]) => true,
            Some([name]) => stands(name),
            _ => false,
        };
        if !named {
            self.refuse(scope, "instance/io that is not the stream of a structure");
            return None;
        }
        let of = |member: &str| Expr::Member(Box::new(io.clone()), member.into());
        let start = self.num(scope, &of(START));
        let size = self.num(scope, &of("size"));
        Some(Away {
            pos: start.clone() + pos,
            end: start.clone() + size,
            good,
            stream: Some(start),
        })
    }

    /// The stream an instance names, when it is not that of its type.
    pub(super) fn other_stream<'e>(&self, ty: usize, io: Option<&'e Expr>) -> Option<&'e Expr> {
        // The stream of the first type is its own.
        let root = self.nodes[ty].parent.is_none();
        io.filter(|io| match chain(io).as_deref() {
            Some(["_io"]) => false,
            Some(["_root", "_io"]) => !root,
            _ => true,
        })
    }

    /// A computed instance, written out where it is used. Kaitai works it
    /// out once, when it is first asked for: one that depends on where the
    /// stream is by then is kept.
    pub(super) fn instance(&mut self, scope: &mut Scope, instance: &Instance) -> Num {
        let InstanceBody::Value { value, cond, .. } = &instance.body else {
            unreachable!("an instance that is read is a field");
        };
        let is = |one: &Instance| std::ptr::eq(one, instance);
        let index = self.nodes[scope.ty].ty.instances.iter().position(is);
        if let (Some(index), Some(kept)) = (index, scope.held.get(&instance.id))
            && scope.done.contains(&index)
        {
            return slot(*kept);
        }
        if scope.expanding.contains(&instance.id) {
            return self.bad(scope, "instance/defined by itself");
        }
        scope.expanding.push(instance.id.clone());
        let (mark, casts) = (scope.mark(), self.casts);
        let mut value = self.num(scope, value);
        // Kaitai does not divide, nor look for an element, when the `if` of
        // the instance says no.
        if let Some(cond) = cond
            && (divides(&value) || scope.before.len() > mark.0)
        {
            let ops = scope.before.split_off(mark.0);
            let slots = scope.busy[mark.1..].to_vec();
            let cond = self.num(scope, cond);
            scope.only_these(ops, &slots, &cond);
            value = under(value, &cond);
        }
        scope.expanding.pop();
        let moved = || scope.before[mark.0..].iter().any(moved);
        if scope.ahead && (moves(&value) || moved()) {
            // It is kept before the field, whether it is used there or not.
            if scope.before.len() > mark.0 {
                let what = match self.casts > casts {
                    true => "cast",
                    false => "element",
                };
                let construct =
                    format!("expr/{what} in an instance that depends on where the stream is");
                return self.bad(scope, construct);
            }
            let kept = scope.hold(Some(&instance.id));
            scope.done.extend(index);
            scope.early.push(set(kept, value));
            return slot(kept);
        }
        value
    }
}

/// Whether a number changes as the plan reads on in the same view: it
/// depends on the position, other than for where the view ends.
fn moves(value: &Num) -> bool {
    match value {
        Num::Pos | Num::Left | Num::Peek(_) => true,
        Num::Bin(NumOp::Add, a, b) if (&**a, &**b) == (&Num::Pos, &Num::Left) => false,
        Num::Bin(_, a, b) => moves(a) || moves(b),
        Num::Const(_) | Num::Slot(_) => false,
    }
}

/// Whether what an operation works out where it stands is such a number.
fn moved(op: &Op) -> bool {
    match op {
        Op::Seq(items) => items.iter().any(moved),
        Op::Ahead(body) => moved(body),
        Op::Switch { on, cases, default } => {
            moves(on)
                || cases.iter().any(|case| moved(&case.body))
                || default.iter().any(|body| moved(body))
        }
        Op::Let { value, .. } | Op::Check(value) => moves(value),
        Op::At { pos, end, .. } => moves(pos) || moves(end),
        _ => false,
    }
}
