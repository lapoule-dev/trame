//! Bit fields: where one stands among the fields around it, the bytes it
//! spans, and its number.
//!
//! Kaitai keeps with a stream the bits of the last byte that a bit field
//! did not take. The next bit field goes on from them, in the same type or
//! in another one read from the same stream, and whatever is read from
//! whole bytes drops them first. What is not read, under a condition that
//! does not hold or in a choice of types that has no case for the value,
//! drops nothing.
//!
//! A plan only knows whole bytes, so the lowering follows how many bits of
//! a byte may be taken where each field starts: a set of counts, written
//! [`Taken`]. Where there is one count, the bit field is read at that place.
//! Where there are several, a slot of the rule says which, and the bit
//! field is written once for each. While a byte is unfinished the plan
//! stays at its start, and what is read from whole bytes passes it first.
//!
//! A structure that shares its stream with the one that holds it is entered
//! with the bits left there, and leaves its own. Its rule is written once
//! for each count of bits taken where it starts ([`Entered`]), and leaves
//! the plan at the start of the byte it did not finish: whoever reads the
//! structure goes on from there, or passes the byte. Where a value decides
//! how many bits it leaves, the rule gives the count back.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use crate::model::{Attr, Extent, Instance, InstanceBody, Repeat, Size, What};
use crate::plan::build::{
    ahead, also, at, case, check, end, fail, field, many, num, peek, set, skip, slot, switch,
    switch_or, times,
};
use crate::plan::{Num, Op};
use crate::prim::Order;

use super::arrays::Array;
use super::cases::{as_it_stands, may_stand};
use super::divisions::divides;
use super::fields::{is_counted, nothing, sort};
use super::numbers::reads_here;
use super::paths::of_io;
use super::scope::{It, Scope};
use super::{Lowerer, Reading};

/// The member of `_io` that says how many bits of its last byte a structure
/// left taken. No description can write it.
pub(super) const TAKEN: &str = "bits taken of the last byte";

const NESTED: &str = "bits/in a choice inside another";

const SHARED: &str = "bits/that end inside a byte of a shared stream";

const HALFWAY: &str =
    "bits/that end inside a byte of a repeated structure that may take less than a byte";

const AGAIN: &str = "bits/element read again from a place that a value decides";

/// How many bits of a byte may be taken where a field starts or ends.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Taken {
    /// One bit for each count from 0 to 7, the lowest for 0.
    counts: u8,
    /// The order they are taken in: `None` when no byte is unfinished, or
    /// when it may be one or the other.
    order: Option<Order>,
}

/// How a rule reads a structure in a stream that it shares: with so many
/// bits taken of the byte it starts in, one count and no more, and leaving
/// the plan at the start of a byte it does not finish. `None` for a rule
/// that starts at a whole byte and passes the last one.
pub(super) type Entered = Option<Taken>;

/// How a type ends, for so many bits taken where it starts.
type Ends<'e> = &'e dyn Fn(usize, Taken) -> Taken;

impl Taken {
    /// At the start of a byte.
    pub(super) const NONE: Taken = Taken {
        counts: 1,
        order: None,
    };

    /// Where nothing ever is.
    const NEVER: Taken = Taken {
        counts: 0,
        order: None,
    };

    /// Whether a byte may be unfinished.
    pub(super) fn inside(self) -> bool {
        self.counts != 1
    }

    /// The counts, the lowest first.
    fn each(self) -> impl Iterator<Item = usize> {
        (0..8).filter(move |count| self.counts >> count & 1 == 1)
    }

    /// Each count by itself.
    fn alone(self) -> impl Iterator<Item = Taken> {
        self.each().map(move |count| Taken {
            counts: 1 << count,
            order: self.order.filter(|_| count != 0),
        })
    }

    /// The lowest count: the count, where there is only one.
    pub(super) fn first(self) -> u32 {
        self.counts.trailing_zeros()
    }

    /// The count, when there is only one.
    fn known(self) -> Option<usize> {
        (self.counts.count_ones() == 1).then(|| self.counts.trailing_zeros() as usize)
    }

    /// These counts in this order: no order is kept where no byte is
    /// unfinished.
    fn of(counts: u8, order: Order) -> Taken {
        let order = (counts != 1).then_some(order);
        Taken { counts, order }
    }

    /// One or the other.
    fn or(self, other: Taken) -> Taken {
        let order = match (self.inside(), other.inside()) {
            _ if self.counts == 0 => other.order,
            _ if other.counts == 0 => self.order,
            (true, true) => self.order.filter(|_| self.order == other.order),
            (true, false) => self.order,
            (false, _) => other.order,
        };
        Taken {
            counts: self.counts | other.counts,
            order,
        }
    }
}

/// Where a field stands in a byte.
#[derive(Clone, Copy)]
pub(super) struct Bits {
    /// Bits of its first byte that the fields before it took.
    pub(super) before: Taken,
    /// Bits taken of the byte it ends in.
    after: Taken,
    /// Whether what follows may start where this one ends. If not, it
    /// starts at the next byte whatever is read, and this field leaves the
    /// plan there.
    followed: bool,
    /// Whether the slot has to say what the count after it is.
    kept: bool,
}

/// Bits read as one number.
#[derive(Clone, Copy)]
struct Run {
    width: usize,
    order: Order,
    /// The slot that keeps the number.
    value: Option<usize>,
}

/// A way in which a structure is read in a stream that it shares.
#[derive(Clone, Copy)]
pub(super) struct Way {
    /// The bits taken where it starts, for which it is read so.
    pub(super) count: usize,
    pub(super) entered: Entered,
    /// The bits that it may leave taken.
    after: Taken,
}

/// The rounds of a repeated structure.
pub(super) enum Rounds {
    /// What reads one, for a count or up to the end.
    Each(Vec<Op>),
    /// What reads them all, up to the one that a condition ends.
    Until(Op),
}

/// The elements of a repeated field, all of one type.
struct Elements<'a> {
    /// The field that is the array.
    id: u32,
    what: &'a What,
    /// The bits of a byte an element takes: none for what is not bits.
    run: Option<Run>,
    /// Bits taken of the byte the first one starts in.
    first: usize,
    count: Num,
    value: Option<usize>,
}

impl Elements<'_> {
    /// Bits taken of the byte where the element of this place starts.
    fn taken(&self, place: usize) -> usize {
        (self.first + place * self.run.map_or(0, |run| run.width)) % 8
    }
}

/// What a slot shared by the bit fields of a rule says.
#[derive(Clone, Copy)]
pub(super) enum Shared {
    /// How many bits of the byte being read are taken, once that depends on
    /// a value.
    Taken,
    /// How many elements the repeated field being read has.
    Count,
    /// Whether its last element is read.
    Ended,
    /// Where it stopped.
    Stop,
}

/// How what a field reads starts.
#[derive(Clone, Copy, PartialEq)]
enum Start {
    /// From a whole byte, whatever happens.
    Whole,
    /// From a whole byte, or nothing is read.
    Maybe,
    /// Perhaps with bits.
    Bits,
}

/// Through how many types inside one another a start is looked for.
const STARTS: usize = 64;

/// What was found of the types of a library, once for each.
#[derive(Default)]
pub(super) struct Known {
    starts: RefCell<HashMap<usize, Start>>,
    /// Bits that a type takes at least, up to those of a byte.
    least: RefCell<HashMap<usize, usize>>,
    ends: RefCell<HashMap<(usize, Taken), Taken>>,
    /// How many times a type was gone through to know where it ends: the
    /// work of it, for the test of that work.
    #[cfg(test)]
    gone_through: std::cell::Cell<usize>,
    /// The types that something enters inside a byte: learnt from one pass
    /// to the next.
    entered: BTreeSet<usize>,
}

