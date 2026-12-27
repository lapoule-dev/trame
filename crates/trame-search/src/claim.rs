//! The claims of a candidate: what it says of every file, that a file never
//! seen may not have, and the share of new files that is expected to have
//! it.
//!
//! # The share of a claim
//!
//! What is counted is **sources**, and not files ([`crate::sources`]): a
//! claim is worth the files of a source that was never seen. The question is
//! asked of the sources that were. They are taken as drawn from the same
//! place as the next one, in no order (they are exchangeable), so that each
//! is to the others what the next one is to all of them. So **each source is
//! left out in its turn**: the claim is made again, by the same move, from
//! the files of the others, and it holds on the files of that one or one of
//! them is refused.
//!
//! Of `n` sources that have the place that the claim speaks of, `b` are
//! refused by what the others say. The next one is refused with a chance of
//!
//! ```text
//! (b + 1) / (n + 2)              when b is 1 or more
//! (b + 1) / (n + 2) / (n + 2)    when b is 0
//! ```
//!
//! and the share is what is left. It is one rule for every claim: nothing
//! in it is of one kind.
//!
//! The first line is the rule of succession: the claim is a habit of the
//! sources, that fails at a rate which is not known, every rate from 0 to 1
//! being as likely. When no source was refused, a claim may also be a rule
//! of the format, which never fails. Before any source the two are as
//! likely. A habit that holds at a rate `p` holds in `n` sources with a
//! chance of `p^n`, which is `1 / (n + 1)` when `p` is not known: after `n`
//! that obey, the claim is a habit with a chance of
//!
//! ```text
//! 1 / (n + 1) / (1 + 1 / (n + 1)) = 1 / (n + 2)
//! ```
//!
//! and this is the second line. That is all but one in 16 after two sources,
//! and all but one in 40 804 after 200. It is the answer of Haldane (1932)
//! to the same question, restated by Wagenmakers, Zabell and Gronau (2023).
//! With the first line alone, a rule that 200 sources show would still be
//! expected to fail once in 202, and claims that are all true would be left
//! behind for being many. The even chance of a rule and of a habit is
//! chosen: to confirm by the maintainer.
//!
//! A source some of whose files are refused counts as refused: what is
//! expected of its files is no more than what is true.
//!
//! # What the others say
//!
//! No move is run again: what it gathers tells which sources the others
//! refuse. A move says of the views that it has the most that holds for
//! all of them. So what the others say holds on the source left out, unless
//! that source is what kept the move from saying more:
//!
//! | The claim | A source is refused by the others when |
//! |---|---|
//! | the longest run that every view starts with, or ends with | it alone keeps the run from being longer: the others share more |
//! | one of some values | it has a value that no other has |
//! | between two values | it alone has the least, or it alone the greatest |
//! | bytes of a fixed size, or a number, that are always the same; a number that is the size of its stream, less a constant; records of a shape; a part of so many times a number; so many bytes; that a field is there | never: whichever views it is made from, the claim has nothing to say more of them, and the source left out obeys it |
//!
//! What a move asks before it says anything, two views, a number that takes
//! two values, more evidence than the bits that say it, is asked of all the
//! files together, and not again of the others: it tells what is proposed,
//! and not what is said.
//!
//! **One source** alone has no others: nothing says that the next one is
//! like it. It counts as refused, whatever the claim, and the share is 1 in
//! 3. To confirm by the maintainer.
//!
//! **A signature** is worked out as any claim is. What tells it apart is
//! where its bytes are.
//!
//! # A place that some sources do not have
//!
//! Of the sources seen, `n` of `all` have the place that the claim speaks
//! of. A file without it obeys. When some do not have it, the chance that
//! the next one has it is `(n + 1) / (all + 2)`: that a source has the
//! place is a habit, as one that has not was seen. When all have it, the
//! next is taken to have it.

use serde::Serialize;
use trame_core::model::Library;

use crate::moves::Kind;
use crate::shape::{self, NoRule, Place};

/// What the sources seen show of a claim: what its share is worked out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    /// How many sources were seen, and how many of them have the place of
    /// the claim in one of their files at least.
    pub all: usize,
    pub sources: usize,
    /// How many of these are refused by what the files of the others say.
    pub refused: usize,
}

impl Support {
    /// The support of a claim, of which the move says how many sources the
    /// others refuse. One source alone counts as refused.
    pub fn new(all: usize, sources: usize, refused: usize) -> Support {
        let refused = if sources == 1 { 1 } else { refused };
        Support {
            all,
            sources,
            refused,
        }
    }

    /// The share of the files of a source never seen that are expected to
    /// obey: see [`crate::claim`].
    pub fn share(self) -> f64 {
        let n = self.sources as f64;
        let there = match self.sources < self.all {
            true => (n + 1.0) / (self.all as f64 + 2.0),
            false => 1.0,
        };
        let habit = match self.refused {
            0 => 1.0 / (n + 2.0),
            _ => 1.0,
        };
        1.0 - there * habit * (self.refused as f64 + 1.0) / (n + 2.0)
    }
}

