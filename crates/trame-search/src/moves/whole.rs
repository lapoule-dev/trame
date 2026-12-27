//! The whole: the number that is the size of the stream that holds a
//! leaf, less a constant.
//!
//! A leaf of one, two or four bytes in every view, plain bytes or a
//! number, is the size of the stream that holds it, less a constant or
//! plus one when there is one: it becomes that number, which has to be
//! worth `_io.size - c`. The scorer gives its bytes for nothing: the
//! decoder knows the size. It is a claim.
//!
//! Such a number is also looked for ahead, near the start of a leaf that
//! goes to the end of its stream: after no byte or after as many as a cut
//! takes at most ([`MAX_CUT`]). The bytes before it, the number and the rest
//! take the place of the leaf in one move. A cut alone would have to gain
//! something for the number to be found after it, and a size that takes any
//! value gains nothing until it is known to be one.
//!
//! It holds in every view seen, and a relation needs something that
//! varies: a number that takes one value is the size of nothing. It leaves
//! a leaf that a field reads as it is.

use trame_core::expr::{BinOp, Expr};
use trame_core::model::Attr;
use trame_core::prim::Prim;

use crate::moves::{Change, Draft, MAX_CUT, Move, Reached, Says, Seen, then_rest, varies};
use crate::shape::{self, Reach};
use crate::views::{Counts, Is};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    /// A number or bits that a move made is a leaf still for this one.
    fn takes(&self, _is: Is) -> bool {
        true
    }

    fn drafts(&self, seen: &Seen, _part: usize, _reached: &mut Reached) -> Vec<Draft> {
        let mut drafts = whole(seen);
        drafts.extend(ahead(seen));
        drafts
    }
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
fn whole(seen: &Seen) -> Vec<Draft> {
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
    let Some((prim, less)) = of_the_size(seen, 0, &prims) else {
        return Vec::new();
    };
    let (words, number) = told(prim, less);
    // The decoder knows the size of the stream: the number costs nothing.
    vec![Draft {
        determines: seen.bits_of(width),
        claims: Some(Says::Always),
        ..Draft::new(words, Change::Fields(vec![number]), 0.0)
    }]
}

/// The first of these numbers that is, read after `from` bytes of every
/// view, the size of the stream that holds it less the same in each, and
/// how much less: less than nothing when the number says more.
fn of_the_size(seen: &Seen, from: usize, prims: &[Prim]) -> Option<(Prim, i128)> {
    let leaf = seen.leaf;
    let streams = &leaf.context.streams;
    let less = |prim: &Prim| {
        let read = |bytes: &[u8]| prim.read(bytes.get(from..from + prim.size())?);
        let values: Option<Vec<u64>> = leaf.views.iter().map(|view| read(view.bytes)).collect();
        let values = values.filter(|values| varies(values) && values.len() == streams.len())?;
        let more = |(value, stream): (&u64, &(usize, usize))| stream.1 as i128 - i128::from(*value);
        let mut all = values.iter().zip(streams).map(more);
        let first = all.next()?;
        all.all(|one| one == first).then_some((*prim, first))
    };
    prims.iter().find_map(less)
}

/// The number that has to be the size of its stream, less so much: in
/// words, and as a field.
fn told(prim: Prim, less: i128) -> (String, Attr) {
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
    (words, shape::given(shape::number(prim), equal))
}

/// The numbers that say how many bytes the stream has, near the start of a
/// leaf of plain bytes that goes to its end, each with the bytes before it
/// and the rest.
fn ahead(seen: &Seen) -> Vec<Draft> {
    let leaf = seen.leaf;
    let plain = leaf.context.is == Is::Bytes && leaf.cases == 0 && !leaf.room;
    if !plain || leaf.reach != Reach::ToEnd {
        return Vec::new();
    }
    let mut drafts = Vec::new();
    for from in 0..=MAX_CUT {
        for width in [1, 2, 4] {
            // Without more in one view, the leaf is the number, or a cut
            // away from it.
            if !leaf
                .views
                .iter()
                .any(|view| view.bytes.len() > from + width)
            {
                continue;
            }
            let prims = prims(width).iter().filter_map(|name| Prim::from_name(name));
            let Some((prim, less)) = of_the_size(seen, from, &prims.collect::<Vec<Prim>>()) else {
                continue;
            };
            let (words, number) = told(prim, less);
            let (mut before, mut read) = (Counts::default(), Counts::default());
            for view in &leaf.views {
                before.add_bytes(&view.bytes[..from]);
                read.add_bytes(&view.bytes[..from + width]);
            }
            let apart = (from > 0).then(|| shape::bytes(from as u64));
            let words = match from {
                0 => format!("starts with {words}"),
                from => format!("after {from} bytes, {words}"),
            };
            let seq = apart.into_iter().chain([number]).collect();
            drafts.push(Draft {
                determines: seen.bits_of(width),
                claims: Some(Says::Always),
                at: usize::from(from > 0),
                ..Draft::new(
                    words,
                    Change::Parts(then_rest(leaf, seq, from + width)),
                    before.bits() + seen.bits_without(&read),
                )
            });
        }
    }
    drafts
}