impl Scope {
    /// A slot that bit fields share, the same all over the rule.
    fn shared(&mut self, what: Shared) -> usize {
        match self.shared[what as usize] {
            Some(kept) => kept,
            None => {
                let kept = self.take();
                self.shared[what as usize] = Some(kept);
                kept
            }
        }
    }

    /// The slot that says how many bits of the byte being read are taken.
    fn count_slot(&mut self) -> usize {
        self.shared(Shared::Taken)
    }

    /// How many bits are taken, as a number: known here, or in the slot.
    fn count(&mut self, taken: Taken) -> Num {
        match taken.known() {
            Some(count) => num(count as i64),
            None => slot(self.count_slot()),
        }
    }

    /// What is written for each count of bits taken, chosen by the count.
    pub(super) fn by_count(&mut self, mut each: Vec<(usize, Vec<Op>)>) -> Vec<Op> {
        if each.len() == 1 {
            return each.remove(0).1;
        }
        let of = |(count, ops)| case(count as i64, Op::Seq(ops));
        let cases: Vec<_> = each.into_iter().map(of).collect();
        vec![switch(slot(self.count_slot()), cases)]
    }

    /// A field that `read` reads, and leaves the plan at the start of a byte
    /// that is not finished when `left` is 1: the field has that byte whole.
    /// What follows goes on from its start, unless it is not `followed`.
    fn last_byte_whole(&mut self, id: u32, read: Op, left: Num, followed: bool) -> Vec<Op> {
        if left == num(0) {
            return vec![field(id, read)];
        }
        if !followed {
            return vec![field(id, Op::Seq(vec![read, skip(left)]))];
        }
        let stop = self.shared(Shared::Stop);
        let read = Op::Seq(vec![read, set(stop, Num::Pos), skip(left)]);
        vec![also(field(id, read)), skip(slot(stop) - Num::Pos)]
    }

    /// Passes the byte that the fields before left unfinished.
    fn finish_byte(&mut self, before: Taken) -> Vec<Op> {
        match before.inside() {
            true => vec![skip(known(self.count(before).is_not(0)))],
            false => Vec::new(),
        }
    }

    /// What is left to do where a field is not read: nothing, unless what
    /// follows starts at the next byte whatever happens.
    pub(super) fn passed_over(&mut self) -> Op {
        match self.bits {
            Some(bits) if !bits.followed => Op::Seq(self.finish_byte(bits.before)),
            _ => nothing(),
        }
    }

    /// What expressions see once the field being written is read.
    pub(super) fn settle(&mut self, what: &What) {
        let Some(bits) = self.bits else {
            return;
        };
        self.past = !bits.followed;
        self.taken = match (bits.after.known(), what) {
            (Some(count), _) => num(count as i64),
            (None, _) if bits.kept => slot(self.count_slot()),
            (None, What::Bits { width, .. }) => moved(self.count(bits.before), usize::from(*width)),
            // Nothing is worked out there.
            (None, _) => num(0),
        };
    }

    /// How far the position Kaitai gives is after that of the plan, which
    /// stays at the start of a byte that is not finished.
    pub(super) fn ahead_by(&self) -> Option<Num> {
        let inside = !self.past && self.taken != num(0);
        inside.then(|| known(self.taken.clone().is_not(0)))
    }

    /// Whether the stream is at its end: a byte that is not finished is
    /// not the end.
    pub(super) fn at_end(&self) -> Num {
        match &self.taken {
            Num::Const(0) => Num::Left.is(0),
            Num::Const(_) => num(0),
            _ if !self.past => Num::Left.is(0),
            taken => Num::Left.is(0) & taken.clone().is(0),
        }
    }

    /// The number of the round being written, for the element that is
    /// `step` places after the first of its round.
    pub(super) fn round(&self, counter: usize) -> Num {
        match self.step {
            0 => slot(counter),
            step => slot(counter) + step as i64,
        }
    }

    /// Moves the counter of rounds, when there is one.
    fn advance(&self, by: usize) -> Option<Op> {
        let counter = self.index.flatten().filter(|_| by > 0)?;
        Some(set(counter, slot(counter) + by as i64))
    }
}