/// What a candidate claims of every file, by one of the moves that led to
/// it. A file where this does not hold is refused.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Claim {
    /// The kind of the claim: that of its move ([`crate::moves`]), or a
    /// signature, for a constant at an end of the file, whichever move
    /// finds it ([`Kind::Signature`]).
    pub kind: Kind,
    /// The field that it speaks of, as the description of the candidate
    /// names it: `first::nested/name`.
    pub field: String,
    /// The leaf that the move changed, by the name that it had then, and
    /// what the move did to it, in words.
    #[serde(rename = "move")]
    pub words: String,
    /// How many of the files seen had one view at least of the leaf that
    /// the move changed, when it was proposed, and how many views it had.
    pub files: usize,
    pub views: usize,
    /// How many sources these files are of ([`crate::sources`]), and how
    /// many of the sources are refused by what the files of the others say.
    pub sources: usize,
    pub refused: usize,
    /// What it determines of each file that has the place, in bits, by the
    /// estimate of its move: what the description that says it determines
    /// more than the one before.
    pub determined_bits_a_file: f64,
    /// The share of the files of a source never seen that are expected to
    /// obey ([`Support::share`]).
    pub share: f64,
    /// The place of its field.
    #[serde(skip)]
    pub(crate) place: Place,
}

impl Claim {
    /// The same claim, in the description that a move made of the one that
    /// it was in: the leaf that the move changed is one or more fields now,
    /// and the fields after it have other names.
    ///
    /// # Errors
    ///
    /// When the field is not found again: a claim would be told of another.
    pub(crate) fn follow(
        &self,
        before: &Library,
        after: &Library,
        leaf: &Place,
    ) -> Result<Claim, NoRule> {
        let place = shape::follow(before, after, leaf, &self.place);
        let found = place.and_then(|place| Some((shape::path(after, &place)?, place)));
        let (field, place) = found.ok_or_else(|| NoRule {
            what: "a claim whose field is not found again",
            at: self.field.clone(),
        })?;
        Ok(Claim {
            field,
            place,
            ..self.clone()
        })
    }
}

/// The share of new files that a candidate with these claims is expected to
/// read: the product of the shares of its claims, which are taken as
/// independent. With no claim it is 1.
pub fn predicted_read(claims: &[Claim]) -> f64 {
    claims.iter().map(|claim| claim.share).product()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn close(one: f64, other: f64) {
        assert!((one - other).abs() < 1e-12, "{one} and {other}");
    }

    /// The share of a claim that so many sources all have the place of, of
    /// which so many are refused by the others.
    fn of(sources: usize, refused: usize) -> f64 {
        Support::new(sources, sources, refused).share()
    }

    #[test]
    fn a_claim_that_refused_no_source_is_a_rule_or_a_habit_that_was_never_seen_to_fail() {
        close(of(2, 0), 15.0 / 16.0);
        close(of(20, 0), 1.0 - 1.0 / 484.0);
        close(of(200, 0), 1.0 - 1.0 / 40_804.0);
        close(of(2000, 0), 1.0 - 1.0 / 4_008_004.0);
        // The same, written as Haldane does.
        for sources in [2, 7, 200] {
            let n = sources as f64;
            let haldane = (n + 1.0) / (n + 2.0) * (n + 3.0) / (n + 2.0);
            close(of(sources, 0), haldane);
        }
        // By the integral that it stands for: a rate drawn evenly, and as
        // many chances for a rule as for a habit.
        let steps = 100_000;
        let rates = (0..steps).map(|step| (step as f64 + 0.5) / steps as f64);
        let (mut held, mut next) = (0.0, 0.0);
        for rate in rates {
            held += rate.powi(5) / steps as f64;
            next += rate.powi(6) / steps as f64;
        }
        assert!(((1.0 + next) / (1.0 + held) - of(5, 0)).abs() < 1e-9);
    }

    #[test]
    fn a_claim_that_refused_a_source_is_a_habit_and_fails_as_often_as_it_did() {
        // The rule of succession: one of eight, three, all of them.
        close(of(8, 1), 1.0 - 2.0 / 10.0);
        close(of(8, 3), 1.0 - 4.0 / 10.0);
        close(of(8, 8), 1.0 - 9.0 / 10.0);
        close(of(336, 5), 1.0 - 6.0 / 338.0);
        // The integral: a rate drawn evenly, one source of four refused.
        let steps = 100_000;
        let rates = (0..steps).map(|step| (step as f64 + 0.5) / steps as f64);
        let (mut held, mut next) = (0.0, 0.0);
        for rate in rates {
            held += rate.powi(3) * (1.0 - rate) / steps as f64;
            next += rate.powi(4) * (1.0 - rate) / steps as f64;
        }
        assert!((next / held - of(4, 1)).abs() < 1e-9);
    }

    #[test]
    fn one_source_alone_counts_as_refused_whatever_the_claim() {
        close(of(1, 0), 1.0 / 3.0);
        close(of(1, 1), 1.0 / 3.0);
        assert_eq!(Support::new(4, 1, 0).refused, 1);
        assert_eq!(Support::new(4, 2, 0).refused, 0);
    }

    #[test]
    fn a_source_without_the_place_obeys() {
        // Three sources of ten have it: a new one has it four times in
        // twelve, and then breaks it once in twenty-five, or when one of the
        // three was refused twice in five.
        let some = |refused: usize| Support::new(10, 3, refused).share();
        close(some(0), 1.0 - 4.0 / 12.0 / 25.0);
        close(some(1), 1.0 - 4.0 / 12.0 * 2.0 / 5.0);
    }

    #[test]
    fn the_share_of_new_files_read_is_the_product_over_the_claims() {
        let claim = |share: f64| Claim {
            kind: Kind::Prefix,
            field: String::new(),
            words: String::new(),
            files: 1,
            views: 1,
            sources: 1,
            refused: 1,
            determined_bits_a_file: 0.0,
            share,
            place: Place::default(),
        };
        close(predicted_read(&[]), 1.0);
        close(
            predicted_read(&[claim(0.5), claim(1.0), claim(0.75)]),
            0.375,
        );
    }
}
