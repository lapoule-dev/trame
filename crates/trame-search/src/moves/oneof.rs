//! One of some values: a number, or bits, whose views take few values
//! (`valid/any-of`).
//!
//! Each view is then one of `K` values instead of one of all those of its
//! width: with `N` views the description determines `N * (width - log2 K)`
//! bits, and says the `K` values. So few is said by no number of its own.
//! Many values against the views are many to say for what they determine,
//! and the claim is withheld; and the more of them come once, the less the
//! next view is expected to be one of them ([`crate::claim`]).
//!
//! It is a claim: a file where the field is worth anything else is refused.
//! One value is a constant and not this. Never of plain bytes, nor of a
//! number with a sign: the scorer has no such code.
//!
//! A number that sizes something is left as it is: how many of the values
//! fit where it is depends on the bytes that follow it, and only the scorer
//! counts them.

use std::collections::BTreeMap;

use trame_core::model::{Attr, Library};
use trame_score::code::Whole;
use trame_score::description_bits;

use crate::moves::{Bound, Change, Draft, Move, Reached, Says, Seen, again, among_bits};
use crate::shape::{self, Parts};
use crate::views::Is;

/// The most values that a claim lists. [`Reached`] counts, as `listed`, the
/// fields that have more and would determine more than it takes to list
/// them.
pub const MAX_LISTED: usize = 64;

pub(crate) const LISTED: Bound = Bound {
    name: "max_listed",
    most: MAX_LISTED,
    reached: "listed",
};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    /// It takes the numbers and the bits that a move made, and no bytes.
    fn takes(&self, is: Is) -> bool {
        is != Is::Bytes
    }

    fn bounds(&self) -> &'static [Bound] {
        &[LISTED]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        one_of(seen, reached).into_iter().collect()
    }
}

/// The bits that a description takes to say that a field is this one and
/// not that one.
fn more(field: &Attr, than: &Attr) -> f64 {
    let bits = |field: &Attr| {
        let parts = Parts {
            seq: vec![shape::named("f0", field.clone())],
            types: Vec::new(),
        };
        description_bits(&Library::alone(shape::ty("null", parts)))
    };
    bits(field) - bits(than)
}

fn one_of(seen: &Seen, reached: &mut Reached) -> Option<Draft> {
    let (field, width) = again(seen.leaf)?;
    if seen.leaf.determined > 0.0 {
        return None;
    }
    let values = seen.leaf.values()?;
    // How many views have each value, the values in their order.
    let mut views: BTreeMap<u64, usize> = BTreeMap::new();
    for value in &values {
        *views.entry(*value).or_default() += 1;
    }
    let count = views.len();
    if count < 2 {
        return None;
    }
    let determines =
        (f64::from(width) - Whole::among_bits(width, count as u128)) * values.len() as f64;
    let listed: Vec<u64> = views.keys().copied().collect();
    let one_of = shape::one_of(field.clone(), &listed);
    if count > MAX_LISTED {
        if determines > more(&one_of, &field) {
            reached.at(&LISTED);
        }
        return None;
    }
    let once = views.values().filter(|views| **views == 1).count();
    let words: Vec<String> = listed.iter().map(u64::to_string).collect();
    Some(Draft {
        determines,
        claims: Some(Says::OneOf { once }),
        ..Draft::new(
            format!("one of {}", words.join(", ")),
            Change::Fields(vec![one_of]),
            among_bits(&values, width, count as u128),
        )
    })
}