impl<'a> Lowerer<'a> {
    /// The order bits are taken in: what a type says, or the nearest type
    /// around it, and from the highest bit of a byte when none does.
    pub(super) fn bit_order(&self, ty: usize) -> Order {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if let Some(order) = node.ty.bit_endian {
                return order;
            }
            at = node.parent;
        }
        Order::Big
    }

    // Places in a byte.

    /// The bits that may be taken where an attribute ends, from those that
    /// may be where it starts.
    fn taken_after(&self, ty: usize, attr: &Attr, before: Taken, ends: Ends) -> Taken {
        let read = match &attr.repeat {
            None => self.after_one(ty, attr, &attr.what, before, ends),
            Some(repeat) => self.after_all(ty, attr, repeat, before, ends),
        };
        match attr.cond {
            // What is not read changes nothing.
            Some(_) => read.or(before),
            None => read,
        }
    }

    /// Likewise after one element is read as this.
    fn after_one(&self, ty: usize, attr: &Attr, what: &What, before: Taken, ends: Ends) -> Taken {
        match what {
            What::Bits { width, order } => {
                let order = order.unwrap_or_else(|| self.bit_order(ty));
                Taken::of(before.counts.rotate_left(u32::from(*width % 8)), order)
            }
            What::Switch(choice) => {
                // No case for the value: bytes when the field has a size,
                // and nothing is read otherwise.
                let none = match (choice.default(), is_counted(attr)) {
                    (Some(_), _) => None,
                    (None, true) => Some(Taken::NONE),
                    (None, false) => Some(before),
                };
                let cases = choice.cases.iter();
                let ends = cases.map(|(_, what)| self.after_one(ty, attr, what, before, ends));
                ends.chain(none).reduce(Taken::or).unwrap_or(Taken::NONE)
            }
            What::User { path, .. } if attr.extent.is_none() => {
                let Some(callee) = self.find_type(ty, path) else {
                    return Taken::NONE;
                };
                let entered = self.passed_first(callee, before);
                let each = entered.alone().map(|entered| ends(callee, entered));
                each.reduce(Taken::or).unwrap_or(Taken::NEVER)
            }
            // Whole bytes.
            _ => Taken::NONE,
        }
    }

    /// Likewise after all the elements of a repeated attribute.
    fn after_all(
        &self,
        ty: usize,
        attr: &Attr,
        repeat: &Repeat,
        before: Taken,
        ends: Ends,
    ) -> Taken {
        let fixed = |count| self.constant(ty, count);
        if let Some((_, last)) = self.crossed(ty, attr, before, ends) {
            return match repeat {
                Repeat::Times(count) => match fixed(count) {
                    Some(count @ ..=64) => (0..count).fold(before, |taken, _| {
                        self.after_one(ty, attr, &attr.what, taken, ends)
                    }),
                    Some(_) => last,
                    None => before.or(last),
                },
                Repeat::ToEnd | Repeat::Many { .. } => Taken::NONE,
                Repeat::Until(_) => last,
            };
        }
        if !in_bits(&attr.what) {
            return match repeat {
                Repeat::Times(count) => match fixed(count) {
                    Some(1..) => Taken::NONE,
                    Some(_) => before,
                    None => before.or(Taken::NONE),
                },
                // An element is read where a byte is unfinished: Kaitai is
                // not at the end of a stream then.
                _ => Taken::NONE,
            };
        }
        let of = |what: &What| {
            let What::Bits { width, order } = what else {
                return Taken::NONE;
            };
            let width = usize::from(*width);
            let after = |elements: usize| before.counts.rotate_left((elements * width % 8) as u32);
            let counts = match repeat {
                // It ends with the last byte.
                Repeat::ToEnd => 1,
                Repeat::Times(count) if fixed(count).is_some() => {
                    after(fixed(count).unwrap_or(0).rem_euclid(8) as usize)
                }
                _ => (0..round(width)).fold(0, |all, elements| all | after(elements)),
            };
            Taken::of(counts, order.unwrap_or_else(|| self.bit_order(ty)))
        };
        match &attr.what {
            What::Switch(choice) => {
                let none = choice.default().is_none().then_some(before);
                let ends = choice.cases.iter().map(|(_, what)| of(what));
                ends.chain(none).reduce(Taken::or).unwrap_or(before)
            }
            what => of(what),
        }
    }

    /// The bits that may be taken where an element of a repeated structure
    /// starts, and where one ends, when that may be inside a byte: nothing
    /// when each passes what is unfinished before it, and ends with a whole
    /// byte.
    fn crossed(&self, ty: usize, attr: &Attr, before: Taken, ends: Ends) -> Option<(Taken, Taken)> {
        let alone = matches!(attr.repeat, None | Some(Repeat::Many { .. }));
        let choice = matches!(attr.what, What::Switch(_)) && !in_bits(&attr.what);
        if alone || attr.extent.is_some() || !(choice || self.shares(ty, &attr.what, ends)) {
            return None;
        }
        let mut starts = before;
        let last = loop {
            let last = self.after_one(ty, attr, &attr.what, starts, ends);
            let all = starts.or(last);
            // There are eight counts, and each turn but the last adds one.
            if all.counts == starts.counts {
                break last;
            }
            starts = all;
        };
        let whole = self.starts_as(ty, attr, &attr.what, &mut Vec::new()) == Start::Whole;
        let crossed = last.inside() || starts.inside() && !whole;
        crossed.then_some((starts, last))
    }

    /// Whether something is a structure that may go on from bits that are
    /// left, or leave some, or a choice of types that has one.
    fn shares(&self, ty: usize, what: &What, ends: Ends) -> bool {
        match what {
            What::User { path, .. } => self.find_type(ty, path).is_some_and(|callee| {
                !self.starts_whole(callee) || ends(callee, Taken::NONE).inside()
            }),
            What::Switch(choice) => {
                let mut cases = choice.cases.iter();
                cases.any(|(_, what)| self.shares(ty, what, ends))
            }
            _ => false,
        }
    }

    /// Where the elements of a repeated structure stand, when one may start
    /// or end inside a byte. The slot always says how many bits are taken
    /// when that is not one number.
    pub(super) fn crossing(&self, scope: &mut Scope, attr: &Attr) -> Option<Bits> {
        let before = scope.bits.map_or(Taken::NONE, |bits| bits.before);
        let ends = |ty: usize, taken: Taken| self.ends_at(ty, taken);
        let (before, after) = self.crossed(scope.ty, attr, before, &ends)?;
        let bits = Bits {
            before,
            after,
            followed: true,
            kept: before.known().is_none(),
        };
        (scope.bits, scope.taken) = (Some(bits), scope.count(before));
        Some(bits)
    }

    /// Where each field of the sequence of a type stands in a byte, for a
    /// rule that enters it so.
    pub(super) fn stands(&self, ty: usize, entered: Entered) -> Vec<Bits> {
        self.stands_with(ty, entered, &|ty, taken| self.ends_at(ty, taken))
    }

    fn stands_with(&self, ty: usize, entered: Entered, ends: Ends) -> Vec<Bits> {
        let seq = &self.nodes[ty].ty.seq;
        let mut taken = entered.unwrap_or(Taken::NONE);
        let fields = seq.iter().enumerate();
        let stand = |(index, attr): (usize, &Attr)| {
            let before = taken;
            let after = self.taken_after(ty, attr, before, ends);
            let next = seq.get(index + 1);
            let followed = match next {
                Some(next) => !self.closes(ty, next),
                None => entered.is_some(),
            };
            // Who asks for the count: the field that goes on from it, a
            // caller of the type for its last field, and what is checked
            // of the field itself.
            let until = matches!(attr.repeat, Some(Repeat::Until(_)));
            let asked = followed || next.is_none() || attr.valid.is_some() || until;
            taken = match followed {
                true => after,
                false => Taken::NONE,
            };
            Bits {
                before,
                after,
                followed,
                kept: asked && after.known().is_none(),
            }
        };
        fields.map(stand).collect()
    }

    /// The bits that may be taken of its last byte where a type ends, when
    /// so many are taken where it starts.
    ///
    /// Types read one another, themselves included: each is taken to end
    /// nowhere, and is looked at again when what it reads is found to end
    /// somewhere more. There are eight places and two orders.
    fn ends_at(&self, ty: usize, taken: Taken) -> Taken {
        if let Some(ends) = self.bits.ends.borrow().get(&(ty, taken)) {
            return *ends;
        }
        let first = (ty, taken);
        let mut found = HashMap::from([(first, Taken::NEVER)]);
        let mut readers: HashMap<(usize, Taken), Vec<(usize, Taken)>> = HashMap::new();
        let mut left = vec![first];
        while let Some(one) = left.pop() {
            let asked = RefCell::new(Vec::new());
            let ends = |ty: usize, taken: Taken| {
                let known = self.bits.ends.borrow().get(&(ty, taken)).copied();
                known.unwrap_or_else(|| {
                    asked.borrow_mut().push((ty, taken));
                    let found = found.get(&(ty, taken)).copied();
                    found.unwrap_or(Taken::NEVER)
                })
            };
            #[cfg(test)]
            self.bits.gone_through.update(|count| count + 1);
            let last = self.stands_with(one.0, Some(one.1), &ends).pop();
            let last = last.map_or(one.1, |bits| bits.after);
            for read in asked.into_inner() {
                let readers = readers.entry(read).or_default();
                if !readers.contains(&one) {
                    readers.push(one);
                }
                found.entry(read).or_insert_with(|| {
                    left.push(read);
                    Taken::NEVER
                });
            }
            if found.insert(one, last) != Some(last) {
                left.extend(readers.get(&one).into_iter().flatten());
            }
        }
        // One that never ends is no match: nothing is asked of its end.
        let ends = found.into_iter().map(|(of, ends)| match ends.counts {
            0 => (of, Taken::NONE),
            _ => (of, ends),
        });
        let mut known = self.bits.ends.borrow_mut();
        known.extend(ends);
        known[&first]
    }

    /// Whether the fields before one may leave a byte begun, in a type that
    /// starts at a whole one: the field goes on from it, or passes it.
    pub(super) fn begun_before(&self, ty: usize, field: usize) -> bool {
        let stands = self.stands(ty, None);
        let last = field.checked_sub(1).and_then(|last| stands.get(last));
        last.is_some_and(|bits| bits.after.inside())
    }

    /// Whether the sequence of a type may end inside a byte.
    pub(super) fn ends_inside_a_byte(&self, ty: usize) -> bool {
        self.ends_at(ty, Taken::NONE).inside()
    }

    /// Whether an attribute reads from a whole byte whatever happens: the
    /// field before it may then leave the plan after the byte it ends in.
    pub(super) fn closes(&self, ty: usize, attr: &Attr) -> bool {
        self.starts(ty, attr, &mut Vec::new()) == Start::Whole
    }

    /// How what an attribute reads starts.
    fn starts(&self, ty: usize, attr: &Attr, inside: &mut Vec<usize>) -> Start {
        let always = attr.cond.is_none()
            && match &attr.repeat {
                None | Some(Repeat::Until(_)) => true,
                Some(Repeat::Times(count)) => self.constant(ty, count).is_some_and(|n| n > 0),
                Some(Repeat::ToEnd | Repeat::Many { .. }) => false,
            };
        match self.starts_as(ty, attr, &attr.what, inside) {
            Start::Whole if !always => Start::Maybe,
            start => start,
        }
    }

    /// How one element starts when it is read as this.
    fn starts_as(&self, ty: usize, attr: &Attr, what: &What, inside: &mut Vec<usize>) -> Start {
        match what {
            What::Bits { .. } => Start::Bits,
            // A structure of the same stream starts as its first field
            // that reads something.
            What::User { path, .. } if attr.extent.is_none() => match self.find_type(ty, path) {
                Some(callee) => self.type_starts(callee, inside),
                None => Start::Whole,
            },
            What::Switch(choice) => {
                let mut all = match choice.default().is_some() || is_counted(attr) {
                    true => Start::Whole,
                    false => Start::Maybe,
                };
                for (_, what) in &choice.cases {
                    match self.starts_as(ty, attr, what, inside) {
                        Start::Bits => return Start::Bits,
                        Start::Maybe => all = Start::Maybe,
                        Start::Whole => {}
                    }
                }
                all
            }
            _ => Start::Whole,
        }
    }

    /// How the sequence of a type starts. A type inside itself, or too many
    /// types down, is taken to start with bits: nothing is left out then.
    fn type_starts(&self, ty: usize, inside: &mut Vec<usize>) -> Start {
        // What reads it is shown whole bytes, even to read none.
        if self.is_opaque(ty) {
            return Start::Whole;
        }
        if let Some(known) = self.bits.starts.borrow().get(&ty) {
            return *known;
        }
        if inside.len() >= STARTS || inside.contains(&ty) {
            return Start::Bits;
        }
        inside.push(ty);
        let seq = self.nodes[ty].ty.seq.iter();
        let starts = seq.map(|attr| self.starts(ty, attr, inside));
        // What reads nothing, or whole bytes, leaves it to the next.
        let mut said = starts.filter(|start| *start != Start::Maybe);
        let first = said.next().unwrap_or(Start::Maybe);
        inside.pop();
        self.bits.starts.borrow_mut().insert(ty, first);
        first
    }

    /// Whether any type reads bit fields.
    pub(super) fn has_bits(&self) -> bool {
        let read = |instance: &Instance| match &instance.body {
            InstanceBody::Read { attr, .. } => in_bits(&attr.what),
            InstanceBody::Value { .. } => false,
        };
        self.nodes.iter().any(|node| {
            let mut seq = node.ty.seq.iter();
            seq.any(|attr| in_bits(&attr.what)) || node.ty.instances.iter().any(read)
        })
    }

    /// Whether a type starts by reading whole bytes, whatever happens.
    pub(super) fn starts_whole(&self, ty: usize) -> bool {
        self.type_starts(ty, &mut Vec::new()) == Start::Whole
    }

    /// The bits that are taken where a structure starts, which are none
    /// when it passes them whatever happens.
    fn passed_first(&self, callee: usize, before: Taken) -> Taken {
        match before.inside() && self.starts_whole(callee) {
            true => Taken::NONE,
            false => before,
        }
    }

    /// How many bits an attribute takes at least when it is read once, up
    /// to those of a byte: fewer than it does where that is not looked at.
    fn least(&self, ty: usize, attr: &Attr, what: &What, inside: &mut Vec<usize>) -> usize {
        // A number or bits of a choice are read as if it had no size.
        let choice = matches!(what, What::Switch(_)) && may_stand(attr);
        if let Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) = &attr.extent
            && !(choice || as_it_stands(attr, what))
        {
            return 8 * usize::from(self.constant(ty, size).is_some_and(|size| size > 0));
        }
        match what {
            What::Bits { width, .. } => usize::from(*width).min(8),
            What::Number(_) => 8,
            What::User { path, .. } if attr.extent.is_none() => {
                let callee = self.find_type(ty, path);
                callee.map_or(0, |callee| self.type_takes(callee, inside))
            }
            What::Switch(choice) if choice.default().is_some() => {
                let cases = choice.cases.iter();
                let each = cases.map(|(_, what)| self.least(ty, attr, what, inside));
                each.min().unwrap_or(0)
            }
            _ => 0,
        }
    }

    /// The same for the sequence of a type.
    fn type_takes(&self, ty: usize, inside: &mut Vec<usize>) -> usize {
        if let Some(known) = self.bits.least.borrow().get(&ty) {
            return *known;
        }
        if inside.len() >= STARTS || inside.contains(&ty) {
            return 0;
        }
        inside.push(ty);
        let mut least = 0;
        for attr in &self.nodes[ty].ty.seq {
            let always = match &attr.repeat {
                _ if attr.cond.is_some() => false,
                None | Some(Repeat::Until(_)) => true,
                Some(Repeat::Times(count)) => self.constant(ty, count).is_some_and(|n| n > 0),
                Some(Repeat::ToEnd | Repeat::Many { .. }) => false,
            };
            if always {
                least += self.least(ty, attr, &attr.what, inside);
            }
            if least >= 8 {
                break;
            }
        }
        inside.pop();
        self.bits.least.borrow_mut().insert(ty, least.min(8));
        least.min(8)
    }

    /// Says where a field of the sequence stands, before it is written.
    /// Gives what must run before it.
    pub(super) fn stand(&mut self, scope: &mut Scope, attr: &Attr, bits: Bits) -> Vec<Op> {
        let inside = bits.before.inside() || bits.after.inside();
        scope.bits = (inside || in_bits(&attr.what)).then_some(bits);
        scope.past = false;
        scope.taken = match scope.bits {
            Some(_) => scope.count(bits.before),
            None => num(0),
        };
        // What the slot says when nothing is read, or nothing that sets
        // it.
        match (scope.bits.is_some() && bits.kept, bits.before.known()) {
            (true, Some(count)) => vec![set(scope.count_slot(), count as i64)],
            _ => Vec::new(),
        }
    }

    /// Where what is said of a rule stands before its sequence is read, the
    /// order of its bytes for one.
    pub(super) fn enter(&mut self, scope: &mut Scope, entered: Entered) {
        let before = entered.unwrap_or(Taken::NONE);
        scope.taken = num(before.first().into());
        scope.bits = before.inside().then_some(Bits {
            before,
            after: before,
            followed: true,
            kept: false,
        });
        if before.inside() && self.bits.entered.insert(scope.ty) {
            self.changed = true;
        }
    }

    /// Where a field stands that is read by itself, from a whole byte and
    /// with nothing after it: an instance, or an element read again.
    pub(super) fn alone(&self, ty: usize, attr: &Attr) -> Option<Bits> {
        let ends = |ty: usize, taken: Taken| self.ends_at(ty, taken);
        let after = self.taken_after(ty, attr, Taken::NONE, &ends);
        (in_bits(&attr.what) || after.inside()).then_some(Bits {
            before: Taken::NONE,
            after,
            followed: false,
            kept: false,
        })
    }

    /// Whether what is read by itself may end inside a byte.
    pub(super) fn leaves_bits(&self, ty: usize, attr: &Attr) -> bool {
        self.alone(ty, attr).is_some_and(|bits| bits.after.inside())
    }

    /// Refuses to read again, as one element is read, an element that may
    /// take part of a byte: where it starts in its byte is not kept.
    pub(super) fn whole_again(&mut self, scope: &Scope, (ty, field): (usize, usize), attr: &Attr) {
        let before = self.stands(ty, None).get(field).map(|bits| bits.before);
        let before = before.unwrap_or(Taken::NONE);
        let ends = |ty: usize, taken: Taken| self.ends_at(ty, taken);
        let first = self.starts_as(ty, attr, &attr.what, &mut Vec::new());
        let entered = self.bits.entered.contains(&ty) && first != Start::Whole;
        let crossed = self.crossed(ty, attr, before, &ends).is_some();
        if inside_a_byte(&attr.what) || crossed || entered {
            self.refuse_again(&scope.at, AGAIN, (ty, field));
        }
    }

    /// What comes before what is read from whole bytes: the byte that bit
    /// fields left unfinished is passed. A structure of the same stream
    /// that may start with bits goes on from that byte.
    pub(super) fn on_a_byte(&mut self, scope: &mut Scope, attr: &Attr, what: &What) -> Vec<Op> {
        let bits = match (what, scope.bits) {
            (What::Bits { .. } | What::Switch(_), _) | (_, None) => return Vec::new(),
            (_, Some(bits)) => bits,
        };
        let whole = self.starts_as(scope.ty, attr, what, &mut Vec::new()) == Start::Whole;
        if !(bits.before.inside() && whole) {
            return Vec::new();
        }
        let mut ops = scope.finish_byte(bits.before);
        if bits.kept {
            ops.push(set(scope.count_slot(), 0));
        }
        (scope.taken, scope.past) = (num(0), false);
        ops
    }

    /// What comes before and after the rounds of a repeated field that is
    /// not bits, where a byte may be unfinished: the first element that is
    /// read passes it, and the count is worked out before that. With no
    /// element the array is empty where the plan stands, and what there is
    /// to pass is passed after it.
    pub(super) fn around_rounds(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        count: &mut Num,
    ) -> (Vec<Op>, Vec<Op>) {
        let (Some(repeat), Some(bits)) = (&attr.repeat, scope.bits) else {
            return (Vec::new(), Vec::new());
        };
        if !bits.before.inside() {
            return (Vec::new(), Vec::new());
        }
        // An element that may read nothing, or start with bits, would not
        // pass the byte: a plan does not follow that where the number of
        // elements is what matches.
        let once = Attr {
            repeat: None,
            cond: None,
            ..attr.clone()
        };
        if !self.closes(scope.ty, &once) {
            self.refuse(scope, HALFWAY);
        }
        let taken = scope.count(bits.before);
        let mut passed = scope.finish_byte(bits.before);
        if bits.kept {
            passed.push(set(scope.count_slot(), 0));
        }
        let mut ops = Vec::new();
        let some = match repeat {
            Repeat::Times(_) => {
                *count = known(count.clone());
                if !matches!(count, Num::Const(_)) {
                    let kept = scope.shared(Shared::Count);
                    ops.push(set(kept, count.clone()));
                    *count = slot(kept);
                }
                known(count.clone().above(0))
            }
            // Kaitai is not at the end of a stream while a byte is
            // unfinished: it reads one more element, which is no match
            // when no byte is left.
            Repeat::ToEnd => {
                passed.push(check(Num::Left.is_not(0)));
                known(taken.is_not(0))
            }
            Repeat::Until(_) | Repeat::Many { .. } => num(1),
        };
        let mut after = Vec::new();
        match some {
            Num::Const(0) => after.push(scope.passed_over()),
            Num::Const(_) => ops.extend(passed),
            some => {
                // No element of a field read to the end: the byte was
                // already finished.
                if !matches!(repeat, Repeat::ToEnd) && !bits.followed {
                    let none = case(0, scope.passed_over());
                    after.push(switch_or(some.clone(), [none], nothing()));
                }
                ops.push(switch_or(some, [case(0, nothing())], Op::Seq(passed)));
            }
        }
        // The elements start at a whole byte.
        (scope.bits, scope.taken) = (None, num(0));
        (ops, after)
    }

    /// Refuses a choice of types that has bits as a type of another choice:
    /// no description says one, but a model can.
    pub(super) fn not_nested(&mut self, scope: &Scope, what: &What) {
        if matches!(what, What::Switch(_)) && in_bits(what) {
            self.refuse(scope, NESTED);
        }
    }

    /// Whether an attribute that is repeated is read several elements to a
    /// round: it has bits, and an element may start or end inside a byte.
    pub(super) fn in_rounds(&self, scope: &Scope, attr: &Attr) -> bool {
        match (&attr.repeat, scope.bits) {
            (Some(_), Some(bits)) => {
                in_bits(&attr.what) && (bits.before.inside() || inside_a_byte(&attr.what))
            }
            _ => false,
        }
    }

    // Bit fields.

    /// A bit field. Where the count of bits taken before it is not known
    /// here, it is written for each that may be.
    pub(super) fn bits(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        what: &What,
        value: Option<usize>,
    ) -> Vec<Op> {
        let Some(bits) = scope.bits else {
            return vec![self.no(scope, NESTED)];
        };
        let Some(run) = self.run(scope, attr, what, value) else {
            unreachable!("only a bit field is read here");
        };
        let mut each = Vec::new();
        for taken in bits.before.each() {
            each.push((taken, self.bits_at(scope, attr, taken, run, bits.followed)));
        }
        let mut ops = scope.by_count(each);
        if bits.kept && run.width % 8 != 0 {
            let after = moved(scope.count(bits.before), run.width);
            ops.push(set(scope.count_slot(), after));
        }
        ops
    }

    /// The bits that an element of an attribute is, when it is a bit field.
    fn run(
        &mut self,
        scope: &Scope,
        attr: &Attr,
        what: &What,
        value: Option<usize>,
    ) -> Option<Run> {
        let What::Bits { width, order } = what else {
            return None;
        };
        let order = order.unwrap_or_else(|| self.bit_order(scope.ty));
        let before = scope.bits.map_or(Taken::NONE, |bits| bits.before);
        if before.inside() && before.order != Some(order) {
            self.refuse(scope, "bits/two orders in one byte");
        }
        if attr.extent.is_some() && !as_it_stands(attr, what) {
            self.refuse(scope, "bits/with a size");
        }
        Some(Run {
            width: usize::from(*width),
            order,
            value,
        })
    }

    /// A bit field after `taken` bits of its first byte. Its span is the
    /// bytes that hold its bits, and the field after it may start in the
    /// last of them: those bytes are then read again. Its number is worked
    /// out from the bytes ahead, before they are passed.
    fn bits_at(
        &mut self,
        scope: &Scope,
        attr: &Attr,
        taken: usize,
        run: Run,
        followed: bool,
    ) -> Vec<Op> {
        let Run {
            width,
            order,
            value,
        } = run;
        let reading = Reading::Bits {
            taken: taken as u8,
            width: width as u8,
            order,
        };
        let id = self.field(scope, attr, reading);
        let reach = taken + width;
        let (whole, left) = (reach / 8, reach % 8);
        let span = field(id, skip(reach.div_ceil(8) as i64));
        let mut ops = Vec::new();
        if let Some(value) = value {
            ops.push(set(value, bit_field(order, taken, width)));
        }
        if left != 0 && followed {
            ops.push(also(span));
            ops.extend((whole > 0).then(|| skip(whole as i64)));
        } else {
            ops.push(span);
        }
        ops
    }

    /// Bit fields that are repeated, or a choice of types with some, when
    /// an element may start or end inside a byte. The counter of rounds is
    /// set by whoever writes this.
    pub(super) fn repeated_bits(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        id: u32,
        count: Num,
        value: Option<usize>,
    ) -> Vec<Op> {
        let (Some(repeat), Some(bits)) = (&attr.repeat, scope.bits) else {
            unreachable!("a repeated field that has bits");
        };
        if let (Some(_), Some(sort)) = (&attr.valid, sort(&attr.what)) {
            self.refuse(scope, format!("valid/on {sort}"));
        }
        // The count is worked out once, where the first element starts.
        let mut ops = Vec::new();
        let count = match known(count) {
            Num::Const(count) => num(count),
            count => {
                let kept = scope.shared(Shared::Count);
                ops.push(set(kept, count));
                slot(kept)
            }
        };
        let of = |what, run, first| Elements {
            id,
            what,
            run,
            first,
            count: count.clone(),
            value,
        };
        match &attr.what {
            What::Switch(choice) => {
                let asked = scope.index;
                let (on, keys) = self.chosen(scope, choice);
                scope.flush(&mut ops);
                if bits.before.inside() {
                    self.refuse(scope, "bits/in a repeated choice that starts inside a byte");
                }
                // The choice is made once, for all the elements.
                if reads_here(&on) || divides(&on) || scope.index != asked {
                    self.refuse(scope, "bits/in a choice that each element makes");
                }
                scope.taken = num(0);
                let (mut cases, mut default) = (Vec::new(), None);
                for ((_, what), key) in choice.cases.iter().zip(keys) {
                    let run = self.run(scope, attr, what, value);
                    let body = self.perhaps(scope, |own, scope| {
                        own.elements(scope, attr, repeat, of(what, run, 0))
                    });
                    let body = Op::Seq(body);
                    match key {
                        None => default = Some(body),
                        Some(key) => cases.push(case(key, body)),
                    }
                }
                // An element that reads nothing is no round. One that has a
                // size is bytes where no case is the one.
                let none =
                    match repeat {
                        _ if default.is_some() => fail(),
                        _ if attr.extent.is_some() => {
                            let bytes = of(&What::Bytes, None, 0);
                            Op::Seq(self.perhaps(scope, |own, scope| {
                                own.elements(scope, attr, repeat, bytes)
                            }))
                        }
                        Repeat::Times(_) => field(id, times(count.clone(), nothing())),
                        Repeat::ToEnd => field(id, end()),
                        Repeat::Until(_) | Repeat::Many { .. } => fail(),
                    };
                ops.push(switch_or(on, cases, default.unwrap_or(none)));
            }
            what => {
                let run = self.run(scope, attr, what, value);
                let mut each = Vec::new();
                for first in bits.before.each() {
                    let read = self.elements(scope, attr, repeat, of(what, run, first));
                    each.push((first, read));
                }
                ops.extend(scope.by_count(each));
            }
        }
        ops
    }

    /// The elements of a repeated field, all of one type, from a place in a
    /// byte that is known. A round reads as many as it takes to come back
    /// to that place, so it takes whole bytes; the elements that do not
    /// make a round come after.
    fn elements(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        repeat: &'a Repeat,
        of: Elements<'a>,
    ) -> Vec<Op> {
        let Some(bits) = scope.bits else {
            unreachable!("a field that has bits");
        };
        let width = of.run.map_or(8, |run| run.width);
        let round = round(width);
        let mut body = Vec::new();
        // Bits taken where the last one ends, and how many whole bytes are
        // passed by then, when that is a number.
        let (last, passed) = match repeat {
            Repeat::Times(_) => {
                let mut ops = Vec::new();
                for place in 0..round {
                    ops.extend(self.nth(scope, attr, &of, place, place).0);
                }
                ops.extend(scope.advance(round));
                let rounds = known(of.count.clone() >> i64::from(round.trailing_zeros()));
                if rounds != num(0) {
                    body.push(times(rounds, Op::Seq(ops)));
                }
                for place in 0..round - 1 {
                    let rest = of.count.clone() & (round as i64 - 1);
                    let there = known(rest.above(place as i64));
                    if there == num(0) {
                        break;
                    }
                    let mut ops = self.nth(scope, attr, &of, place, 0).0;
                    ops.extend(scope.advance(1));
                    match there {
                        Num::Const(_) => body.extend(ops),
                        there => body.push(switch_or(there, [case(0, nothing())], Op::Seq(ops))),
                    }
                }
                let bits = known(of.count.clone() * width as i64 + of.first as i64);
                let last = match round {
                    1 => num(of.first as i64),
                    _ => known(bits.clone() & 7),
                };
                (last, Some(known(bits >> 3)))
            }
            Repeat::ToEnd => {
                // It ends where an element ends at the end of the last
                // byte. When none ever does, Kaitai reads too far.
                let Some(first) = (0..round).find(|place| of.taken(*place) == 0) else {
                    return vec![fail()];
                };
                for place in 0..first {
                    body.extend(self.nth(scope, attr, &of, place, 0).0);
                    body.extend(scope.advance(1));
                }
                // A round that fails where the stream ends must not touch
                // what is known of the last element.
                let mut ops = vec![check(Num::Left.is_not(0))];
                for step in 0..round {
                    ops.extend(self.nth(scope, attr, &of, first + step, step).0);
                }
                ops.extend(scope.advance(round));
                body.extend([many(Op::Seq(ops)), end()]);
                (num(0), None)
            }
            // The rounds in which no element is the last, then the one that
            // has it, read again. A round that stops for another reason
            // stops there again, and nothing matches.
            Repeat::Until(_) => {
                let mut ops = Vec::new();
                for place in 0..round {
                    let (one, ended) = self.nth(scope, attr, &of, place, place);
                    ops.extend(one);
                    ops.push(check(ended.is(0)));
                }
                ops.extend(scope.advance(round));
                body.push(many(Op::Seq(ops)));
                let (one, ended) = self.nth(scope, attr, &of, 0, 0);
                body.extend(one);
                if round == 1 {
                    body.extend(scope.advance(1));
                    (num(of.first as i64), None)
                } else {
                    let (flag, at) = (scope.shared(Shared::Ended), scope.count_slot());
                    body.push(set(flag, ended));
                    body.extend(scope.advance(1));
                    body.push(set(at, of.taken(1) as i64));
                    for place in 1..round {
                        let (mut one, ended) = self.nth(scope, attr, &of, place, 0);
                        one.push(set(flag, ended));
                        one.extend(scope.advance(1));
                        one.push(set(at, of.taken(place + 1) as i64));
                        let next = case(0, Op::Seq(one));
                        body.push(switch_or(slot(flag), [next], nothing()));
                    }
                    (slot(at), None)
                }
            }
            Repeat::Many { .. } => return vec![self.no(scope, "enrich/text")],
        };
        // The array holds its last byte whole. No byte is taken when there
        // is no element.
        let mut partial = known(last.clone().is_not(0));
        let mut none = num(0);
        if let (Repeat::Times(_), true) = (repeat, of.first != 0) {
            partial = known(partial & of.count.clone().is_not(0));
            none = known(of.count.clone().is(0));
        }
        let skipped = |len: Num| (len != num(0)).then(|| skip(len));
        if !bits.followed {
            body.extend(skipped(partial));
            let array = field(of.id, Op::Seq(body));
            return [array].into_iter().chain(skipped(none)).collect();
        }
        let mut ops = Vec::new();
        match (partial, passed) {
            (Num::Const(0), _) => ops.push(field(of.id, Op::Seq(body))),
            (partial, Some(passed)) => {
                body.push(skip(partial));
                ops.push(also(field(of.id, Op::Seq(body))));
                ops.extend(skipped(passed));
            }
            (partial, None) => {
                let stop = scope.shared(Shared::Stop);
                body.extend([set(stop, Num::Pos), skip(partial)]);
                ops.push(also(field(of.id, Op::Seq(body))));
                ops.push(skip(slot(stop) - Num::Pos));
            }
        }
        // After whole bytes the slot says what it said before.
        if bits.kept && round > 1 {
            let at = scope.count_slot();
            if last != slot(at) {
                ops.push(set(at, last));
            }
        }
        ops
    }

    /// One element of a repeated field: the one at this place after the
    /// first, `step` in its round. With it, whether it is the last.
    fn nth(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        of: &Elements<'a>,
        place: usize,
        step: usize,
    ) -> (Vec<Op>, Num) {
        scope.step = step;
        (scope.taken, scope.past) = (num(of.taken(place) as i64), false);
        let mut ops = match of.run {
            Some(run) => self.bits_at(scope, attr, of.taken(place), run, true),
            None => self.element(scope, attr, of.what, of.value),
        };
        self.kept_as_read(scope, of.value, &mut ops);
        scope.taken = num(of.taken(place + 1) as i64);
        scope.added = true;
        if let (Some(valid), Some(value)) = (&attr.valid, of.value) {
            scope.own = true;
            ops.extend(self.valid(scope, attr, valid, value));
            scope.own = false;
        }
        let ended = match &attr.repeat {
            Some(Repeat::Until(ended)) => {
                scope.it = match (sort(&attr.what), of.value) {
                    (Some(sort), _) => It::Other(sort),
                    (None, Some(value)) => It::Value(slot(value)),
                    (None, None) => It::Nothing,
                };
                let ended = self.num(scope, ended);
                scope.flush(&mut ops);
                scope.it = It::Nothing;
                ended
            }
            _ => num(0),
        };
        (scope.added, scope.step) = (false, 0);
        (ops, ended)
    }

    // Other structures, and elements read again.

    /// Each way in which a structure of the stream of this one is entered
    /// where it stands: the count that chooses it, how its rule enters it,
    /// and how many bits it may leave taken.
    pub(super) fn ways_in(&mut self, scope: &Scope, callee: usize) -> Vec<Way> {
        // What always reads whole bytes has passed what was unfinished.
        let before = match (&scope.taken, scope.bits) {
            (Num::Const(0), _) | (_, None) => Taken::NONE,
            (_, Some(bits)) => bits.before,
        };
        let goes_on = scope.bits.is_some_and(|bits| bits.followed);
        let mut ways = Vec::new();
        for (count, taken) in before.each().zip(before.alone()) {
            let after = self.ends_at(callee, taken);
            if after.inside() && !self.is_alone(scope) {
                self.refuse(scope, SHARED);
            }
            let crossing = taken.inside() || goes_on && after.inside();
            ways.push(Way {
                count,
                entered: crossing.then_some(taken),
                after,
            });
        }
        ways
    }

    /// Whether nothing goes on from the byte that a composite ends in: the
    /// bits it leaves are dropped, or it is no composite. Where a field
    /// that is one stands in its byte is not followed.
    fn is_alone(&self, scope: &Scope) -> bool {
        let seq = &self.nodes[scope.ty].ty.seq;
        let attr = seq.get(scope.read).filter(|_| scope.reading.is_none());
        let next = seq.get(scope.read + 1);
        attr.is_none_or(|attr| {
            let dropped = next.is_some_and(|next| self.closes(scope.ty, next));
            scope.bits.is_some() || scope.home.is_some() || attr.repeat.is_none() && dropped
        })
    }

    /// A structure that its rule reads with `call`, as a field: the last
    /// byte it began is part of it, and the plan is left at the start of
    /// that byte where what follows may go on from it.
    pub(super) fn crossed_by(
        &mut self,
        scope: &mut Scope,
        callee: usize,
        (id, call): (u32, Op),
        way: Way,
    ) -> Vec<Op> {
        let (followed, kept) = match scope.bits {
            Some(bits) => (bits.followed, bits.kept),
            None => (false, false),
        };
        // A rule that passes its last byte says how many bits it took of
        // it to whoever asks.
        let asked = way.entered.is_some() || kept;
        let left = match way.after.known() {
            Some(left) => num(left as i64),
            None if asked => slot(self.left_by(scope, callee)),
            None => num(0),
        };
        let mut ops = match (way.entered, &left) {
            (None, _) | (_, Num::Const(0)) => vec![field(id, call)],
            _ => scope.last_byte_whole(id, call, known(left.clone().is_not(0)), followed),
        };
        if kept {
            ops.push(set(scope.count_slot(), left));
        }
        ops
    }

    /// The slot that keeps how many bits of its last byte a structure left
    /// taken, which its rule gives back.
    fn left_by(&mut self, scope: &mut Scope, callee: usize) -> usize {
        let asked = (callee, of_io(None, TAKEN));
        self.gives_back(scope, callee, &asked.1);
        let of_field = self.asked.entry((scope.ty, scope.place())).or_default();
        if !of_field.contains(&asked) {
            of_field.push(asked.clone());
            self.changed = true;
        }
        scope.member(scope.place(), &asked)
    }

    /// The rounds of a repeated structure whose elements may start or end
    /// inside a byte: `one` reads an element where `bits` says, and moves
    /// the counter. The slot says from one to the next how many bits are
    /// taken. `outer` is where the whole array stands.
    pub(super) fn crossed_rounds(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        (id, count, one): (u32, Num, Rounds),
        (bits, outer): (Bits, Option<Bits>),
    ) -> Vec<Op> {
        let mut ops = Vec::new();
        if let (true, Some(first)) = (bits.kept, outer.map_or(Some(0), |bits| bits.before.known()))
        {
            ops.push(set(scope.count_slot(), first as i64));
        }
        // One that takes less may leave the plan where it was, which is no
        // round of a repetition that is not counted.
        let whole = self.least(scope.ty, attr, &attr.what, &mut Vec::new()) >= 8;
        let mut some = num(1);
        let read = match one {
            Rounds::Each(one) => match &attr.repeat {
                Some(Repeat::Times(_)) => {
                    let count = match known(count) {
                        Num::Const(count) => num(count),
                        count => {
                            let kept = scope.shared(Shared::Count);
                            ops.push(set(kept, count));
                            slot(kept)
                        }
                    };
                    some = known(count.clone().above(0));
                    times(count, Op::Seq(one))
                }
                _ => {
                    let left = || Num::Left.is_not(0);
                    let mut round = vec![check(left())];
                    match whole {
                        true => round.extend(one),
                        // Eight of them take a byte.
                        false => {
                            let one = switch_or(left(), [case(0, nothing())], Op::Seq(one));
                            round.push(times(8, one));
                        }
                    }
                    Op::Seq(vec![many(Op::Seq(round)), end()])
                }
            },
            Rounds::Until(read) => {
                if !whole {
                    self.refuse(scope, HALFWAY);
                }
                read
            }
        };
        // An array of no element is empty, and what is unfinished before it
        // is passed after it.
        let left = known(scope.count(bits.before).is_not(0));
        let there = known(left.clone() & some.clone());
        let followed = outer.is_some_and(|bits| bits.followed);
        ops.extend(scope.last_byte_whole(id, read, there, followed));
        let passed = known(left & some.is(0));
        if !followed && passed != num(0) {
            ops.push(skip(passed));
        }
        ops
    }

    /// The number of one element of repeated bits, read again from its
    /// bytes: the array starts at `place` and has `count` elements.
    pub(super) fn bit_again(
        &mut self,
        scope: &mut Scope,
        array: &Array,
        [place, count, index]: [Num; 3],
    ) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        let What::Bits { width, order } = attr.what else {
            unreachable!("only an element that is bits is read here");
        };
        let order = order.unwrap_or_else(|| self.bit_order(array.owner));
        let width = usize::from(width);
        // Bits taken of the byte the array starts in: an instance starts
        // at a whole byte.
        let stands = self.stands(array.owner, None);
        let first = match stands.get(array.field) {
            // Where its structure starts in a byte is not kept.
            Some(_) if self.bits.entered.contains(&array.owner) => None,
            Some(bits) => bits.before.known(),
            None => Some(0),
        };
        let Some(first) = first else {
            self.refuse_again(&scope.at, AGAIN, (array.owner, array.field));
            return num(0);
        };
        let value = scope.borrow();
        let bit = known(index.clone() * width as i64 + first as i64);
        let (byte, taken) = (place + (bit.clone() >> 3), known(bit & 7));
        let read = |taken: usize| set(value, bit_field(order, taken, width));
        let (bytes, body) = match round(width) {
            1 => (num((first + width).div_ceil(8) as i64), read(first)),
            round => {
                let places = (0..round).map(|place| (first + place * width) % 8);
                let cases: Vec<_> = places
                    .map(|taken| case(taken as i64, read(taken)))
                    .collect();
                let bytes = (taken.clone() + (width + 7) as i64) >> 3;
                (bytes, switch(taken, cases))
            }
        };
        let found = at(byte.clone(), byte + bytes, body);
        let there = num(0).at_most(index.clone()) & index.below(count);
        if scope.doubt.is_some() {
            scope.before.push(set(value, 0));
        }
        scope.demand(there, vec![ahead(found)]);
        slot(value)
    }
}

