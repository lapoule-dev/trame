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

use crate::model::{Attr, Repeat, What};
use crate::plan::build::{
    ahead, also, at, case, check, end, fail, field, many, num, peek, set, skip, slot, switch,
    switch_or, times,
};
use crate::plan::{Num, Op};
use crate::prim::Order;

use super::arrays::Array;
use super::cases::as_it_stands;
use super::divisions::divides;
use super::fields::{nothing, sort};
use super::numbers::reads_here;
use super::paths::of_io;
use super::scope::{It, Scope};
use super::{Lowerer, Reading};

/// The member of `_io` that says how many bits of its last byte a structure
/// left taken. No description can write it.
pub(super) const TAKEN: &str = "bits taken of the last byte";

const NESTED: &str = "bits/in a choice inside another";

const INTO: &str = "bits/that go on in another structure";

const SHARED: &str = "bits/that end inside a byte of a shared stream";

const HALFWAY: &str = "bits/that end inside a byte before a repeated field that may read nothing";

const AGAIN: &str = "bits/element read again from a place that a value decides";

/// How many bits of a byte may be taken where a field starts or ends.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Taken {
    /// One bit for each count from 0 to 7, the lowest for 0.
    counts: u8,
    /// The order they are taken in: `None` when no byte is unfinished, or
    /// when it may be one or the other.
    order: Option<Order>,
}

impl Taken {
    /// At the start of a byte.
    pub(super) const NONE: Taken = Taken {
        counts: 1,
        order: None,
    };

    /// Whether a byte may be unfinished.
    pub(super) fn inside(self) -> bool {
        self.counts != 1
    }

    /// Whether it may be that no byte is unfinished.
    fn may_be_none(self) -> bool {
        self.counts & 1 == 1
    }

