//! The suffix: what comes before, and the longest run of bytes that every
//! view of a leaf ends with, as `contents`.
//!
//! On a leaf that goes to the end of its stream, and only when two views
//! at least show the same bytes. It is a claim: bytes that are always the
//! same. At the last byte of the file in every file seen, it is a
//! signature ([`crate::moves`]).

use crate::moves::{
    Bound, CONSTANT, Change, Draft, Move, Reached, Says, Seen, all_but, ends, hex, left_out, shared,
};
use crate::outline::Signed;
use crate::shape::{self, Parts, Reach};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn bounds(&self) -> &'static [Bound] {
        &[CONSTANT]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        suffix(seen, reached)
    }
}

/// The longest run of bytes that every view ends with, as a constant, on a
/// leaf that goes to the end of its stream. What comes before it is given
/// the size that leaves it room. At the last byte of the file in every file
/// seen, it is a signature.
fn suffix(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    if matches!(leaf.reach, Reach::Fixed(_)) {
        return Vec::new();
    }
    let shared = shared(leaf, ends, reached);
    // A leaf that is this run and no more starts with it: the prefix says
    // so.
    let more = leaf.views.iter().any(|view| view.bytes.len() > shared);
    let Some(first) = leaf.views.first().filter(|_| shared > 0 && more) else {
        return Vec::new();
    };
    let constant = &first.bytes[first.bytes.len() - shared..];
    let parts = Parts {
        seq: vec![shape::worked(all_but(shared)), shape::constant(constant)],
        types: Vec::new(),
    };
    // Something comes before it in one view at least: it is not at the
    // first byte of every file.
    let signed = Signed {
        start: false,
        end: seen.at_end(),
    };
    let refused = left_out::of_run(seen, ends);
    vec![Draft {
        determines: seen.bits_of(shared),
        claims: Some(Says::AsSeen { refused }),
        signed,
        at: 1,
        ..Draft::new(
            format!("ends with the {shared} bytes {}", hex(constant)),
            Change::Parts(parts),
            seen.bits_without(&seen.counts(|bytes| &bytes[bytes.len() - shared..])),
        )
    }]
}
