//! Functions that are not called where a rule is read for its values alone.
//!
//! ```text
//! seq: [{id: k, type: kid}, {id: z, type: nest}]
//! types:
//!   kid: {seq: [{id: b, type: u1}], instances: {x: {pos: _root.z.v, type: u1}}}
//!   nest: {seq: [{id: v, type: u1}, {id: w, size: 1, process: same(_root.k)}]}
//! ```
//!
//! Nothing asks for `x` while the sequences are read, so it is read where `v`
//! is: the first structure reads itself ahead for it ([`super::later`]).
//! What a function is handed there is not what it is handed once `x` is
//! read, and what it makes is not either. So it is not called: the bytes that
//! it would be given are passed over, and the function is called once, where
//! the structure is read for good.
//!
//! That is the same for the value that is asked for where nothing else is
//! worked out from what the function makes: nothing names the field, checks
//! it or ends a repetition by it. Anywhere else the value is refused by name,
//! as is one that changes while the structures are read, how many elements
//! an array has: the function may ask for `x` before it has its last value,
//! and Kaitai keeps the first one.

use std::collections::{BTreeSet, HashSet};

use crate::expr::Expr;
use crate::model::{Attr, Extent, InstanceBody, Process, Repeat};
use crate::plan::build::{case, skip, slot, switch_or};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::bytes::up_to;
use super::forgets::written;
use super::later::{FOR_GOOD, FOR_VALUES};
use super::scope::Scope;
use super::text::held;
use super::unplaced::said;
use super::values::Sort;

/// The fields that hand structures to functions, each by its type and its
/// place there, and the types that are told where they pass over the bytes.
#[derive(Default)]
pub(super) struct NotCalled {
    pub(super) hand: BTreeSet<(usize, usize)>,
    told: BTreeSet<usize>,
}

impl Lowerer<'_> {
    /// Whether reading a type for its values alone gives the same without
    /// calling the functions that it hands structures to. It is told then
    /// that it is read so, and so is each type on the way to such a function.
    /// Not where a structure in the bytes passed over may ask for an instance
    /// that is followed ([`super::asked_before`]): it does not say so then.
    pub(super) fn gives_without_calling(&mut self, ty: usize) -> bool {
        if self.follows_any() {
            return false;
        }
        let (mut left, mut seen) = (vec![ty], BTreeSet::from([ty]));
        let mut readers = Vec::new();
        while let Some(ty) = left.pop() {
            for read in self.structures_in(ty) {
                readers.push((ty, read));
                if seen.insert(read) {
                    left.push(read);
                }
            }
        }
        let hand = self.not_called.hand.iter();
        let hand: Vec<_> = hand.copied().filter(|(ty, _)| seen.contains(ty)).collect();
        if !hand.iter().all(|one| self.is_passed_by(*one)) {
            return false;
        }
        let mut told: BTreeSet<usize> = hand.iter().map(|(ty, _)| *ty).collect();
        loop {
            let on_the_way = readers.iter().filter(|(_, read)| told.contains(read));
            let more: Vec<usize> = on_the_way.map(|(ty, _)| *ty).collect();
            let known = told.len();
            told.extend(more);
            if told.len() == known {
                break;
            }
        }
        for ty in told {
            self.tell(ty);
            self.changed |= self.not_called.told.insert(ty);
        }
        true
    }

    /// Whether a value of a type may be another one while the structures are
    /// read, and not only missing: it is made of how many elements an array
    /// has, or of anything else of an array but one element at a place. So it
    /// is taken to be where it is not known of what it is made.
    pub(super) fn may_change(&self, ty: usize, value: &Expr) -> bool {
        let (mut left, mut known) = (vec![(ty, value)], HashSet::new());
        while let Some((from, expr)) = left.pop() {
            left.extend(expr.parts().into_iter().map(|part| (from, part)));
            let (of, name) = match expr {
                Expr::Name(name) => (from, name),
                Expr::Member(base, name) if self.is_itself(from, base) => (from, name),
                Expr::Member(base, name) => match self.sort_in_type(from, base) {
                    Sort::Structure(of) => (of, name),
                    Sort::Text | Sort::Bytes => continue,
                    Sort::Many(_) | Sort::Other => return true,
                },
                _ => continue,
            };
            let instances = &self.nodes[of].ty.instances;
            let Some(index) = instances.iter().position(|one| one.id == *name) else {
                continue;
            };
            match &instances[index].body {
                _ if !known.insert((of, index)) => {}
                InstanceBody::Value { value, cond, .. } => {
                    left.extend([value].into_iter().chain(cond).map(|expr| (of, expr)));
                }
                // A structure that is read there may ask for anything.
                InstanceBody::Read { attr, .. } if self.reads_a_structure(of, attr) => return true,
                InstanceBody::Read { pos, io, attr } => {
                    let asks = said(attr).into_iter().map(|(_, expr)| expr);
                    left.extend(pos.iter().chain(io).chain(asks).map(|expr| (of, expr)));
                }
            }
        }
        false
    }

    fn reads_a_structure(&self, ty: usize, attr: &Attr) -> bool {
        let mut read = held([&attr.what]).into_iter();
        read.any(|(what, _)| self.structure_of(ty, what).is_some())
    }

    /// Whether nothing is worked out from what a field holds, whose bytes a
    /// function decodes: where it ends is known without them.
    fn is_passed_by(&self, (ty, place): (usize, usize)) -> bool {
        let attr = self.attr_at(ty, place);
        let decodes = matches!(attr.process, Some(Process::Custom { .. }));
        let checked = attr.valid.is_some() || matches!(attr.repeat, Some(Repeat::Until(_)));
        let node = self.nodes[ty].ty;
        let id = match place.checked_sub(node.seq.len()) {
            Some(index) => Some(&node.instances[index].id),
            None => attr.id.as_ref(),
        };
        decodes && !checked && id.is_none_or(|id| !self.may_be_named(ty, id))
    }

    /// Whether an expression of a description names a field of a type, or
    /// may.
    fn may_be_named(&self, ty: usize, id: &str) -> bool {
        self.nodes.iter().enumerate().any(|(at, node)| {
            let mut left = written(node.ty);
            while let Some(expr) = left.pop() {
                match expr {
                    Expr::Name(name) if at == ty && name == id => return true,
                    Expr::Member(_, name) if name == id => return true,
                    _ => left.extend(expr.parts()),
                }
            }
            false
        })
    }

    /// What reads a field whose bytes a function decodes, `whole`, or passes
    /// over them where the rule being written is read for its values alone.
    pub(super) fn called_for_good(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        whole: Vec<Op>,
    ) -> Vec<Op> {
        let field = (scope.ty, scope.place());
        let hands = self.not_called.hand.contains(&field);
        if !hands || !self.not_called.told.contains(&scope.ty) {
            return whole;
        }
        let Num::Slot(alone) = self.need(scope, Expr::Name(FOR_VALUES.into())) else {
            // Asked for in this pass: everything is written again.
            return whole;
        };
        let mut passed = Vec::new();
        match &attr.extent {
            Some(Extent::Sized { size, .. }) => {
                let len = self.size(scope, size);
                scope.flush(&mut passed);
                passed.push(skip(len));
            }
            Some(Extent::Terminated(ender)) => passed.push(up_to(*ender, 1).passes()),
            None => {}
        }
        vec![switch_or(
            slot(alone),
            [case(FOR_GOOD, Op::Seq(whole))],
            Op::Seq(passed),
        )]
    }
}
