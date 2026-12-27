//! The moves that depend on what is around a leaf: the stream that holds
//! it, and the fields that are read before it in its sequence.
//!
//! - **whole**: a leaf of one, two or four bytes in every view, plain bytes
//!   or a number, is the size of the stream that holds it, less a constant
//!   or plus one when there is one: it becomes that number, which has to
//!   be worth `_io.size - c`. The scorer gives its bytes for nothing: the
//!   decoder knows the size. It is a claim.
//! - **bits**: a leaf of one byte or two, plain bytes or a number, becomes
//!   two fields of bits, cut where the two cost least, when they cost less
//!   than the leaf does now. A field of bits may be cut again. Whatever
//!   is cut, the fields of bits that are next to each other are
//!   [`MAX_BITS_ROW`] in a row at most. It claims nothing, but on a
//!   field that is there when there is room for it: the first field of
//!   bits keeps that condition and the second cannot, so the two claim
//!   that the field is there.
//! - **sized**: the first `a * N + b` bytes of a leaf of plain bytes are a
//!   leaf of their own, where `N` is a field read before it in its
//!   sequence, `a` one of [`TIMES`], and `b` nothing, or less the bytes
//!   from the start of `N` to the leaf, or less the bytes from the start of
//!   the sequence to the leaf, when the views all have as many. It is a
//!   claim: a file where the leaf is shorter than that is refused.
//! - **switch**: a leaf of plain bytes is read by the value of a field `T`
//!   read before it in its sequence: the bytes of one value are a type of
//!   their own, those of the others stay plain bytes, and [`case`] adds
//!   other values one at a time. A variant leaves the first bytes of the
//!   leaf out, as a leaf of their own. `T` is not the tag of a record
//!   whose body the leaf is: [`case`] reads the body by its tag, and the
//!   description would be the same. It claims nothing, but when `T` is
//!   there only when there is room for it: the leaf cannot be read by a
//!   field that is absent, so it claims that `T` is there.
//!
//! `whole` and `bits` put fields in the place of a leaf: they leave a leaf
//! that a field reads as it is, as `sized` and `switch` do.
//!
//! Each holds in every view seen, and a relation needs something that
//! varies: a number that takes one value is the size of nothing, and tells
//! no bytes apart. Nothing here knows a format: a move looks at the fields
//! that the moves before it made, whatever they are.
//!
//! [`case`]: crate::moves::case

use std::collections::{BTreeMap, BTreeSet};

use trame_core::expr::{BinOp, Expr};
use trame_core::prim::Prim;
use trame_score::code::Whole;

use crate::moves::{
    Bound, CASES_AT_ONCE, Change, Draft, Kind, MAX_CUT, Reached, Seen, VALUES, is_body,
};
use crate::outline::Signed;
use crate::shape::{self, Reach};
use crate::views::{Before, Counts, Is, View};

/// The most fields of bits in a row: a field is not cut where the row
/// that its two fields would be in has more. [`Reached`] counts, as
/// `bits`, the fields that were not cut for that.
pub const MAX_BITS_ROW: usize = 8;

pub(crate) const ROW: Bound = Bound {
    name: "max_bits_row",
    most: MAX_BITS_ROW,
    reached: "bits",
};

/// What a number may be multiplied by to be a size.
pub const TIMES: [u64; 4] = [1, 2, 4, 8];

/// How many sizes of a part of one leaf are proposed at one time: those
/// that cost least. [`Reached`] counts, as `sized`, the leaves that more
/// sizes held for.
pub const SIZED_AT_ONCE: usize = 4;

pub(crate) const SIZED: Bound = Bound {
    name: "sized_at_once",
    most: SIZED_AT_ONCE,
    reached: "sized",
};

/// How many fields a leaf is proposed to be read by at one time: those
/// that gain most. [`Reached`] counts, as `switched`, the leaves that
/// more fields could be read by.
pub const SWITCHES_AT_ONCE: usize = 3;

pub(crate) const SWITCHED: Bound = Bound {
    name: "switches_at_once",
    most: SWITCHES_AT_ONCE,
    reached: "switched",
};

/// What numbers cost the coder of numbers of the scorer, one after the
/// other, when each is read from so many bits.
pub(crate) fn whole_bits(values: impl Iterator<Item = u64>, width: u32) -> f64 {
    let mut coder = Whole::new(width);
    values.map(|value| coder.take(value)).sum()
}

