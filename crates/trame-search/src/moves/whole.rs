//! The whole: the number that is the size of the stream that holds a
//! leaf, less a constant.
//!
//! A leaf of one, two or four bytes in every view, plain bytes or a
//! number, is the size of the stream that holds it, less a constant or
//! plus one when there is one: it becomes that number, which has to be
//! worth `_io.size - c`. The scorer gives its bytes for nothing: the
//! decoder knows the size. It is a claim.
//!
//! It holds in every view seen, and a relation needs something that
//! varies: a number that takes one value is the size of nothing. It leaves
//! a leaf that a field reads as it is.

use trame_core::expr::{BinOp, Expr};
use trame_core::prim::Prim;

use crate::moves::{Change, Draft, Move, Reached, Says, Seen, varies};
use crate::outline::Signed;
use crate::shape;
use crate::views::Is;

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    /// A number or bits that a move made is a leaf still for this one.
    fn takes(&self, _is: Is) -> bool {
        true
    }

    fn drafts(&self, seen: &Seen, _part: usize, _reached: &mut Reached) -> Vec<Draft> {
        whole(seen)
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
        words,
        change: Change::Fields(vec![number]),
        // The decoder knows the size of the stream: the number costs
        // nothing.
        after: 0.0,
        determines: seen.bits_of(width),
        claims: Some(Says::Always),
        signed: Signed::default(),
        shown: None,
    }]
}
