//! The switch: a leaf read by the value of a field before it, one value
//! apart.
//!
//! A leaf of plain bytes is read by the value of a field `T` read before
//! it in its sequence: the bytes of one value are a type of their own,
//! those of the others stay plain bytes, and the case
//! ([`crate::moves::case`]) adds other values one at a time. A variant
//! leaves the first bytes of the leaf out, as a leaf of their own. `T` is
//! not the tag of a record whose body the leaf is: the case reads the body
//! by its tag, and the description would be the same. It claims nothing,
//! but when `T` is there only when there is room for it: the leaf cannot
//! be read by a field that is absent, so it claims that `T` is there.
//!
//! A relation needs something that varies: a number that takes one value
//! tells no bytes apart. Nothing here knows a format: the move looks at
//! the fields that the moves before it made, whatever they are.

use std::collections::BTreeMap;

use crate::moves::before::{Number, firsts, numbers, twice};
use crate::moves::{
    Bound, CASES_AT_ONCE, CUT, Change, Draft, MAX_CUT, Move, Reached, Says, Seen, VALUES, is_body,
};
use crate::outline::Signed;
use crate::shape::{self, Reach};
use crate::views::{Counts, Is};

/// How many fields a leaf is proposed to be read by at one time: those
/// that gain most. [`Reached`] counts, as `switched`, the leaves that
/// more fields could be read by.
pub const SWITCHES_AT_ONCE: usize = 3;

pub(crate) const SWITCHED: Bound = Bound {
    name: "switches_at_once",
    most: SWITCHES_AT_ONCE,
    reached: "switched",
};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn bounds(&self) -> &'static [Bound] {
        &[SWITCHED, VALUES, CUT]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        switch(seen, reached)
    }
}

/// The leaf read by the value of a field before it: the bytes of the value
/// that gains most are a type of their own. The fields that gain most,
/// [`SWITCHES_AT_ONCE`] at most, each with the first bytes of the leaf left
/// out when that costs less. The tag of a record is not one of them for
/// the body of the record: that is a case ([`crate::moves::case`]). A
/// field is tried with the [`CASES_AT_ONCE`] of its values that hold the
/// most bytes, of those that two views have at least, and no others.
fn switch(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let plain = leaf.context.is == Is::Bytes && leaf.cases == 0 && !leaf.room;
    if !plain {
        return Vec::new();
    }
    // The first bytes that may be left out: none of a leaf whose size is
    // worked out, and fewer than the shortest view has.
    let shortest = leaf
        .views
        .iter()
        .map(|view| view.bytes.len())
        .min()
        .unwrap_or(0);
    let most = match leaf.reach {
        Reach::Worked(_) => 0,
        Reach::Fixed(_) | Reach::ToEnd => MAX_CUT.min(shortest.saturating_sub(1)),
    };
    // What the leaf costs when the bytes of one value are told apart, the
    // first `skip` bytes of each view being left out: the value that costs
    // least, among those that two views have and that hold the most bytes.
    let cost = |number: &Number, skip: usize| {
        let again = twice(number.values.iter().copied());
        let mut held = BTreeMap::<u64, usize>::new();
        let views = number.values.iter().zip(&leaf.views);
        for (value, view) in views.filter(|(value, _)| again.contains(value)) {
            *held.entry(*value).or_default() += view.bytes.len() - skip;
        }
        let mut most: Vec<(u64, usize)> = held.into_iter().collect();
        most.sort_by_key(|(value, bytes)| (std::cmp::Reverse(*bytes), *value));
        most.truncate(CASES_AT_ONCE);
        let head = firsts(seen, &vec![skip; leaf.views.len()]);
        let mut rest = seen.all.clone();
        rest.less(&head);
        let of = |value: u64| {
            let mut counts = Counts::default();
            for (_, view) in number
                .values
                .iter()
                .zip(&leaf.views)
                .filter(|(one, _)| **one == value)
            {
                counts.add(&seen.sums.counts(view, skip, view.bytes.len()));
            }
            let mut others = rest.clone();
            others.less(&counts);
            let all = head.bits() + counts.bits() + others.bits();
            (all + number.more, value)
        };
        let costs = most.iter().map(|(value, _)| of(*value));
        costs.min_by(|one, other| one.0.total_cmp(&other.0))
    };
    let body = is_body(leaf);
    let mut fields = Vec::new();
    for before in &leaf.context.before {
        if body && before.name == shape::TAG {
            continue;
        }
        for number in numbers(before, false) {
            if twice(number.values.iter().copied()).len() > CASES_AT_ONCE {
                reached.at(&VALUES);
            }
            if let Some((after, value)) = cost(&number, 0) {
                fields.push((after, value, number));
            }
        }
    }
    fields.sort_by(|one, other| {
        one.0
            .total_cmp(&other.0)
            .then_with(|| one.2.before.attr.cmp(&other.2.before.attr))
    });
    if fields.len() > SWITCHES_AT_ONCE {
        reached.at(&SWITCHED);
        fields.truncate(SWITCHES_AT_ONCE);
    }
    let draft = |(after, value, number): (f64, u64, Number)| {
        let skipped = (1..=most).filter_map(|skip| Some((cost(&number, skip)?, skip)));
        let best = skipped.min_by(|one, other| one.0.0.total_cmp(&other.0.0));
        let (after, value, skip) = match best {
            Some(((less, value), skip)) if less < after => (less, value, skip),
            _ => (after, value, 0),
        };
        let name = &number.before.name;
        let but = match skip {
            0 => String::new(),
            skip => format!(", but its first {skip} bytes"),
        };
        Draft {
            words: format!(
                "read by {name}, the bytes of {value:#x} apart{but}{}",
                number.told()
            ),
            change: Change::Switch {
                on: name.clone(),
                value,
                skip,
                number: number.change(),
            },
            after,
            determines: 0.0,
            // A field that is there when there is room has to be there
            // for the leaf to be read by it: a file where it is absent is
            // refused.
            claims: number.before.room.then_some(Says::There),
            signed: Signed::default(),
            shown: None,
        }
    };
    fields.into_iter().map(draft).collect()
}