/// Whether numbers take two values at least.
fn varies(values: &[u64]) -> bool {
    values
        .first()
        .is_some_and(|first| values.iter().any(|value| value != first))
}

/// The numbers that plain bytes of so many may be, by their names.
fn prims(width: usize) -> &'static [&'static str] {
    match width {
        1 => &["u1"],
        2 => &["u2be", "u2le"],
        4 => &["u4be", "u4le"],
        _ => &[],
    }
}

/// The number that says how many bytes the stream of the leaf has, less a
/// constant: on a leaf of one, two or four bytes in every view. Not on a
/// leaf that a field reads: what no case takes is not one field that a
/// number can take the place of.
pub(crate) fn whole(seen: &Seen) -> Vec<Draft> {
    let leaf = seen.leaf;
    if leaf.cases > 0 {
        return Vec::new();
    }
    let width = leaf.views.first().map_or(0, |view| view.bytes.len());
    let same = leaf.views.iter().all(|view| view.bytes.len() == width);
    let prims: Vec<Prim> = match leaf.context.is {
        Is::Bytes if same => prims(width)
            .iter()
            .filter_map(|name| Prim::from_name(name))
            .collect(),
        Is::Number(prim) if prims(width).contains(&prim.name()) => vec![prim],
        Is::Bytes | Is::Number(_) | Is::Bits { .. } => Vec::new(),
    };
    let streams = &leaf.context.streams;
    let less = |prim: &Prim| {
        let values: Option<Vec<u64>> = leaf
            .views
            .iter()
            .map(|view| prim.read(view.bytes))
            .collect();
        let values = values.filter(|values| varies(values) && values.len() == streams.len())?;
        // What the stream has more than the number says, the same in
        // every view: less than nothing when the number says more.
        let more = |(value, stream): (&u64, &(usize, usize))| stream.1 as i128 - i128::from(*value);
        let mut all = values.iter().zip(streams).map(more);
        let first = all.next()?;
        all.all(|one| one == first).then_some((*prim, first))
    };
    let Some((prim, less)) = prims.iter().find_map(less) else {
        return Vec::new();
    };
    let name = prim.name();
    let (words, equal) = match less {
        0 => (format!("the size of its stream, {name}"), shape::size()),
        less => {
            let (op, sign) = match less > 0 {
                true => (BinOp::Sub, "less"),
                false => (BinOp::Add, "plus"),
            };
            let apart = less.abs();
            let equal = Expr::Binary(op, Box::new(shape::size()), Box::new(Expr::Int(apart)));
            (
                format!("the size of its stream {sign} {apart}, {name}"),
                equal,
            )
        }
    };
    let number = shape::given(shape::number(prim), equal);
    vec![Draft {
        kind: Kind::Whole,
        words,
        change: Change::Fields(vec![number]),
        // The decoder knows the size of the stream: the number costs
        // nothing.
        after: 0.0,
        claims: Some(Kind::Whole),
        signed: Signed::default(),
        shown: None,
    }]
}

/// Two fields of bits in the place of a leaf of one byte or two, or of a
/// field of bits: cut where the two cost least, when that is less than the
/// leaf costs now. Not on a leaf that a field reads, as for [`whole`].
pub(crate) fn bits(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    if leaf.cases > 0 {
        return Vec::new();
    }
    let width = leaf.views.first().map_or(0, |view| view.bytes.len());
    let same = leaf.views.iter().all(|view| view.bytes.len() == width);
    let small = same && matches!(width, 1 | 2);
    let (is, all) = match leaf.context.is {
        Is::Bytes if small && matches!(leaf.reach, Reach::Fixed(_)) => {
            (Is::Bytes, 8 * width as u32)
        }
        Is::Number(_) if small => (Is::Bytes, 8 * width as u32),
        Is::Bits { width, .. } if width >= 2 => (leaf.context.is, u32::from(width)),
        Is::Bytes | Is::Number(_) | Is::Bits { .. } => return Vec::new(),
    };
    // A field that an expression names keeps its place.
    if leaf.context.named {
        return Vec::new();
    }
    // The row once it is cut: one field more where it is one of bits
    // already, two where it is bytes or a number, next to a row.
    let more = match leaf.context.is {
        Is::Bits { .. } => 1,
        Is::Bytes | Is::Number(_) => 2,
    };
    if leaf.context.row + more > MAX_BITS_ROW {
        reached.at(&ROW);
        return Vec::new();
    }
    let values: Option<Vec<u64>> = leaf.views.iter().map(|view| is.value(view.bytes)).collect();
    let Some(values) = values else {
        return Vec::new();
    };
    let cost = |first: u32| {
        let low = all - first;
        let highs = values.iter().map(|value| value >> low);
        let lows = values.iter().map(|value| value & ((1u64 << low) - 1));
        (whole_bits(highs, first) + whole_bits(lows, low), first)
    };
    let least = (1..all)
        .map(cost)
        .min_by(|one, other| one.0.total_cmp(&other.0));
    let Some((after, first)) = least.filter(|(after, _)| *after < seen.now()) else {
        return Vec::new();
    };
    // The first keeps the condition of the field. The second has none:
    // the writer could not make again bits that are there when there is
    // room for their byte, which the first took. So where the field is
    // there when there is room, the two claim that it is there.
    let fields = vec![shape::bits(first as u8), shape::bits((all - first) as u8)];
    let plain = !matches!(leaf.context.is, Is::Bits { .. });
    vec![Draft {
        kind: Kind::Bits,
        words: format!("{first} bits and {} bits", all - first),
        change: Change::Fields(fields),
        after,
        claims: (plain && leaf.room).then_some(Kind::Bits),
        signed: Signed::default(),
        shown: None,
    }]
}

