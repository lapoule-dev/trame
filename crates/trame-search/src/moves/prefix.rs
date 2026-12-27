//! The prefix: the longest run of bytes that every view of a leaf starts
//! with, as `contents`, and the rest.
//!
//! It is proposed only when two views at least show the same bytes: with
//! one view nothing says that its bytes are constant. Where the description
//! fixes the size of the leaf and the run is all of it, it is a constant
//! ([`crate::moves::constant`]) and no prefix. It is a claim: bytes
//! that are always the same. At an end of the file in every file seen, it
//! is a signature ([`crate::moves`]).

use crate::moves::{
    Bound, CONSTANT, Change, Draft, Move, Reached, Says, Seen, constant, hex, left_out, shared,
    starts, then_rest,
};
use crate::outline::Signed;
use crate::shape;

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn bounds(&self) -> &'static [Bound] {
        &[CONSTANT]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        prefix(seen, reached)
    }
}

/// The longest run of bytes that every view starts with, as a constant. At
/// the first byte of the file in every file seen, it is a signature. So it
/// is when it is the whole of a leaf that ends at the last byte of the
/// file in every file seen: the constant is then at that end, though it is
/// found as what the leaf starts with.
fn prefix(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let shared = shared(leaf, starts, reached);
    let is_prefix = shared > 0 && !constant::takes_whole(leaf, shared);
    let Some(first) = leaf.views.first().filter(|_| is_prefix) else {
        return Vec::new();
    };
    let constant = &first.bytes[..shared];
    let whole = leaf.views.iter().all(|view| view.bytes.len() == shared);
    let signed = Signed {
        start: seen.at_start(),
        end: whole && seen.at_end(),
    };
    let refused = left_out::of_run(seen, starts);
    vec![Draft {
        determines: seen.bits_of(shared),
        claims: Some(Says::AsSeen { refused }),
        signed,
        ..Draft::new(
            format!("starts with the {shared} bytes {}", hex(constant)),
            Change::Parts(then_rest(leaf, vec![shape::constant(constant)], shared)),
            seen.bits_without(&seen.counts(|bytes| &bytes[..shared])),
        )
    }]
}
