//! What a candidate is worth: one value, of the two codes of the scorer
//! together.
//!
//! The scorer gives two codes of the files under a description
//! ([`trame_score`]), and each says what the description gains
//! ([`Gains`]):
//!
//! - under the code that **learns**, `Gc = null_bits - (data_bits +
//!   description_bits)`: the compression;
//! - under the code of what the description **allows**, which learns
//!   nothing, `Gs = determined_bits - description_bits`: the evidence of
//!   the description ([`trame_score::Structure::evidence_bits`]). It counts
//!   the structure that the description says.
//!
//! Under the first code alone, saying a rule gains next to nothing: the
//! coder has learned it. A field that is the same in 2000 files costs a few
//! bits in all, whether the description says so or not. Under the second it
//! is worth what it determines in each file, 2000 times, less the bits that
//! say it, once. So a rule that every file obeys counts in the value as many
//! times as files show it.
//!
//! # One value is one code
//!
//! The value of a candidate is
//!
//! ```text
//! value = predicted_read * (Gc + Gs) / 2
//! ```
//!
//! Half the sum of two code lengths is the length of a code. Let `p` and `q`
//! be what the two codes give the files under every description, each `2^-`
//! its bits, the description paid in both: each adds up to one at most over
//! the descriptions and the files of given lengths. Then `sqrt(p * q)` adds
//! up to one at most too, by the inequality of Cauchy and Schwarz: `sum
//! sqrt(p * q) <= sqrt(sum p * sum q)`. Its bits are `(-log2 p - log2 q) /
//! 2`: the mean of the two lengths is one description length still, that of
//! the data being `(data_bits + free_bits) / 2` and that of the description
//! its bits, once. What it is taken from is the mean of what the two codes
//! give the files when nothing is said. So the search still orders
//! descriptions by the length of one message, where what a description says
//! counts with what the files show.
//!
//! The half is a choice, to confirm: any share of each of the two, `t` and
//! `1 - t`, gives a code by the inequality of Hölder. Half is the share that
//! prefers neither. It is no option of a search.
//!
//! # The share of new files
//!
//! `predicted_read` is the share of new files that the candidate is expected
//! to read ([`crate::predicted_read`]): on a file that it refuses it saves
//! nothing. That share multiplies what is gained, and never what is lost
//! ([`expected`]): a description that takes more bits than it saves is not
//! worth more for refusing files. Were a loss multiplied too, a claim that
//! one file alone shows would be worth more than not making it, wherever
//! the candidate has gained nothing yet: a constant costs its description
//! what it determines in one file and the bits that say so, and the share
//! of a claim is below one. This is a reading of the formula, to confirm.
//!
//! # What is verified
//!
//! The two codes do not count on one scale: learning what bytes look like
//! pays on every byte of a file, and a structure is said of a few of them.
//! In one list in the order of the value, a claim of a small gain would not
//! be among the few moves of a candidate that are verified. So each code has
//! its share of the work, whatever the scales, and no weight is chosen
//! (`Lists`): of the moves of a candidate that are verified, one in two is
//! the best by what the moves add to `Gs`, and one in two the best by what
//! they add to `Gc`.

use serde::Serialize;
use trame_score::Score;

use crate::moves::Proposal;
use crate::{Claim, predicted_read};

/// Bits that a description gains, or that a move adds to them, under each
/// of the two codes of the scorer, kept apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Gains {
    /// `Gs`: what the description determines of the files seen, less its
    /// bits. It is what the files show for it, against bytes with no
    /// structure.
    #[serde(rename = "structure_bits")]
    pub structure: f64,
    /// `Gc`: the bits of the files under the null, less those that they
    /// take under the description, its own bits among them.
    #[serde(rename = "compression_bits")]
    pub compression: f64,
}

impl Gains {
    /// What a description gains on the files that it was scored on.
    pub fn of(score: &Score) -> Gains {
        Gains {
            structure: score.structure.evidence_bits,
            compression: score.null_bits - (score.data_bits + score.description_bits),
        }
    }

    /// Half the sum of the two: what the description saves under the code
    /// whose lengths are the mean of the two.
    pub fn mean(self) -> f64 {
        (self.structure + self.compression) / 2.0
    }

    /// Under one of the two codes.
    pub fn under(self, code: Code) -> f64 {
        match code {
            Code::Structure => self.structure,
            Code::Compression => self.compression,
        }
    }