    /// The counts, the lowest first.
    fn each(self) -> impl Iterator<Item = usize> {
        (0..8).filter(move |count| self.counts >> count & 1 == 1)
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
    fn by_count(&mut self, mut each: Vec<(usize, Vec<Op>)>) -> Vec<Op> {
        if each.len() == 1 {
            return each.remove(0).1;
        }
        let of = |(count, ops)| case(count as i64, Op::Seq(ops));
        let cases: Vec<_> = each.into_iter().map(of).collect();
        vec![switch(slot(self.count_slot()), cases)]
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
    fn taken_after(&self, ty: usize, attr: &Attr, before: Taken) -> Taken {
        let read = match &attr.repeat {
            None => self.after_one(ty, attr, &attr.what, before),
            Some(repeat) => self.after_all(ty, attr, repeat, before),
        };
        match attr.cond {
            // What is not read changes nothing.
            Some(_) => read.or(before),
            None => read,
        }
    }

    /// Likewise after one element is read as this.
    fn after_one(&self, ty: usize, attr: &Attr, what: &What, before: Taken) -> Taken {
        match what {
            What::Bits { width, order } => {
                let order = order.unwrap_or_else(|| self.bit_order(ty));
                Taken::of(before.counts.rotate_left(u32::from(*width % 8)), order)
            }
            What::Switch(choice) => {
                // No case for the value: bytes when the field has a size,
                // and nothing is read otherwise.
                let none = match (choice.default(), &attr.extent) {
                    (Some(_), _) => None,
                    (None, Some(_)) => Some(Taken::NONE),
                    (None, None) => Some(before),
                };
                let cases = choice.cases.iter();
                let ends = cases.map(|(_, what)| self.after_one(ty, attr, what, before));
                ends.chain(none).reduce(Taken::or).unwrap_or(Taken::NONE)
            }
            // Whole bytes, and a structure, which ends with a whole byte or
            // is no match.
            _ => Taken::NONE,
        }
    }

    /// Likewise after all the elements of a repeated attribute.
    fn after_all(&self, ty: usize, attr: &Attr, repeat: &Repeat, before: Taken) -> Taken {
        let fixed = |count| self.constant(ty, count);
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

    /// Where each field of the sequence of a type stands in a byte.
    pub(super) fn stands(&self, ty: usize) -> Vec<Bits> {
        let seq = &self.nodes[ty].ty.seq;
        let mut taken = Taken::NONE;
        let fields = seq.iter().enumerate();
        let stand = |(index, attr): (usize, &Attr)| {
            let before = taken;
            let after = self.taken_after(ty, attr, before);
            let next = seq.get(index + 1);
            let followed = next.is_some_and(|next| !self.closes(ty, next));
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

    /// The bits that may be taken of its last byte where a type ends.
    fn ends_at(&self, ty: usize) -> Taken {
        let last = self.stands(ty).pop();
        last.map_or(Taken::NONE, |bits| bits.after)
    }

    /// Whether the sequence of a type may end inside a byte.
    pub(super) fn ends_inside_a_byte(&self, ty: usize) -> bool {
        self.ends_at(ty).inside()
    }

    /// Whether an attribute reads from a whole byte whatever happens: the
    /// field before it may then leave the plan after the byte it ends in.
    fn closes(&self, ty: usize, attr: &Attr) -> bool {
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
            What::User { path, .. } if attr.extent.is_none() => {
                let Some(callee) = self.find_type(ty, path) else {
                    return Start::Whole;
                };
                // What reads it is shown whole bytes, even to read none.
                if self.is_opaque(callee) {
                    return Start::Whole;
                }
                if inside.len() >= STARTS || inside.contains(&callee) {
                    return Start::Bits;
                }
                inside.push(callee);
                let seq = self.nodes[callee].ty.seq.iter();
                let starts = seq.map(|attr| self.starts(callee, attr, inside));
                // What reads nothing, or whole bytes, leaves it to the next.
                let mut said = starts.filter(|start| *start != Start::Maybe);
                let first = said.next().unwrap_or(Start::Maybe);
                inside.pop();
                first
            }
            What::Switch(choice) => {
                let mut all = match choice.default().is_some() || attr.extent.is_some() {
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

    /// Says where a field of the sequence stands, before it is written.
    /// Gives what must run before it.
    pub(super) fn stand(&mut self, scope: &mut Scope, attr: &Attr, bits: Bits) -> Vec<Op> {
        scope.bits = (bits.before.inside() || in_bits(&attr.what)).then_some(bits);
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

    /// Where a field stands that is read by itself, from a whole byte and
    /// with nothing after it: an instance, or an element read again.
    pub(super) fn alone(&self, ty: usize, attr: &Attr) -> Option<Bits> {
        in_bits(&attr.what).then(|| Bits {
            before: Taken::NONE,
            after: self.taken_after(ty, attr, Taken::NONE),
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
    pub(super) fn whole_again(&mut self, scope: &Scope, attr: &Attr) {
        if inside_a_byte(&attr.what) {
            self.refuse(scope, AGAIN);
        }
    }

    /// What comes before what is read from whole bytes: the byte that bit
    /// fields left unfinished is passed. A structure of the same stream
    /// that may start with bits would go on from that byte: it is no match
    /// then.
    pub(super) fn on_a_byte(&mut self, scope: &mut Scope, attr: &Attr, what: &What) -> Vec<Op> {
        let bits = match (what, scope.bits) {
            (What::Bits { .. } | What::Switch(_), _) | (_, None) => return Vec::new(),
            (_, Some(bits)) => bits,
        };
        if !bits.before.inside() {
            return Vec::new();
        }
        let count = scope.count(bits.before);
        let mut ops = Vec::new();
        if self.starts_as(scope.ty, attr, what, &mut Vec::new()) == Start::Whole {
            ops.push(skip(known(count.is_not(0))));
        } else {
            if !bits.before.may_be_none() {
                self.refuse(scope, INTO);
            }
            ops.push(check(count.is(0)));
        }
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
        // pass the byte: a plan cannot follow that from round to round.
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

    /// What a structure read from the stream of this one is asked, when it
    /// may end inside a byte: how many bits it left taken. Gives the slot
    /// that keeps the answer, which must be none.
    pub(super) fn left_by(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        callee: usize,
    ) -> Option<usize> {
        let left = self.ends_at(callee);
        if !left.inside() {
            return None;
        }
        // What follows in the sequence reads from a whole byte whatever
        // happens: the bits left are dropped there, as Kaitai drops them.
        // Nothing goes on after an instance either.
        let seq = &self.nodes[scope.ty].ty.seq;
        let once = scope.home.is_none() && attr.repeat.is_none();
        let next = seq.get(scope.read + 1).filter(|_| scope.reading.is_none());
        let dropped =
            scope.reading.is_some() || next.is_some_and(|next| self.closes(scope.ty, next));
        if once && dropped {
            return None;
        }
        // Whoever reads next from the same stream would go on from the
        // middle of that byte.
        if !left.may_be_none() {
            self.refuse(scope, SHARED);
            return None;
        }
        if scope.home.is_some() {
            return None;
        }
        let asked = (callee, of_io(None, TAKEN));
        let gives = self.gives.entry(callee).or_default();
        if !gives.contains(&asked.1) {
            gives.push(asked.1.clone());
            self.changed = true;
        }
        let of_field = self.asked.entry((scope.ty, scope.place())).or_default();
        if !of_field.contains(&asked) {
            of_field.push(asked.clone());
            self.changed = true;
        }
        Some(scope.member(scope.place(), &asked))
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
        let stands = self.stands(array.owner);
        let first = match stands.get(array.field) {
            Some(bits) => bits.before.known(),
            None => Some(0),
        };
        let Some(first) = first else {
            return self.bad(scope, AGAIN);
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
