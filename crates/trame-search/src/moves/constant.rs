//! The constant: a field that is worth the same in every view.
//!
//! Plain bytes of a fixed size become `contents`. A number, or bits, that a
//! move made keeps its reading and has to be worth that value
//! (`valid/eq`): the version of a structure, in bits, is always 4. One bit
//! is true or false in the model, and no number: it has to be one of the
//! two.
//!
//! It takes a field whole. What longer bytes start with is a prefix, and
//! what they end with a suffix: where the description fixes the size of the
//! bytes and all of them are always the same, the prefix leaves them to
//! this move, and the suffix is none of a fixed size. So the three never
//! propose the same description twice.
//!
//! It is proposed only when two views at least show the value: with one
//! view nothing says that it is always so. It is a claim. Bytes at an end
//! of the file in every file seen are a signature ([`crate::moves`]); a
//! number or bits are not, whatever their place: they are a claim like
//! another.

use trame_core::expr::Expr;

use crate::moves::{
    Change, Draft, MAX_CONSTANT, Move, Reached, Says, Seen, again, hex, shared, starts, then_rest,
};
use crate::outline::{Signed, told};
use crate::shape::{self, Reach};
use crate::views::{Is, Leaf};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    /// A number or bits that a move made is a leaf still for this one.
    fn takes(&self, _is: Is) -> bool {
        true
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        match seen.leaf.context.is {
            Is::Bytes => bytes(seen, reached),
            Is::Number(_) | Is::Bits { .. } => number(seen),
        }
        .into_iter()
        .collect()
    }
}

/// Whether a leaf of plain bytes is one that this move takes whole, when
/// its views share so many bytes: the description fixes its size, and they
/// share all of it.
pub(crate) fn takes_whole(leaf: &Leaf, shared: usize) -> bool {
    shared > 0 && leaf.reach == Reach::Fixed(shared as u64)
}

/// Bytes that are always the same, as `contents`. Where there are more of
/// them than a constant may have, the prefix takes the first, and counts
/// the bound.
fn bytes(seen: &Seen, reached: &mut Reached) -> Option<Draft> {
    let leaf = seen.leaf;
    let whole = matches!(leaf.reach, Reach::Fixed(count) if count <= MAX_CONSTANT as u64);
    let shared = if whole {
        shared(leaf, starts, reached)
    } else {
        0
    };
    let first = leaf.views.first().filter(|_| takes_whole(leaf, shared))?;
    let contents = shape::constant(first.bytes);
    let signed = Signed {
        start: seen.at_start(),
        end: seen.at_end(),
    };
    Some(Draft {
        determines: seen.bits_of(shared),
        claims: Some(Says::Always),
        signed,
        ..Draft::new(
            format!("always the {shared} bytes {}", hex(first.bytes)),
            Change::Parts(then_rest(leaf, vec![contents], shared)),
            seen.bits_without(&seen.all),
        )
    })
}

/// A number or bits that are always worth the same.
fn number(seen: &Seen) -> Option<Draft> {
    let (field, bits) = again(seen.leaf)?;
    let values = seen.leaf.values()?;
    let [first, rest @ ..] = &values[..] else {
        return None;
    };
    if rest.is_empty() || rest.iter().any(|value| value != first) {
        return None;
    }
    // One bit is a truth: compared with a number, it gives no parser.
    let worth = match seen.leaf.context.is {
        Is::Bits { width: 1, .. } => Expr::Bool(*first != 0),
        Is::Bytes | Is::Number(_) | Is::Bits { .. } => Expr::Int(i128::from(*first)),
    };
    let words = format!("always {}", told(&worth));
    let field = shape::given(field, worth);
    Some(Draft {
        determines: f64::from(bits) * values.len() as f64,
        claims: Some(Says::Always),
        ..Draft::new(words, Change::Fields(vec![field]), 0.0)
    })
}
