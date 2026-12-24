//! What an operation holds: the operations inside it, and its own numbers.
//!
//! Whoever goes through a plan asks here, so that an operation added later
//! says once what it holds. What else must know each operation is what gives
//! it a meaning: the check, the engines, the key of a unit.

use super::{Case, Num, Op};

impl Op {
    /// The operations right inside this one, in the order they are written.
    pub fn parts(&self) -> impl Iterator<Item = &Op> {
        let (items, cases, one, past): (&[Op], &[Case], _, &[Op]) = match self {
            Op::Seq(items) | Op::Choice(items) => (items, &[], None, &[]),
            Op::Tried { ways, past } => (ways, &[], None, &past[..]),
            Op::Switch { cases, default, .. } => (&[], cases, default.as_deref(), &[]),
            Op::Many { body, .. }
            | Op::Times { body, .. }
            | Op::While { body, .. }
            | Op::Sub { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body)
            | Op::At { body, .. }
            | Op::Decode { body, .. }
            | Op::Open { body, .. }
            | Op::Field { body, .. } => (&[], &[], Some(&**body), &[]),
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Call { .. }
            | Op::Worth { .. }
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => (&[], &[], None, &[]),
        };
        let cases = cases.iter().map(|case| &case.body);
        items.iter().chain(cases).chain(one).chain(past)
    }

    /// The same, to put others in their place.
    pub fn parts_mut(&mut self) -> impl Iterator<Item = &mut Op> {
        let (items, cases, one, past): (&mut [Op], &mut [Case], _, &mut [Op]) = match self {
            Op::Seq(items) | Op::Choice(items) => (items, &mut [], None, &mut []),
            Op::Tried { ways, past } => (ways, &mut [], None, &mut past[..]),
            Op::Switch { cases, default, .. } => (&mut [], cases, default.as_deref_mut(), &mut []),
            Op::Many { body, .. }
            | Op::Times { body, .. }
            | Op::While { body, .. }
            | Op::Sub { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body)
            | Op::At { body, .. }
            | Op::Decode { body, .. }
            | Op::Open { body, .. }
            | Op::Field { body, .. } => (&mut [], &mut [], Some(&mut **body), &mut []),
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Call { .. }
            | Op::Worth { .. }
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => (&mut [], &mut [], None, &mut []),
        };
        let cases = cases.iter_mut().map(|case| &mut case.body);
        items.iter_mut().chain(cases).chain(one).chain(past)
    }

    /// Puts what `with` makes of this operation in its place.
    pub fn take_with(&mut self, with: impl FnOnce(Op) -> Op) {
        *self = with(std::mem::replace(self, Op::End));
    }

    /// The numbers of this operation, without those of its parts.
    pub fn nums(&self) -> Vec<&Num> {
        match self {
            Op::Times { count: value, .. }
            | Op::While { more: value, .. }
            | Op::Sub { len: value, .. }
            | Op::Switch { on: value, .. }
            | Op::Skip(value)
            | Op::Check(value)
            | Op::Worth { value, .. }
            | Op::Let { value, .. } => vec![value],
            Op::At { pos, end, .. } => vec![pos, end],
            Op::Call { args: numbers, .. }
            | Op::Again { numbers, .. }
            | Op::Open { numbers, .. } => numbers.iter().collect(),
            Op::Decode { decoder, .. } => decoder.nums().collect(),
            Op::Make { make, .. } => make.nums().collect(),
            Op::Seq(_)
            | Op::Choice(_)
            | Op::Many { .. }
            | Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Ahead(_)
            | Op::Not(_)
            | Op::Also(_)
            | Op::Field { .. }
            | Op::Tried { .. }
            | Op::End => Vec::new(),
        }
    }

    /// Whether this operation is one of these, or holds one.
    ///
    /// Call it on checked plans only, as all that goes through a plan: it
    /// recurses as deep as they nest.
    pub fn holds(&self, one: &impl Fn(&Op) -> bool) -> bool {
        one(self) || self.parts().any(|part| part.holds(one))
    }

    /// Calls `on` for this operation and for each one it holds, each before
    /// its parts.
    pub fn each<'a>(&'a self, on: &mut impl FnMut(&'a Op)) {
        on(self);
        self.parts().for_each(|part| part.each(on));
    }
}