/// A field before a leaf read as a number: its name, what makes it a
/// number when it is plain bytes, and what it is worth in each view.
struct Number<'a> {
    before: &'a Before,
    /// The number that it becomes, when it is plain bytes.
    made: Option<Prim>,
    values: Vec<u64>,
    /// What it costs more as that number than as plain bytes, in the views
    /// of the leaf: less than nothing when the number costs less.
    more: f64,
}

/// The numbers that a field before a leaf may be read as: itself, or for
/// plain bytes a number of each order. None when it is not read in every
/// view, takes one value only, or is one bit.
fn numbers(before: &Before, orders: bool) -> Vec<Number<'_>> {
    let values: Option<Vec<u64>> = before.at.iter().map(|at| at.map(|at| at.0)).collect();
    let Some(values) = values.filter(|values| varies(values)) else {
        return Vec::new();
    };
    let swapped = || {
        values
            .iter()
            .map(|value| (value & 0xff) << 8 | value >> 8)
            .collect()
    };
    // Its bytes, as the coder of bytes counts them now.
    let mut counts = Counts::default();
    for value in &values {
        let bytes = value.to_be_bytes();
        counts.add_bytes(&bytes[bytes.len() - before.bytes.min(bytes.len())..]);
    }
    let made = |name: &str, values: Vec<u64>| Number {
        before,
        made: Prim::from_name(name),
        more: whole_bits(values.iter().copied(), 8 * before.bytes as u32) - counts.bits(),
        values,
    };
    match (before.is, before.bytes) {
        (Is::Bytes, 1) => vec![made("u1", values)],
        (Is::Bytes, 2) if orders => vec![made("u2le", swapped()), made("u2be", values)],
        (Is::Bytes, 2) => vec![made("u2be", values)],
        (Is::Bytes, _) => Vec::new(),
        // One bit is true or false, and no number: nothing is so many
        // times it, and no case is one of its values.
        (Is::Bits { width: 1, .. }, _) => Vec::new(),
        (Is::Number(_) | Is::Bits { .. }, _) => vec![Number {
            before,
            made: None,
            values,
            more: 0.0,
        }],
    }
}

impl Number<'_> {
    /// What the move does to the field, in words, and for the description.
    fn told(&self) -> String {
        match self.made {
            Some(prim) => format!(", {} being a number, {}", self.before.name, prim.name()),
            None => String::new(),
        }
    }

    fn change(&self) -> Option<(usize, Prim)> {
        self.made.map(|prim| (self.before.attr, prim))
    }
}

/// How many bytes of each value the first bytes of each view have: so many
/// in each.
fn firsts(seen: &Seen, lens: &[usize]) -> Counts {
    let mut counts = Counts::default();
    for (view, len) in seen.leaf.views.iter().zip(lens) {
        counts.add(&seen.sums.counts(view, 0, *len));
    }
    counts
}