/// Whether an attribute is a bit field, or a choice of types that has some.
pub(super) fn in_bits(what: &What) -> bool {
    match what {
        What::Bits { .. } => true,
        What::Switch(choice) => {
            let mut cases = choice.cases.iter();
            cases.any(|(_, what)| matches!(what, What::Bits { .. }))
        }
        _ => false,
    }
}

/// Whether what is read once may take part of a byte.
fn inside_a_byte(what: &What) -> bool {
    match what {
        What::Bits { width, .. } => width % 8 != 0,
        What::Switch(choice) => choice.cases.iter().any(|(_, what)| inside_a_byte(what)),
        _ => false,
    }
}

/// How many bit fields of a width it takes to come back to the same place
/// in a byte: 1, 2, 4 or 8.
fn round(width: usize) -> usize {
    8 >> width.trailing_zeros().min(3)
}

/// Bits taken after `width` more.
fn moved(taken: Num, width: usize) -> Num {
    known((taken + width as i64) & 7)
}

/// A number, worked out as far as its constants go.
fn known(value: Num) -> Num {
    let Num::Bin(op, a, b) = value else {
        return value;
    };
    match (known(*a), known(*b)) {
        (Num::Const(a), Num::Const(b)) => num(op.apply(a, b)),
        (a, b) => Num::Bin(op, Box::new(a), Box::new(b)),
    }
}

