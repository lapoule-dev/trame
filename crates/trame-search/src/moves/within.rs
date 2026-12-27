//! Within a range: a number, or bits, whose views stay between two values
//! (`valid/min` and `valid/max`).
//!
//! The range is that of the views, from the least to the greatest: no other
//! is looked for. With `N` views of a width, the description determines
//! `N * (width - log2 (greatest - least + 1))` bits, and says the two.
//!
//! It is a claim, and the weakest of them: `N` views always have a least
//! and a greatest, whatever the field is. The next view is out of the range
//! with a chance of `2 / (N + 1)` ([`crate::claim`]), so that few files
//! make it a bad one. LearnPADS (2008), which scores descriptions by the
//! same two parts, gives such a range an infinite cost because it fits too
//! well what was seen: here it is the share of new files that stands
//! against it.
//!
//! Never of plain bytes, nor of a number with a sign, and not of a number
//! that sizes something, as for one of some values
//! ([`crate::moves::oneof`]).

use trame_score::code::Whole;

use crate::moves::{Change, Draft, Move, Reached, Says, Seen, again, among_bits, left_out};
use crate::shape;
use crate::views::Is;

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    /// It takes the numbers and the bits that a move made, and no bytes.
    fn takes(&self, is: Is) -> bool {
        is != Is::Bytes
    }

    fn drafts(&self, seen: &Seen, _part: usize, _reached: &mut Reached) -> Vec<Draft> {
        within(seen).into_iter().collect()
    }
}

fn within(seen: &Seen) -> Option<Draft> {
    let (field, width) = again(seen.leaf)?;
    if seen.leaf.determined > 0.0 {
        return None;
    }
    let values = seen.leaf.values()?;
    let (least, most) = (*values.iter().min()?, *values.iter().max()?);
    if least == most {
        return None;
    }
    let count = u128::from(most - least) + 1;
    let refused = left_out::of_bounds(seen, &values);
    Some(Draft {
        determines: (f64::from(width) - Whole::among_bits(width, count)) * values.len() as f64,
        claims: Some(Says::AsSeen { refused }),
        ..Draft::new(
            format!("within {least} to {most}"),
            Change::Fields(vec![shape::within(field, least, most)]),
            among_bits(&values, width, count),
        )
    })
}