    /// The same, with what a move adds under one code alone.
    fn with(self, code: Code, adds: Gains) -> Gains {
        match code {
            Code::Structure => Gains {
                structure: self.structure + adds.structure,
                ..self
            },
            Code::Compression => Gains {
                compression: self.compression + adds.compression,
                ..self
            },
        }
    }
}

/// One of the two codes of the scorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// The code of what a description allows, which learns nothing.
    Structure,
    /// The code that learns from the files.
    Compression,
}

impl Code {
    /// The two codes, the one that is served first in the moves of a
    /// candidate that are verified before the other.
    pub const ALL: [Code; 2] = [Code::Structure, Code::Compression];

    /// The other of the two.
    pub(crate) fn other(self) -> Code {
        match self {
            Code::Structure => Code::Compression,
            Code::Compression => Code::Structure,
        }
    }
}

/// Bits that a candidate saves on the files seen, as they are expected on
/// as many files never seen: the share that it is expected to read saves as
/// much, and the others save nothing. Bits that it loses are lost whatever
/// it reads.
pub fn expected(predicted_read: f64, bits: f64) -> f64 {
    match bits > 0.0 {
        true => predicted_read * bits,
        false => bits,
    }
}

/// What a candidate is worth: `predicted_read * (Gc + Gs) / 2`
/// ([`crate::worth`]).
pub fn value(predicted_read: f64, gains: Gains) -> f64 {
    expected(predicted_read, gains.mean())
}

/// The share of new files that the candidate of a move is expected to
/// read: that of the candidate that the move is made from, times the factor
/// of the claim of the move, when it is one.
fn share(parent: f64, proposal: &Proposal, seen: usize) -> f64 {
    let claim = proposal.claims.map(|kind| Claim {
        kind,
        words: String::new(),
        files: proposal.files,
    });
    parent * predicted_read(claim.as_slice(), seen)
}

/// What the candidate that a move would give is estimated to be worth,
/// before it is verified: [`value`] of a candidate that gains what the one
/// it is made from gains and what the move is estimated to add, and that is
/// expected to read the share of new files of the one it is made from, times
/// the factor of the claim of the move. No rule and no number of its own.
pub fn estimated_value(predicted_read: f64, gains: Gains, proposal: &Proposal, seen: usize) -> f64 {
    let gains = Code::ALL
        .iter()
        .fold(gains, |gains, code| gains.with(*code, proposal.adds));
    value(share(predicted_read, proposal, seen), gains)
}

/// The moves of a candidate that may be verified, in two lists: for each
/// code, those that add bits under it, in the order of the value that the
/// candidate of each would have by what it adds under that code alone, the
/// greatest first. Of the same value, the one that adds more bits is first,
/// then by the move, then by its words.
///
/// The moves are taken from one list and from the other in turn, that of
/// the structure first when the search starts. When a list has none left the other is taken from.
/// A move that is in both is taken once.
pub(crate) struct Lists {
    moves: Vec<Option<Proposal>>,
    /// For each code, the places of its moves, the last to be taken first.
    of: [Vec<usize>; 2],
}

impl Lists {
    /// The lists of the moves of a candidate that is expected to read this
    /// share of new files, and gains this. The moves that add nothing under
    /// either code are left out.
    pub fn of(moves: Vec<Proposal>, predicted_read: f64, gains: Gains, seen: usize) -> Lists {
        let adds = |one: &Proposal| Code::ALL.iter().any(|code| one.adds.under(*code) > 0.0);
        let moves: Vec<Proposal> = moves.into_iter().filter(adds).collect();
        let list = |code: Code| {
            let valued = |(place, one): (usize, &Proposal)| {
                let gains = gains.with(code, one.adds);
                let value = value(share(predicted_read, one, seen), gains);
                (one.adds.under(code) > 0.0).then_some((value, place))
            };
            let mut list: Vec<(f64, usize)> = moves.iter().enumerate().filter_map(valued).collect();
            list.sort_by(|(value, place), (other_value, other_place)| {
                let (one, other) = (&moves[*place], &moves[*other_place]);
                let by_value = other_value.total_cmp(value);
                let by_bits = other.adds.under(code).total_cmp(&one.adds.under(code));
                let by_name = (one.kind, &one.words).cmp(&(other.kind, &other.words));
                by_value.then(by_bits).then(by_name)
            });
            list.into_iter().rev().map(|(_, place)| place).collect()
        };
        Lists {
            of: Code::ALL.map(list),
            moves: moves.into_iter().map(Some).collect(),
        }
    }

    /// How many moves are left.
    pub fn len(&self) -> usize {
        self.moves.iter().flatten().count()
    }