/// The number of a bit field `width` bits wide, from the bytes ahead:
/// `taken` bits of the first of them belong to the fields before it.
///
/// Taken from the highest bit down, the bytes are one number with the first
/// byte highest, and the field is its bits below those taken. Taken from
/// the lowest bit up, the first byte is lowest, and the field is its bits
/// above those taken.
///
/// A number of a plan has 64 bits, and a field that does not start a byte
/// may reach into a ninth byte: the first eight are then one number, and
/// the bits of the ninth are put beside those the field has of it.
fn bit_field(order: Order, taken: usize, width: usize) -> Num {
    let reach = taken + width;
    let bytes = reach.div_ceil(8);
    let all = (u64::MAX >> (64 - width)) as i64;
    let (place, down): (&dyn Fn(usize) -> usize, usize) = match order {
        Order::Big => (&|index| 8 * (bytes.min(8) - 1 - index), 8 * bytes - reach),
        Order::Little => (&|index| 8 * index, taken),
    };
    if bytes > 8 {
        // The bits of the field in the ninth byte, and the first eight
        // bytes without the bits taken before the field.
        let over = (reach - 64) as i64;
        let first = ahead_as_one(0, 8, place);
        return match order {
            // The bits taken before the field go out at the top.
            Order::Big => ((first << over) | (peek(8) >> (8 - over))) & all,
            // Brought down, the first eight bytes are filled from the top
            // with their highest bit.
            Order::Little => {
                let below = (u64::MAX >> taken) as i64;
                (((first >> taken as i64) & below) | (peek(8) << (64 - taken as i64))) & all
            }
        };
    }
    let word = ahead_as_one(0, bytes, place);
    let word = match down {
        0 => word,
        down => word >> down as i64,
    };
    word & all
}

