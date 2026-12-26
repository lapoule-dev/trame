//! Instances with no position that are asked for in a structure that the one
//! that has them reads.
//!
//! ```text
//! seq: [{id: z, type: u1, if: y.a == 1}]
//! types: {p: {seq: [{id: v, type: u1, if: _parent.w == 5}, {id: a, type: u1}]}}
//! instances: {w: {type: u1}, y: {pos: 4, type: p}}
//! ```
//!
//! Kaitai reads `w` where the stream stands when it is first asked for: in
//! `y`, before `v`, which starts where `w` ends. What reads `p` is what moves
//! the stream there, and `w` is of the structure around.
//!
//! So `p` reads it, as an instance of its own that is in no data ([`added`]),
//! before its field that asks for it, and names that one. The structure
//! around reads `w` from there, where it starts being a number
//! ([`STARTS`]).
//!
//! That is where nothing asks for `w` before: `p` is read once, by one field
//! of whoever has `w`, in the same stream and whatever the file says; a field
//! of `p` always asks, before it reads anything; and the structure around
//! asks for `w` only after `y` is read, by a field that always asks for `y`,
//! or by the turn of its instances once its sequence is read. Any other stays
//! refused by name.
//!
//! This is tried where a description, or an instance that its data alone asks
//! for, is refused for an instance asked for where its stream may be
//! elsewhere.

use crate::expr::Expr;
use crate::model::{Instance, InstanceBody, Type, What};

use super::added::{STARTS, added};
use super::asked_next::always_names;
use super::given::each;
use super::paths::{members, named_in};
use super::simpler::rewritten;
use super::unplaced::{Asker, Asks, said_first};
use super::{Lowerer, Rewritten, Source};

/// An instance that is read in a structure that the one that has it reads.
struct Inside {
    /// The type that has it, and its place among the instances there.
    one: (usize, usize),
    /// The type that asks for it, the names it does by, and what reads it
    /// there.
    of: usize,
    asked: Vec<Expr>,
    read: Instance,
    /// Where it starts, for the type that has it.
    starts: Expr,
}

/// The library with each such instance read where it is asked for. Nothing
/// where there is none.
pub(super) fn read_inside(source: Source) -> Option<Rewritten> {
    let mut known = Lowerer::new(source);
    let asks = known.who_asks();
    let mut all = Vec::new();
    for ty in 0..known.nodes.len() {
        let some = known.that_take(ty).into_iter();
        all.extend(some.filter_map(|index| known.first_asked_in((ty, index), &asks)));
    }
    rewritten(
        source,
        |_| true,
        |_, ty, one| {
            for inside in &all {
                inside.write(ty, one);
            }
            !all.is_empty()
        },
    )
}

impl Inside {
    fn write(&self, ty: usize, one: &mut Type) {
        if ty == self.of {
            each(one, &mut |expr| self.name(expr));
            one.instances.push(self.read.clone());
        }
        if ty == self.one.0
            && let InstanceBody::Read { pos, .. } = &mut one.instances[self.one.1].body
        {
            *pos = Some(self.starts.clone());
        }
    }

    /// Names the one that is read there.
    fn name(&self, expr: &mut Expr) {
        let mut left = vec![expr];
        while let Some(expr) = left.pop() {
            match self.asked.contains(expr) {
                true => *expr = Expr::Name(self.read.id.clone()),
                false => left.extend(expr.parts_mut()),
            }
        }
    }
}

impl<'a> Lowerer<'a> {
    fn first_asked_in(&self, one: (usize, usize), asks: &Asks<'a>) -> Option<Inside> {
        let (ty, index) = one;
        let this = self.nodes[ty].ty;
        let instance = &this.instances[index];
        let InstanceBody::Read { io: None, attr, .. } = &instance.body else {
            return None;
        };
        let askers = asks.askers(&self.nodes, ty, index);
        let of = askers.iter().map(|(of, _)| *of).find(|of| *of != ty)?;
        // Read once, by one field, and nothing else asks.
        let [(reader, place)] = self.readers_of(of, true)[..] else {
            return None;
        };
        let known = |(asks, _): &(usize, Asker)| [ty, of].contains(asks);
        if reader != ty || !askers.iter().all(known) || !self.always_reads(ty, place) {
            return None;
        }
        // Nothing reads the first type of all, which `_root` names.
        let first = self.readers_of(ty, true).is_empty();
        let asked = ["_parent", "_root"][..1 + usize::from(first)].iter();
        let asked: Vec<Expr> = asked
            .map(|holder| members(&[holder, &instance.id]))
            .collect();
        let always = |expr| asked.iter().any(|asked| always_names(expr, asked));
        let mut fields = self.nodes[of].ty.seq.iter();
        let field = fields.position(|attr| said_first(attr).any(always))?;
        let after = self.read_after(ty, place, index)?;
        let late = |&(asks, asker): &(usize, Asker)| match asker {
            // What reads it there says when, as for any instance of a type.
            _ if asks == of => true,
            Asker::Order => false,
            Asker::Field(one) | Asker::Reading(one) => after.is_some_and(|after| one > after),
            Asker::Value(one) | Asker::Place(one) | Asker::Placed(one) => {
                after.is_some() || this.seq.len() + one > place
            }
        };
        let whole = self.is_at_a_byte(of, field);
        if !askers.iter().all(late) || attr.cond.is_some() || !whole {
            return None;
        }
        // What reads it holds it.
        let holder = Expr::Name("_parent".into());
        let read = self.written_from((ty, attr), of, &holder)?;
        let mut inside = asks.below(ty, false, |other| other == this.seq.len() + index);
        if inside.drain().any(|of| self.calls_a_function(of)) {
            return None;
        }
        let id = added(&asked[0]);
        let names = match place.checked_sub(this.seq.len()) {
            Some(by) => &this.instances[by].id,
            None => this.seq[place].id.as_ref()?,
        };
        Some(Inside {
            one,
            of,
            asked,
            starts: named_in(Some(members(&[names, &id])), STARTS),
            read: Instance {
                id,
                body: InstanceBody::Read {
                    pos: None,
                    io: None,
                    attr: Box::new(read),
                },
            },
        })
    }

    /// Whether a field or an instance of a type reads one structure of one
    /// type whatever the file says, in the stream of its own type.
    fn always_reads(&self, ty: usize, place: usize) -> bool {
        let this = self.nodes[ty].ty;
        let placed = place.checked_sub(this.seq.len());
        let there = placed.is_none_or(|index| {
            let body = &this.instances[index].body;
            matches!(
                body,
                InstanceBody::Read {
                    pos: Some(_),
                    io: None,
                    ..
                }
            )
        });
        let attr = self.attr_at(ty, place);
        let once = attr.cond.is_none() && attr.repeat.is_none() && attr.parent.is_none();
        there && once && attr.extent.is_none() && matches!(attr.what, What::User { .. })
    }

    /// The field of a type after which what is read at this place of it always
    /// was. `Some(None)` where no field says so, and it is by its turn, before
    /// that of this instance. Nothing where neither is known.
    fn read_after(&self, ty: usize, place: usize, index: usize) -> Option<Option<usize>> {
        let this = self.nodes[ty].ty;
        let Some(by) = place.checked_sub(this.seq.len()) else {
            return Some(Some(place));
        };
        let mut fields = this.seq.iter();
        let first = fields.position(|attr| self.asked_first(ty, attr).contains(&by));
        (first.is_some() || by < index).then_some(first)
    }
}