/// The first `a * N + b` bytes of the leaf, as a leaf of their own: the
/// sizes that cost least, [`SIZED_AT_ONCE`] at most.
pub(crate) fn sized(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let plain = leaf.context.is == Is::Bytes && leaf.cases == 0 && !leaf.room;
    if !plain {
        return Vec::new();
    }
    // The bytes from a place to the start of the leaf, when the views all
    // have as many.
    let apart = |from: &dyn Fn(usize) -> Option<usize>| {
        let far = |(at, view): (usize, &View)| view.start.checked_sub(from(at)?);
        let mut all = leaf.views.iter().enumerate().map(far);
        let first = all.next()??;
        all.all(|one| one == Some(first)).then_some(first as u64)
    };
    let seqs = &leaf.context.seqs;
    let from_seq = apart(&|at| seqs.get(at).copied());
    let mut drafts = Vec::new();
    for before in &leaf.context.before {
        let from_field = apart(&|at| before.at.get(at).copied().flatten().map(|at| at.1));
        let mut less = vec![Some(0), from_field, from_seq];
        less.dedup();
        for number in numbers(before, true) {
            for (times, less) in TIMES
                .iter()
                .flat_map(|times| less.iter().flatten().map(move |less| (*times, *less)))
            {
                let part = |(value, view): (&u64, &View)| {
                    let part = value.checked_mul(times)?.checked_sub(less)?;
                    usize::try_from(part)
                        .ok()
                        .filter(|part| *part <= view.bytes.len())
                };
                let lens: Option<Vec<usize>> =
                    number.values.iter().zip(&leaf.views).map(part).collect();
                let Some(lens) = lens.filter(|lens| lens.len() == leaf.views.len()) else {
                    continue;
                };
                // The part leaves something in one view at least: a part
                // that is the whole leaf in every view tells its bytes no
                // better. It is something in one view, as the number
                // takes two values.
                let left = lens
                    .iter()
                    .zip(&leaf.views)
                    .any(|(len, view)| *len < view.bytes.len());
                if !left {
                    continue;
                }
                let counts = firsts(seen, &lens);
                let name = Expr::Name(before.name.clone());
                let size = match times {
                    1 => name,
                    times => Expr::Binary(
                        BinOp::Mul,
                        Box::new(Expr::Int(i128::from(times))),
                        Box::new(name),
                    ),
                };
                let size = shape::less(size, less);
                drafts.push(Draft {
                    kind: Kind::Sized,
                    words: format!(
                        "its first {} bytes apart{}",
                        crate::outline::told(&size),
                        number.told()
                    ),
                    change: Change::Sized {
                        size,
                        number: number.change(),
                    },
                    after: counts.bits() + seen.bits_without(&counts) + number.more,
                    claims: Some(Kind::Sized),
                    signed: Signed::default(),
                    shown: None,
                });
            }
        }
    }
    drafts.sort_by(|one, other| {
        one.after
            .total_cmp(&other.after)
            .then_with(|| one.words.cmp(&other.words))
    });
    if drafts.len() > SIZED_AT_ONCE {
        reached.at(&SIZED);
        drafts.truncate(SIZED_AT_ONCE);
    }
    drafts
}

