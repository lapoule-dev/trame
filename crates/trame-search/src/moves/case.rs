//! The case: the bytes of one value more, as a type of their own.
//!
//! The bodies of one tag value, on the body of a record of a chain, and
//! the bytes of one value of the field that a leaf is read by, on a leaf
//! that a move made so ([`crate::moves::switch`]). It claims nothing.

use std::collections::BTreeMap;

use crate::moves::before::twice;
use crate::moves::{Bound, CASES_AT_ONCE, Change, Draft, Move, Reached, Seen, VALUES, is_body};
use crate::outline::Signed;
use crate::shape;
use crate::views::{Counts, View};

/// The most cases that a `switch-on` gets: [`Reached`] counts, as `cases`,
/// the leaves that got no case more, having as many, though a value was
/// there to make one of.
pub const MAX_CASES: usize = 64;

pub(crate) const CASES: Bound = Bound {
    name: "max_cases",
    most: MAX_CASES,
    reached: "cases",
};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn bounds(&self) -> &'static [Bound] {
        &[CASES, VALUES]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        case(seen, reached)
    }
}

/// The bytes of one value more, as a type of their own: the bodies of one
/// tag value, on the body of a record that has a tag, and the bytes of one
/// value of the field that the leaf is read by, on a leaf that a move made
/// so ([`crate::moves::switch`]). One draft for each value that two views
/// have at least, those that hold the most bytes first, [`CASES_AT_ONCE`] at
/// most.
fn case(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let body = is_body(leaf);
    // The field that the leaf is read by already. The body of a record is
    // read by its tag: so is its first case, and the others when it is.
    let read_by = leaf.context.on.and_then(|on| leaf.context.before.get(on));
    let read_by = read_by.filter(|_| leaf.cases > 0);
    let on = read_by.filter(|on| !body || on.name != shape::TAG);
    let by_tag = body && on.is_none() && (leaf.cases == 0 || read_by.is_some());
    if !by_tag && on.is_none() {
        return Vec::new();
    }
    let value = |(at, view): (usize, &View)| match on {
        Some(on) => on.at.get(at).copied().flatten().map(|at| at.0),
        None => view.tag,
    };
    let again = twice(leaf.views.iter().enumerate().filter_map(value));
    if leaf.cases >= MAX_CASES {
        if !again.is_empty() {
            reached.at(&CASES);
        }
        return Vec::new();
    }
    let mut held = BTreeMap::<u64, (usize, Counts)>::new();
    for (at, view) in leaf.views.iter().enumerate() {
        let value = value((at, view));
        if let Some(value) = value.filter(|value| again.contains(value)) {
            let (bytes, counts) = held.entry(value).or_default();
            *bytes += view.bytes.len();
            counts.add(&seen.sums.all(view));
        }
    }
    let mut values: Vec<(u64, (usize, Counts))> = held.into_iter().collect();
    values.sort_by_key(|(value, (bytes, _))| (std::cmp::Reverse(*bytes), *value));
    let words = |value: u64| match on {
        Some(on) => format!("the bytes of {} {value:#x} apart", on.name),
        None => format!("the bodies of the tag {value:#x} apart"),
    };
    let draft = |(value, (_, counts)): &(u64, (usize, Counts))| Draft {
        words: words(*value),
        change: Change::Case(*value),
        after: counts.bits() + seen.bits_without(counts),
        determines: 0.0,
        claims: None,
        signed: Signed::default(),
        shown: None,
    };
    if values.len() > CASES_AT_ONCE {
        reached.at(&VALUES);
    }
    values.iter().take(CASES_AT_ONCE).map(draft).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::testing;
    use crate::views::{Leaf, Sums};

    #[test]
    fn a_leaf_with_as_many_cases_as_the_bound_gets_no_more() {
        let bytes = *b"abcabc";
        let sums = Sums::of(&[&bytes[..]; 2]);
        let mut leaf = testing::body(&bytes);
        let mut reached = Reached::default();
        let cases =
            |leaf: &Leaf, reached: &mut Reached| case(&Seen::new(leaf, &sums), reached).len();
        // It is read by its tag.
        leaf.context.on = Some(0);
        leaf.cases = MAX_CASES - 1;
        assert_eq!((cases(&leaf, &mut reached), reached.of("cases")), (1, 0));
        leaf.cases = MAX_CASES;
        assert_eq!((cases(&leaf, &mut reached), reached.of("cases")), (0, 1));
        // The same for a leaf that is read by another field.
        leaf.context.on = Some(1);
        assert_eq!((cases(&leaf, &mut reached), reached.of("cases")), (0, 2));
        // With no value that two views have, there was no case to make.
        leaf.views.truncate(1);
        assert_eq!((cases(&leaf, &mut reached), reached.of("cases")), (0, 2));
    }

    #[test]
    fn a_case_is_a_value_of_the_field_that_the_leaf_is_read_by() {
        let bytes = *b"abcabc";
        let sums = Sums::of(&[&bytes[..]; 2]);
        let mut leaf = testing::body(&bytes);
        let words = |leaf: &Leaf| {
            let drafts = case(&Seen::new(leaf, &sums), &mut Reached::default());
            let value = |draft: Draft| match draft.change {
                Change::Case(value) => (draft.words, value),
                _ => panic!("no case"),
            };
            drafts
                .into_iter()
                .map(value)
                .collect::<Vec<(String, u64)>>()
        };
        // The body of a record that is read by nothing yet, then by its
        // tag: a value of the tag.
        let by_tag = [("the bodies of the tag 0x7 apart".to_string(), 7)];
        assert_eq!(words(&leaf), by_tag);
        (leaf.cases, leaf.context.on) = (1, Some(0));
        assert_eq!(words(&leaf), by_tag);
        // Read by another field: a value of that field, and not of the
        // tag.
        leaf.context.on = Some(1);
        let by_field = [("the bytes of length 0x9 apart".to_string(), 9)];
        assert_eq!(words(&leaf), by_field);
        // Read by something that is no field before it: no case.
        leaf.context.on = None;
        assert_eq!(words(&leaf), []);
        leaf.context.on = Some(2);
        assert_eq!(words(&leaf), []);
        // A leaf that is no body of a record: by the field that it is read
        // by, and nothing before it is.
        (leaf.tag, leaf.context.on) = (None, Some(0));
        let by_field = [("the bytes of tag 0x7 apart".to_string(), 7)];
        assert_eq!(words(&leaf), by_field);
        leaf.cases = 0;
        assert_eq!(words(&leaf), []);
        // A view where the field was not read holds no case.
        (leaf.cases, leaf.context.before[0].at) = (1, vec![None]);
        assert_eq!(words(&leaf), []);
    }
    #[test]
    fn the_bytes_of_a_value_that_one_view_has_are_no_case() {
        // Three records of the tags 7, 7 and 8: nothing shows the bytes of
        // the tag 8 but the record that has it, so these are no case, though
        // they are the most.
        let files = [&b"abc"[..], b"abc", b"ddddddd"];
        let sums = Sums::of(&files);
        let mut leaf = testing::body(files[0]);
        let last = View {
            file: 2,
            start: 0,
            bytes: files[2],
            tag: Some(8),
        };
        leaf.views.push(last);
        let values = |leaf: &Leaf| {
            let drafts = case(&Seen::new(leaf, &sums), &mut Reached::default());
            let value = |draft: Draft| match draft.change {
                Change::Case(value) => value,
                _ => panic!("no case"),
            };
            drafts.into_iter().map(value).collect::<Vec<u64>>()
        };
        assert_eq!(values(&leaf), [7]);
        leaf.views[1].tag = Some(8);
        assert_eq!(values(&leaf), [8]);
    }
}
