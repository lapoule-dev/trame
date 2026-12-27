//! The claims of a candidate: what it says of every file, that a file never
//! seen may not have, and the share of new files that is expected to have
//! it.
//!
//! # The share of a claim
//!
//! The files seen are taken as drawn from the same source as those never
//! seen, in no order (they are exchangeable), and so are the views of a
//! field. The shares below follow from that, with nothing chosen but what is
//! said to be. They are to be confirmed by the maintainer.
//!
//! **What is always so** ([`Shown::Always`]): `N` files have the place, and
//! all of them obey. A claim is either a rule of the format, which never
//! fails, or a habit of the files, which fails at a rate that is not known,
//! every rate from 0 to 1 being as likely. Before any file the two are as
//! likely. A habit that holds at a rate `p` holds in `N` files with a
//! chance of `p^N`, which is `1 / (N + 1)` when `p` is not known: after `N`
//! files that obey, the claim is a habit with a chance of
//!
//! ```text
//! 1 / (N + 1) / (1 + 1 / (N + 1)) = 1 / (N + 2)
//! ```
//!
//! and a habit that held in `N` files fails in the next with a chance of
//! `1 / (N + 2)`, by the rule of succession. So the next file obeys with a
//! chance of
//!
//! ```text
//! 1 - 1 / (N + 2)^2  =  (N + 1) / (N + 2) * (N + 3) / (N + 2)
//! ```
//!
//! That is 8 in 9 after one file, and all but one in 40 804 after 200. It is
//! the answer of Haldane (*A note on inverse probability*, 1932) to the same
//! question, restated by Wagenmakers, Zabell and Gronau (*J. B. S.
//! Haldane's rule of succession*, 2023). The rule of succession alone, which
//! takes every claim for a habit, gives `(N + 1) / (N + 2)`: a rule that 200
//! files show would still be expected to fail once in 202, and claims that
//! are all true would be left behind for being many. The even chance of a
//! rule and of a habit is chosen, and is the one thing that is: to confirm.
//!
//! **One of some values** ([`Shown::OneOf`]): of `N` views, `n1` have a
//! value that no other has. The next view has a value that was never seen
//! with a chance of `n1 / N` (Good, 1953, after Turing): each view is as
//! likely to have been the last, and was then a value never seen when no
//! other view has it.
//!
//! **Between the least and the greatest** ([`Shown::Within`]): of `N + 1`
//! views in no order, the last is as likely as any other to be the least of
//! all, and so to be the greatest: the next view is out of the range with a
//! chance of `2 / (N + 1)` at most, and less when values come again.
//!
//! These two are the chances of one view. A file is taken to have as many
//! views as those seen that have the place, and has to obey in each. A set
//! whose values all come twice has no value of one view: what every view
//! obeys then is something that is always so, and its share is never more
//! than that of the first rule.
//!
//! **A signature** ([`Shown::Rule`]) is not counted: its share is 1. A
//! constant at the first byte of every file seen, or at the last, is taken
//! as a rule of the format, by a prior on formats in general: most formats
//! start with fixed bytes, and it is right to refuse a file that does not.
//! So the value of a candidate does not hold the risk of its signature
//! against it. This prior is to confirm: nothing here measured it.
//!
//! # A place that some files do not have
//!
//! Of `n` files seen, `F` have the place that the claim speaks of. A file
//! without it obeys. When some do not have it, the chance that a new file
//! has it is `(F + 1) / (n + 2)`: that a file has the place is a habit, as
//! one that fails was seen. When all have it, a new file is taken to have
//! it.

use serde::Serialize;
use trame_core::model::Library;

use crate::moves::Kind;
use crate::shape::{self, NoRule, Place};

/// What the files seen show of a claim: how its share is worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// It is taken as a rule of the format.
    Rule,
    /// It is so in every file that has the place.
    Always,
    /// Every view is one of some values, of which `once` are those of one
    /// view alone.
    OneOf { once: usize },
    /// Every view is between the least and the greatest of them.
    Within,
}

/// Where the files seen have the place of a claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    /// How many files were seen, and how many of them have it once at
    /// least.
    pub seen: usize,
    pub files: usize,
    /// How many times they have it, all together.
    pub views: usize,
}