/// The leaf read by the value of a field before it: the bytes of the value
/// that gains most are a type of their own. The fields that gain most,
/// [`SWITCHES_AT_ONCE`] at most, each with the first bytes of the leaf left
/// out when that costs less. The tag of a record is not one of them for
/// the body of the record: that is a case ([`crate::moves::case`]). A
/// field is tried with the [`CASES_AT_ONCE`] of its values that hold the
/// most bytes, and no others.
pub(crate) fn switch(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let plain = leaf.context.is == Is::Bytes && leaf.cases == 0 && !leaf.room;
    if !plain {
        return Vec::new();
    }
    // The first bytes that may be left out: none of a leaf whose size is
    // worked out, and fewer than the shortest view has.
    let shortest = leaf
        .views
        .iter()
        .map(|view| view.bytes.len())
        .min()
        .unwrap_or(0);
    let most = match leaf.reach {
        Reach::Worked(_) => 0,
        Reach::Fixed(_) | Reach::ToEnd => MAX_CUT.min(shortest.saturating_sub(1)),
    };
    // What the leaf costs when the bytes of one value are told apart, the
    // first `skip` bytes of each view being left out: the value that costs
    // least, among those that hold the most bytes.
    let cost = |number: &Number, skip: usize| {
        let mut held = BTreeMap::<u64, usize>::new();
        for (value, view) in number.values.iter().zip(&leaf.views) {
            *held.entry(*value).or_default() += view.bytes.len() - skip;
        }
        let mut most: Vec<(u64, usize)> = held.into_iter().collect();
        most.sort_by_key(|(value, bytes)| (std::cmp::Reverse(*bytes), *value));
        most.truncate(CASES_AT_ONCE);
        let head = firsts(seen, &vec![skip; leaf.views.len()]);
        let mut rest = seen.all.clone();
        rest.less(&head);
        let of = |value: u64| {
            let mut counts = Counts::default();
            for (_, view) in number
                .values
                .iter()
                .zip(&leaf.views)
                .filter(|(one, _)| **one == value)
            {
                counts.add(&seen.sums.counts(view, skip, view.bytes.len()));
            }
            let mut others = rest.clone();
            others.less(&counts);
            let all = head.bits() + counts.bits() + others.bits();
            (all + number.more, value)
        };
        let costs = most.iter().map(|(value, _)| of(*value));
        costs.min_by(|one, other| one.0.total_cmp(&other.0))
    };
    let body = is_body(leaf);
    let mut fields = Vec::new();
    for before in &leaf.context.before {
        if body && before.name == shape::TAG {
            continue;
        }
        for number in numbers(before, false) {
            let values: BTreeSet<u64> = number.values.iter().copied().collect();
            if values.len() > CASES_AT_ONCE {
                reached.at(&VALUES);
            }
            if let Some((after, value)) = cost(&number, 0) {
                fields.push((after, value, number));
            }
        }
    }
    fields.sort_by(|one, other| {
        one.0
            .total_cmp(&other.0)
            .then_with(|| one.2.before.attr.cmp(&other.2.before.attr))
    });
    if fields.len() > SWITCHES_AT_ONCE {
        reached.at(&SWITCHED);
        fields.truncate(SWITCHES_AT_ONCE);
    }
    let draft = |(after, value, number): (f64, u64, Number)| {
        let skipped = (1..=most).filter_map(|skip| Some((cost(&number, skip)?, skip)));
        let best = skipped.min_by(|one, other| one.0.0.total_cmp(&other.0.0));
        let (after, value, skip) = match best {
            Some(((less, value), skip)) if less < after => (less, value, skip),
            _ => (after, value, 0),
        };
        let name = &number.before.name;
        let but = match skip {
            0 => String::new(),
            skip => format!(", but its first {skip} bytes"),
        };
        Draft {
            kind: Kind::Switch,
            words: format!(
                "read by {name}, the bytes of {value:#x} apart{but}{}",
                number.told()
            ),
            change: Change::Switch {
                on: name.clone(),
                value,
                skip,
                number: number.change(),
            },
            after,
            // A field that is there when there is room has to be there
            // for the leaf to be read by it: a file where it is absent is
            // refused.
            claims: number.before.room.then_some(Kind::Switch),
            signed: Signed::default(),
            shown: None,
        }
    };
    fields.into_iter().map(draft).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Place;
    use crate::views::{Context, Leaf, Sums, View};

    #[test]
    fn bits_in_a_row_of_as_many_as_the_bound_are_not_cut_again() {
        // Four bits of two fields of two values each, in the high half of
        // one byte, seen sixty times.
        let high = |at: u8| [0b01u8, 0b11][usize::from(at % 2)];
        let low = |at: u8| [0b01u8, 0b10][usize::from(at / 2 % 2)];
        let files: Vec<[u8; 1]> = (0..60).map(|at| [(high(at) << 2 | low(at)) << 4]).collect();
        let slices: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        let sums = Sums::of(&slices);
        let views = slices.iter().enumerate().map(|(file, bytes)| View {
            file,
            start: 0,
            bytes,
            tag: None,
        });
        let mut leaf = Leaf {
            path: "null/f0".into(),
            place: Place {
                types: Vec::new(),
                attr: 0,
            },
            reach: Reach::Fixed(0),
            room: false,
            tag: None,
            cases: 0,
            context: Context {
                is: Is::Bits { taken: 0, width: 4 },
                row: MAX_BITS_ROW - 1,
                ..Context::default()
            },
            views: views.collect(),
        };
        let mut reached = Reached::default();
        let cut = |leaf: &Leaf, reached: &mut Reached| {
            let drafts = bits(&Seen::new(leaf, &sums), reached);
            let words = drafts.into_iter().map(|draft| draft.words);
            words.collect::<Vec<String>>()
        };
        assert_eq!(cut(&leaf, &mut reached).len(), 1);
        assert_eq!(reached.of("bits"), 0);
        leaf.context.row = MAX_BITS_ROW;
        assert_eq!(cut(&leaf, &mut reached), [""; 0]);
        assert_eq!(reached.of("bits"), 1);
    }
}
