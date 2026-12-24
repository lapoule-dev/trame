//! What is being read, for what may come back to it.
//!
//! A rule whose body is an [`Op::Open`](super::Op::Open) says what it reads
//! for as long as it reads it, and an [`Op::Again`](super::Op::Again) asks
//! whether the same is being read. Both engines keep the list here.

use super::RUN_STEP;

/// What a rule reads: which rule it is said to be, the addresses from where
/// it reads to the end of its view, and the numbers that tell one reading of
/// the same bytes from another. An address says its stream, so two that are
/// equal read the same bytes in the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Same<'a> {
    pub rule: u64,
    pub pos: u64,
    pub limit: u64,
    pub numbers: &'a [i64],
}

/// What is being read and says so, outermost first.
///
/// It holds one thing at most for each rule being run, so its bound is that
/// of the depth of a run.
#[derive(Debug, Default)]
pub struct Opened {
    list: Vec<One>,
    /// The numbers of each, one after the other.
    numbers: Vec<i64>,
}

#[derive(Debug)]
struct One {
    rule: u64,
    pos: u64,
    limit: u64,
    /// Where its numbers start.
    numbers: usize,
    /// How many fields had been found when it started.
    fields: u64,
}

impl Opened {
    /// One more is, which starts when so many fields were found.
    pub fn open(&mut self, what: Same<'_>, fields: u64) {
        self.list.push(One {
            rule: what.rule,
            pos: what.pos,
            limit: what.limit,
            numbers: self.numbers.len(),
            fields,
        });
        self.numbers.extend_from_slice(what.numbers);
    }

    /// The innermost is over.
    pub fn close(&mut self) {
        self.keep(self.list.len().saturating_sub(1));
    }

    /// Only the first `count` still are: the others are over, or given up.
    pub fn keep(&mut self, count: usize) {
        if let Some(one) = self.list.get(count) {
            self.numbers.truncate(one.numbers);
            self.list.truncate(count);
        }
    }

    /// Looks for the innermost that is the same, and gives how many fields
    /// had been found when it started. What it costs comes first: a step,
    /// and one for each [`RUN_STEP`] it looked at.
    pub fn find(&self, what: Same<'_>) -> (u64, Option<u64>) {
        let mut end = self.numbers.len();
        for (index, one) in self.list.iter().rev().enumerate() {
            let this = Same {
                rule: one.rule,
                pos: one.pos,
                limit: one.limit,
                numbers: &self.numbers[one.numbers..end],
            };
            if this == what {
                return (cost(index + 1), Some(one.fields));
            }
            end = one.numbers;
        }
        (cost(self.list.len()), None)
    }
}

fn cost(looked: usize) -> u64 {
    1 + looked as u64 / RUN_STEP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(rule: u64, pos: u64, numbers: &[i64]) -> Same<'_> {
        Same {
            rule,
            pos,
            limit: 9,
            numbers,
        }
    }

    #[test]
    fn the_same_is_the_same_rule_place_view_and_numbers() {
        let mut opened = Opened::default();
        opened.open(same(1, 4, &[7, 8]), 10);
        opened.open(same(2, 4, &[]), 11);
        opened.open(same(1, 5, &[8]), 12);
        opened.open(same(1, 4, &[7]), 13);
        let found = |rule, pos, numbers: &[i64]| opened.find(same(rule, pos, numbers)).1;
        assert_eq!(found(1, 4, &[7, 8]), Some(10));
        assert_eq!(found(2, 4, &[]), Some(11));
        assert_eq!(found(1, 5, &[8]), Some(12));
        assert_eq!(found(1, 4, &[7]), Some(13));
        assert_eq!(found(3, 4, &[]), None);
        assert_eq!(found(2, 5, &[]), None);
        assert_eq!(found(1, 4, &[]), None);
        assert_eq!(found(1, 4, &[8, 7]), None);
        assert_eq!(found(1, 4, &[7, 8, 7]), None);
        let shorter = Same {
            limit: 8,
            ..same(2, 4, &[])
        };
        assert_eq!(opened.find(shorter).1, None);
    }

    #[test]
    fn the_innermost_is_found_until_it_is_over() {
        let mut opened = Opened::default();
        for fields in 0..4 {
            opened.open(same(1, 4, &[7]), fields);
        }
        assert_eq!((opened.list.len(), opened.numbers.len()), (4, 4));
        assert_eq!(opened.find(same(1, 4, &[7])).1, Some(3));
        opened.keep(5);
        opened.keep(4);
        assert_eq!(opened.find(same(1, 4, &[7])).1, Some(3));
        opened.close();
        assert_eq!((opened.list.len(), opened.numbers.len()), (3, 3));
        assert_eq!(opened.find(same(1, 4, &[7])).1, Some(2));
        opened.keep(2);
        assert_eq!((opened.list.len(), opened.numbers.len()), (2, 2));
        assert_eq!(opened.find(same(1, 4, &[7])).1, Some(1));
        opened.keep(0);
        opened.close();
        assert_eq!((opened.list.len(), opened.numbers.len()), (0, 0));
        assert_eq!(opened.find(same(1, 4, &[7])), (1, None));
    }

    #[test]
    fn it_costs_a_step_and_one_for_each_sixteen_looked_at() {
        let mut opened = Opened::default();
        for pos in 0..40 {
            opened.open(same(1, pos, &[]), pos);
        }
        // The last is the first looked at.
        for (pos, steps) in [(39, 1), (25, 1), (24, 2), (9, 2), (8, 3), (0, 3)] {
            assert_eq!(opened.find(same(1, pos, &[])), (steps, Some(pos)));
        }
        assert_eq!(opened.find(same(1, 40, &[])), (3, None));
        opened.keep(32);
        assert_eq!(opened.find(same(1, 40, &[])), (3, None));
        opened.keep(31);
        assert_eq!(opened.find(same(1, 40, &[])), (2, None));
        opened.keep(15);
        assert_eq!(opened.find(same(1, 40, &[])), (1, None));
    }
}