impl Shown {
    /// The share of new files that are expected to obey: see
    /// [`crate::claim`].
    pub fn share(self, support: Support) -> f64 {
        let Support { seen, files, views } = support;
        let (n, f) = (seen as f64, files as f64);
        let there = match files < seen {
            true => (f + 1.0) / (n + 2.0),
            false => 1.0,
        };
        let always = 1.0 / ((f + 2.0) * (f + 2.0));
        // What one view breaks, in as many views as a file has.
        let in_a_file = |view: f64| 1.0 - (1.0 - view.min(1.0)).powf(views as f64 / f);
        let breaks = match self {
            Shown::Rule => 0.0,
            Shown::Always => always,
            Shown::OneOf { once } => in_a_file(once as f64 / views as f64).max(always),
            Shown::Within => in_a_file(2.0 / (views as f64 + 1.0)),
        };
        1.0 - there * breaks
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
    /// What it determines of each file that has the place, in bits, by the
    /// estimate of its move: what the description that says it determines
    /// more than the one before.
    pub determined_bits_a_file: f64,
    /// The share of new files that are expected to obey ([`Shown::share`]).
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

    /// The share of a claim that every one of so many files has the place
    /// of, so many times in all.
    fn of(shown: Shown, files: usize, views: usize) -> f64 {
        let seen = files;
        shown.share(Support { seen, files, views })
    }

    #[test]
    fn what_is_always_so_is_a_rule_or_a_habit_that_was_never_seen_to_fail() {
        let always = |files: usize| of(Shown::Always, files, files);
        close(always(1), 8.0 / 9.0);
        close(always(2), 15.0 / 16.0);
        close(always(20), 1.0 - 1.0 / 484.0);
        close(always(200), 1.0 - 1.0 / 40_804.0);
        close(always(2000), 1.0 - 1.0 / 4_008_004.0);
        // The same, written as Haldane does.
        for files in [1, 2, 7, 200] {
            let n = files as f64;
            let haldane = (n + 1.0) / (n + 2.0) * (n + 3.0) / (n + 2.0);
            close(always(files), haldane);
        }
        // It is of the files: a file that has the place many times is one.
        close(of(Shown::Always, 2, 200), 15.0 / 16.0);
        // By the integral that it stands for: a rate drawn evenly, and as
        // many chances for a rule as for a habit.
        let steps = 100_000;
        let rates = (0..steps).map(|step| (step as f64 + 0.5) / steps as f64);
        let (mut held, mut next) = (0.0, 0.0);
        for rate in rates {
            held += rate.powi(5) / steps as f64;
            next += rate.powi(6) / steps as f64;
        }
        assert!(((1.0 + next) / (1.0 + held) - always(5)).abs() < 1e-9);
    }

    #[test]
    fn a_value_never_seen_is_as_likely_as_one_seen_once_was() {
        // Eight views in as many files, one of a value of its own.
        close(of(Shown::OneOf { once: 1 }, 8, 8), 7.0 / 8.0);
        close(of(Shown::OneOf { once: 3 }, 8, 8), 5.0 / 8.0);
        // Every value is of one view: nothing says that the next is one of
        // them.
        close(of(Shown::OneOf { once: 8 }, 8, 8), 0.0);
        // Two views a file: each is one of them.
        close(of(Shown::OneOf { once: 1 }, 4, 8), 49.0 / 64.0);
        // No value is of one view: it is no more sure than what is always
        // so.
        close(of(Shown::OneOf { once: 0 }, 8, 8), 1.0 - 1.0 / 100.0);
    }

    #[test]
    fn the_next_view_is_the_least_or_the_greatest_as_often_as_another() {
        close(of(Shown::Within, 1, 1), 0.0);
        close(of(Shown::Within, 3, 3), 0.5);
        close(of(Shown::Within, 199, 199), 0.99);
        // Three views a file.
        close(of(Shown::Within, 3, 9), 0.8 * 0.8 * 0.8);
    }

    #[test]
    fn a_file_without_the_place_obeys_and_a_signature_is_a_rule() {
        // Three files of ten have it: a new one has it four times in
        // twelve, and then breaks it once in twenty-five.
        let some = Support {
            seen: 10,
            files: 3,
            views: 3,
        };
        close(Shown::Always.share(some), 1.0 - 4.0 / 12.0 / 25.0);
        close(Shown::Within.share(some), 1.0 - 4.0 / 12.0 / 2.0);
        close(Shown::OneOf { once: 1 }.share(some), 1.0 - 4.0 / 12.0 / 3.0);
        close(Shown::Rule.share(some), 1.0);
        close(of(Shown::Rule, 1, 1), 1.0);
    }

    #[test]
    fn the_share_of_new_files_read_is_the_product_over_the_claims() {
        let claim = |share: f64| Claim {
            kind: Kind::Prefix,
            field: String::new(),
            words: String::new(),
            files: 1,
            views: 1,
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