    /// The next move of the list of a code, or of the other when it has none
    /// left, with the code whose list it is from.
    pub fn next(&mut self, code: Code) -> Option<(Code, Proposal)> {
        for code in [code, code.other()] {
            while let Some(place) = self.of[code as usize].pop() {
                if let Some(proposal) = self.moves[place].take() {
                    return Some((code, proposal));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use trame_core::model::Library;

    use super::*;
    use crate::moves::Kind;
    use crate::outline::Signed;

    fn gains(structure: f64, compression: f64) -> Gains {
        Gains {
            structure,
            compression,
        }
    }

    /// A move that is estimated to add so many bits under each code, with
    /// its claim, and the files that have the place of it.
    fn proposal(words: &str, adds: Gains, claims: Option<(Kind, usize)>) -> Proposal {
        Proposal {
            kind: Kind::Cut,
            words: words.into(),
            library: Library::default(),
            adds,
            files: claims.map_or(4, |(_, files)| files),
            claims: claims.map(|(kind, _)| kind),
            signed: Signed::default(),
        }
    }

    /// The share of new files that a claim of the four files seen leaves.
    fn of_four() -> f64 {
        let claim = Claim {
            kind: Kind::Prefix,
            words: String::new(),
            files: 4,
        };
        predicted_read(&[claim], 4)
    }

    #[test]
    fn the_value_is_half_of_what_the_two_codes_save_times_the_share_of_new_files_read() {
        assert_eq!(value(1.0, gains(300.0, 500.0)), 400.0);
        assert_eq!(value(0.5, gains(300.0, 500.0)), 200.0);
        // Each of the two counts as much as the other.
        assert_eq!(value(0.5, gains(500.0, 300.0)), 200.0);
        assert_eq!(value(1.0, gains(-100.0, 500.0)), 200.0);
        assert_eq!(value(0.5, gains(-300.0, 300.0)), 0.0);
        // Bits that are lost are lost whatever the share: refusing files
        // does not make a candidate worth more.
        assert_eq!(value(0.5, gains(-300.0, 100.0)), -100.0);
        assert_eq!((expected(0.5, 10.0), expected(0.5, -10.0)), (5.0, -10.0));
    }

    #[test]
    fn a_move_is_worth_what_its_candidate_would_be_by_its_estimate() {
        // A candidate that gains 200 bits by its structure and 1000 by its
        // compression, and is expected to read half of the new files. Four
        // files were seen.
        let value = |one: &Proposal| estimated_value(0.5, gains(200.0, 1000.0), one, 4);
        // No claim: 0.5 * (1200 + 100) / 2.
        let free = proposal("free", gains(-60.0, 160.0), None);
        assert_eq!(value(&free), 325.0);
        // A claim that the four files had the place of, times the factor of
        // the claim.
        let claim = proposal("claim", gains(200.0, 100.0), Some((Kind::Prefix, 4)));
        assert!(of_four() < 1.0);
        assert!((value(&claim) - 0.5 * of_four() * 750.0).abs() < 1e-9);
        // A signature is not counted.
        let signature = proposal("signature", gains(200.0, 100.0), Some((Kind::Signature, 4)));
        assert_eq!(value(&signature), 375.0);
        // A claim that adds less than it risks makes a candidate that is
        // worth less than the one it is made from, and is left behind.
        let of = super::value(0.5, gains(200.0, 1000.0));
        let risked = (1.0 - of_four()) / of_four() * 1200.0;
        let claim = |adds: f64| proposal("claim", gains(adds, 0.0), Some((Kind::Prefix, 4)));
        assert!(value(&claim(risked - 1.0)) < of);
        assert!(value(&claim(risked + 1.0)) > of);
    }

    /// The moves of the lists in the order that they are taken, one list
    /// and the other in turn, each with the list that it is from.
    fn order(moves: &[Proposal], predicted_read: f64, of: Gains) -> Vec<(Code, String)> {
        let mut lists = Lists::of(moves.to_vec(), predicted_read, of, 4);
        let (mut taken, [mut turn, _]) = (Vec::new(), Code::ALL);
        loop {
            let left = lists.len();
            let Some((code, one)) = lists.next(turn) else {
                assert_eq!(left, 0);
                return taken;
            };
            assert_eq!(lists.len(), left - 1);
            taken.push((code, one.words));
            turn = turn.other();
        }
    }

    fn said(taken: &[(Code, String)]) -> Vec<(Code, &str)> {
        let said = taken.iter();
        said.map(|(code, words)| (*code, words.as_str())).collect()
    }

    #[test]
    fn a_move_of_a_small_gain_is_taken_though_many_gain_more_by_the_other_code() {
        use Code::{Compression, Structure};
        // Eight moves that gain much compression and lose structure, as
        // each says something that determines nothing; one claim that adds
        // a little structure and no compression.
        let many = |at: usize| {
            let gain = 5000.0 + 100.0 * at as f64;
            proposal(&format!("cut {at}"), gains(-80.0, gain), None)
        };
        let mut moves: Vec<Proposal> = (0..8).map(many).collect();
        let little = Some((Kind::Prefix, 4));
        // The claim is worth its risk under the structure: nothing is
        // gained there yet.
        moves.push(proposal("claim", gains(12.0, -20.0), little));
        let of = gains(0.0, 90000.0);
        let value = |one: &Proposal| estimated_value(1.0, of, one, 4);
        // By the value it is the last of the nine.
        assert!(moves[..8].iter().all(|one| value(one) > value(&moves[8])));
        let taken = order(&moves, 1.0, of);
        let expected = [
            (Structure, "claim"),
            (Compression, "cut 7"),
            // The list of the structure has none left: the other fills it.
            (Compression, "cut 6"),
            (Compression, "cut 5"),
        ];
        assert_eq!(said(&taken)[..4], expected);
        assert_eq!(taken.len(), 9);
        // The same when it is the compression that few moves add to.
        let turned = |one: &Proposal| Proposal {
            adds: gains(one.adds.compression, one.adds.structure),
            ..one.clone()
        };
        let moves: Vec<Proposal> = moves.iter().map(turned).collect();
        let taken = order(&moves, 1.0, gains(90000.0, 0.0));
        let expected = [
            (Structure, "cut 7"),
            (Compression, "claim"),
            (Structure, "cut 6"),
            (Structure, "cut 5"),
        ];
        assert_eq!(said(&taken)[..4], expected);
    }

    #[test]
    fn each_list_is_in_the_order_of_the_value_by_what_its_code_adds() {
        use Code::{Compression, Structure};
        // Four files were seen, and the candidate gains 1000 bits by each
        // code. The claim adds more bits than each other move, and fewer
        // than it risks: it comes after those that claim nothing.
        let risked = (1.0 - of_four()) * 2000.0 / 2.0;
        assert!(risked > 71.0, "{risked}");
        let claim = Some((Kind::Prefix, 4));
        let moves = [
            proposal("both", gains(50.0, 60.0), None),
            proposal("structure", gains(40.0, -10.0), None),
            proposal("compression", gains(-10.0, 70.0), None),
            proposal("claim", gains(71.0, 71.0), claim),
            proposal("nothing", gains(0.0, 0.0), None),
            proposal("loss", gains(-5.0, -5.0), None),
        ];
        let expected = [
            (Structure, "both"),
            (Compression, "compression"),
            (Structure, "structure"),
            // The move that is in both lists is taken once.
            (Compression, "claim"),
        ];
        let of = gains(1000.0, 1000.0);
        assert_eq!(said(&order(&moves, 1.0, of)), expected);
        // Whatever order they come in.
        let mut back = moves.to_vec();
        back.reverse();
        assert_eq!(said(&order(&back, 1.0, of)), expected);
    }

    #[test]
    fn moves_of_the_same_value_are_in_one_order_whatever_they_come_in() {
        // By their move, in the order of the moves, then by their words.
        let of_kind = |kind: Kind, words: &str| Proposal {
            kind,
            ..proposal(words, gains(100.0, 100.0), None)
        };
        let mut tied = vec![
            of_kind(Kind::Cut, "b"),
            of_kind(Kind::Cut, "a"),
            of_kind(Kind::Case, "z"),
        ];
        let words = |moves: &[Proposal], share: f64| {
            let taken = order(moves, share, gains(700.0, 700.0));
            let words = taken.into_iter().map(|(_, words)| words);
            words.collect::<Vec<String>>()
        };
        for _ in 0..3 {
            tied.rotate_left(1);
            assert_eq!(words(&tied, 1.0), ["z", "a", "b"]);
        }
        // With a share of none all are of the same value: the one that adds
        // more bits is first, though its move is after the others.
        let more = Proposal {
            kind: Kind::Switch,
            ..proposal("more", gains(101.0, 101.0), None)
        };
        tied.push(more);
        assert_eq!(words(&tied, 0.0), ["more", "z", "a", "b"]);
    }
}
