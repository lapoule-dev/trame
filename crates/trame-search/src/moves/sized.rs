//! The sized: the first bytes of a leaf, as many as a field before it
//! says, and the rest.
//!
//! The first `a * N + b` bytes of a leaf of plain bytes are a leaf of
//! their own, where `N` is a field read before it in its sequence, `a` one
//! of [`TIMES`], and `b` nothing, or less the bytes from the start of `N`
//! to the leaf, or less the bytes from the start of the sequence to the
//! leaf, when the views all have as many. It is a claim: a file where the
//! leaf is shorter than that is refused.
//!
//! It holds in every view seen, and a relation needs something that
//! varies: a number that takes one value is the size of nothing. Nothing
//! here knows a format: the move looks at the fields that the moves before
//! it made, whatever they are.

use trame_core::expr::{BinOp, Expr};

use crate::moves::before::{firsts, numbers};
use crate::moves::{Bound, Change, Draft, Kind, Move, Reached, Seen};
use crate::outline::Signed;
use crate::shape;
use crate::views::{Is, View};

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

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn bounds(&self) -> &'static [Bound] {
        &[SIZED]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        sized(seen, reached)
    }
}

/// The first `a * N + b` bytes of the leaf, as a leaf of their own: the
/// sizes that cost least, [`SIZED_AT_ONCE`] at most.
fn sized(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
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
                    determines: 0.0,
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
