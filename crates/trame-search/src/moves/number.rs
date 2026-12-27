//! The number: a leaf of one, two or four bytes in every view, as a `u1`,
//! a `u2` or a `u4`.
//!
//! On a leaf whose size the description does not fix, it is a claim: it
//! claims the width. Every view of the leaf had as many bytes as the
//! number, and nothing in the description says so: a file where the leaf
//! has fewer is refused. A number put on bytes of a fixed size claims
//! nothing: it reads the same bytes.

use trame_core::prim::Prim;
use trame_score::code::Whole;

use crate::moves::{Change, Draft, Kind, Move, Reached, Seen, keeps};
use crate::outline::Signed;
use crate::shape::{self, Parts, Reach};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn drafts(&self, seen: &Seen, _part: usize, _reached: &mut Reached) -> Vec<Draft> {
        number(seen)
    }
}

/// The number that a leaf of one, two or four bytes in every view is: of
/// the two orders, the one that costs less, and the first byte highest when
/// they cost the same. On a field that is there when there is room for it,
/// the number is there when there is room too. On a leaf whose size the
/// description does not fix, it is a claim: it claims the width.
fn number(seen: &Seen) -> Vec<Draft> {
    let leaf = seen.leaf;
    let width = leaf.views.first().map_or(0, |view| view.bytes.len());
    let names: &[&str] = match width {
        1 => &["u1"],
        2 => &["u2be", "u2le"],
        4 => &["u4be", "u4le"],
        _ => return Vec::new(),
    };
    if leaf.views.iter().any(|view| view.bytes.len() != width) {
        return Vec::new();
    }
    let cost = |prim: Prim| {
        let mut coder = Whole::new(8 * width as u32);
        let values = leaf.views.iter().filter_map(|view| prim.read(view.bytes));
        (prim, values.map(|value| coder.take(value)).sum::<f64>())
    };
    let costs = names
        .iter()
        .filter_map(|name| Prim::from_name(name))
        .map(cost);
    let least = costs.reduce(|best, one| match one.1 < best.1 {
        true => one,
        false => best,
    });
    let draft = |(prim, after): (Prim, f64)| Draft {
        words: format!("a number, {}", prim.name()),
        change: Change::Parts(Parts {
            seq: vec![keeps(leaf, shape::number(prim), width as u64)],
            types: Vec::new(),
        }),
        after,
        determines: 0.0,
        // Nothing but the views says that the leaf has so many bytes, when
        // the description does not fix its size: the number claims it.
        claims: (!matches!(leaf.reach, Reach::Fixed(_))).then_some(Kind::Number),
        signed: Signed::default(),
        shown: None,
    };
    least.map(draft).into_iter().collect()
}