/// `count` bytes ahead, from the one `first` places ahead, each shifted to
/// its place in one number.
fn ahead_as_one(first: usize, count: usize, place: &dyn Fn(usize) -> usize) -> Num {
    if count > 1 {
        let half = count / 2;
        let rest = ahead_as_one(first + half, count - half, place);
        return ahead_as_one(first, half, place) | rest;
    }
    match place(first) {
        0 => peek(first as u32),
        up => peek(first as u32) << up as i64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::Source;
    use crate::model::{Library, Type};

    /// A chain of types, each of which reads the next and then a bit. Each
    /// is gone through once, for those that read it and for those that ask
    /// again, though the first to be asked for is the last.
    #[test]
    fn where_a_type_ends_is_worked_out_once() {
        const TYPES: usize = 20;
        let next = |at: usize| What::User {
            path: vec![format!("t{at}")],
            args: Vec::new(),
        };
        let bit = || {
            Attr::new(What::Bits {
                width: 1,
                order: None,
            })
        };
        let types = (0..TYPES).map(|at| Type {
            id: format!("t{at}"),
            seq: match at + 1 {
                TYPES => vec![bit()],
                after => vec![Attr::new(next(after)), bit()],
            },
            ..Type::default()
        });
        let library = Library::alone(Type {
            id: "top".into(),
            types: types.collect(),
            ..Type::default()
        });
        let source = Source {
            library: &library,
            again: None,
        };
        let lowerer = Lowerer::new(source);
        let ends = |at: usize| {
            let ty = lowerer.find_type(0, &[format!("t{at}")]);
            lowerer.ends_at(ty.expect("defined"), Taken::NONE).known()
        };
        for _ in 0..2 {
            for at in (0..TYPES).rev() {
                assert_eq!(ends(at), Some((TYPES - at) % 8));
            }
        }
        assert_eq!(lowerer.bits.gone_through.get(), TYPES);
    }
}
