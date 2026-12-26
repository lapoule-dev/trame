//! The moves that depend on what is around a leaf: the stream that holds
//! it, and the fields of bits next to it.
//!
//! - **whole**: a leaf of one, two or four bytes in every view, plain bytes
//!   or a number, is the size of the stream that holds it, less a constant
//!   or plus one when there is one: it becomes that number, which has to
//!   be worth `_io.size - c`. The scorer gives its bytes for nothing: the
//!   decoder knows the size. It is a claim.
//! - **bits**: a leaf of one byte or two, plain bytes or a number, becomes
//!   two fields of bits, cut where the two cost least, when they cost less
//!   than the leaf does now. A field of bits may be cut again,
//!   [`MAX_BITS_ROW`] fields in a row at most. It claims nothing, but on a
//!   field that is there when there is room for it: the first field of
//!   bits keeps that condition and the second cannot, so the two claim
//!   that the field is there.
//!
//! Each holds in every view seen, and a relation needs something that
//! varies: a number that takes one value is the size of nothing. Nothing
//! here knows a format: a move looks at the fields that the moves before
//! it made, whatever they are.

use trame_core::expr::{BinOp, Expr};
use trame_core::prim::Prim;
use trame_score::code::Whole;

use crate::moves::{Change, Draft, Kind, Reached, Seen};
use crate::shape::{self, Reach};
use crate::views::Is;

/// The most fields of bits in a row: one that is in a row of as many is
/// not cut again ([`Reached::bits`]).
pub const MAX_BITS_ROW: usize = 8;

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
/// constant: on a leaf of one, two or four bytes in every view.
pub(crate) fn whole(seen: &Seen) -> Vec<Draft> {
    let leaf = seen.leaf;
    let width = leaf.views.first().map_or(0, |view| view.bytes.len());
    let same = leaf.views.iter().all(|view| view.bytes.len() == width);
    let prims: Vec<Prim> = match leaf.context.is {
        Is::Bytes if same => prims(width)
            .iter()
            .filter_map(|name| Prim::from_name(name))
            .collect(),
        Is::Number(prim) if prims(width).contains(&prim.name()) => vec![prim],
        _ => Vec::new(),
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
        shown: None,
    }]
}

/// Two fields of bits in the place of a leaf of one byte or two, or of a
/// field of bits: cut where the two cost least, when that is less than the
/// leaf costs now.
pub(crate) fn bits(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let width = leaf.views.first().map_or(0, |view| view.bytes.len());
    let same = leaf.views.iter().all(|view| view.bytes.len() == width);
    let small = same && matches!(width, 1 | 2);
    let (is, all) = match leaf.context.is {
        Is::Bytes if small && matches!(leaf.reach, Reach::Fixed(_)) => {
            (Is::Bytes, 8 * width as u32)
        }
        Is::Number(_) if small => (Is::Bytes, 8 * width as u32),
        Is::Bits { width, .. } if width >= 2 => (leaf.context.is, u32::from(width)),
        _ => return Vec::new(),
    };
    // A field that an expression names keeps its place.
    if leaf.context.named {
        return Vec::new();
    }
    if leaf.context.row >= MAX_BITS_ROW {
        reached.bits += 1;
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
        shown: None,
    }]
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
        assert_eq!(reached.bits, 0);
        leaf.context.row = MAX_BITS_ROW;
        assert_eq!(cut(&leaf, &mut reached), [""; 0]);
        assert_eq!(reached.bits, 1);
    }
}
