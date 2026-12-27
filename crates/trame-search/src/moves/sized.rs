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
//! A size is never less than nothing in a view seen: it is not proposed. A
//! file never seen whose number says less than nothing is refused. A number
//! that a move makes has 32 bits at most, so that no product of one passes
//! the 64 bits that the engine counts in, seen or not.
//!
//! It holds in every view seen, and a relation needs something that
//! varies: a number that takes one value is the size of nothing. And it has
//! to be shown (`shows`): a small number is followed by as many bytes as it
//! says wherever it stands, and where those bytes are like the ones after
//! them, or are told apart as well by a cut at one place for all, nothing
//! says that they go together. The gate asks that of every size
//! ([`Proposed::withheld`](crate::Proposed::withheld)). Nothing here knows
//! a format: the move looks at the fields that the moves before it made,
//! whatever they are.

use trame_core::expr::{BinOp, Expr};
use trame_score::code::Whole;
use trame_score::fit::{Fit, Tail, Takes};

use crate::moves::before::{firsts, numbers};
use crate::moves::{Bound, Change, Draft, Move, Reached, Says, Seen};
use crate::shape::{self, Allowed, Reach};
use crate::views::{Before, Is, View};

/// What a number may be multiplied by to be a size.
pub const TIMES: [u64; 4] = [1, 2, 4, 8];

/// How many sizes of a part of one leaf are proposed at one time: those
/// that cost least. [`Reached`] counts, as `sized`, the leaves that more
/// sizes held for.
pub const SIZED_AT_ONCE: usize = 4;

/// How many cuts at one place for all views a size is held against: at so
/// many of the lengths that it gives, evenly among them in their order, the
/// least and the greatest being two of them.
const CUTS: usize = 16;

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

/// What the description would determine more of the numbers before the
/// leaf, in bits, all views together.
///
/// The number that sizes the part is, in each view, one of the values for
/// which the part fits in what is left of the stream after it, with what
/// the fields around the part take at least ([`trame_score::fit`]). Nothing
/// more of a number that sizes something else already: the first thing that
/// it sizes is what tells its values.
///
/// A number that sizes the leaf itself sizes nothing more once the leaf is
/// two: what is left of the leaf is as many bytes as two numbers say. What
/// was determined of it is lost, but for what its own `valid` determines.
///
/// Of a number that has to be one of some values, those of them that fit
/// are counted.
fn determines(seen: &Seen, before: &Before, (times, less): (u64, u64)) -> f64 {
    let context = &seen.leaf.context;
    let sizes_the_leaf = |one: &&Before| match &seen.leaf.reach {
        Reach::Worked(size) => shape::names(size, &one.name),
        Reach::ToEnd | Reach::Fixed(_) => false,
    };
    // The bits of a value before anything is sized by it.
    let free = |one: &Before| {
        let width = one.is.width(one.bytes);
        let count = one.allowed.as_ref().map(Allowed::count);
        count.map_or(f64::from(width), |count| Whole::among_bits(width, count))
    };
    let by_its_valid = |one: &Before| {
        let width = f64::from(one.is.width(one.bytes));
        (width - free(one)) * one.at.len() as f64
    };
    let sizing = context.before.iter().filter(sizes_the_leaf);
    let lost: f64 = sizing.map(|one| one.determined - by_its_valid(one)).sum();
    let width = before.is.width(before.bytes);
    let sizes = (i128::from(times), -i128::from(less));
    let sized = match before.allowed {
        Some(_) => before.sizes,
        None => before.determined > 0.0 && !sizes_the_leaf(&before),
    };
    let Some(fit) = Fit::sizes(width, false, sizes, 1).filter(|_| !sized) else {
        return -lost;
    };
    let least = |least: u64| Takes {
        least,
        ..Takes::UNKNOWN
    };
    let fit = fit.around(least(before.between), least(context.after));
    let ends = before.at.iter().flatten().map(|at| at.1 + before.bytes);
    let streams = context.streams.iter().map(|(start, len)| start + len);
    let left = ends.zip(streams).map(|(from, to)| to.saturating_sub(from));
    let bits = left.map(|left| match &before.allowed {
        None => f64::from(width) - fit.free_bits(left as u64, Tail::Any),
        Some(allowed) => {
            // From no byte to all those that nothing else takes.
            let most = (left as u64).saturating_sub(before.between + context.after);
            let count = allowed.between(less.div_ceil(times), (most + less) / times);
            free(before) - Whole::among_bits(width, count)
        }
    });
    bits.sum::<f64>() - lost
}

/// What the views show of the relation between the number and how many
/// bytes are apart, in bits, against the best that is said without it. Two
/// things show it, and they add up:
///
/// - the values. Without the relation they are between the least and the
///   greatest seen, in any view alike. With it they are also those that
///   fit in the view: `log2` of how many the first allows over how many
///   both do, for each view. It is nothing when every value fits in every
///   view: that a number is small does not show that it is a size;
/// - the bytes: what they cost cut where the number says, less than cut at
///   one place for all views, whichever of the lengths that the number
///   gives is best. It is nothing or less when they are alike on both
///   sides.
fn shows(seen: &Seen, values: &[u64], lens: &[usize], (times, less): (u64, u64), cut: f64) -> f64 {
    let (Some(least), Some(most)) = (values.iter().min(), values.iter().max()) else {
        return 0.0;
    };
    let free = ((most - least) as f64 + 1.0).log2();
    let fit = |view: &View| {
        let from = less.div_ceil(times).max(*least);
        let to = ((view.bytes.len() as u64 + less) / times).min(*most);
        free - ((to.saturating_sub(from)) as f64 + 1.0).log2()
    };
    let by_values: f64 = seen.leaf.views.iter().map(fit).sum();
    let mut places = lens.to_vec();
    places.sort_unstable();
    places.dedup();
    let last = places.len() - 1;
    let evenly = (0..CUTS).map(|at| places[at * last / (CUTS - 1)]);
    let at_one_place = evenly.map(|place| {
        let counts = firsts(seen, &vec![place; lens.len()]);
        counts.bits() + seen.bits_without(&counts)
    });
    let mut best = f64::INFINITY;
    for bits in at_one_place {
        best = best.min(bits);
        // It shows nothing: the other cuts can only show less.
        if by_values + best <= cut {
            break;
        }
    }
    by_values + best - cut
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
                let cut = counts.bits() + seen.bits_without(&counts);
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
                    determines: determines(seen, before, (times, less)),
                    claims: Some(Says::There),
                    shown: Some(shows(seen, &number.values, &lens, (times, less), cut)),
                    ..Draft::new(
                        format!(
                            "its first {} bytes apart{}",
                            crate::outline::told(&size),
                            number.told()
                        ),
                        Change::Sized {
                            size,
                            number: number.change(),
                        },
                        cut + number.more,
                    )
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
