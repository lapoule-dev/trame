//! The cut: the first bytes of a leaf, as a leaf of their own, and the
//! rest.
//!
//! A field cut out refuses no file: in a leaf whose size the description
//! does not fix, it is there when there is room for it ([`crate::moves`]).
//! It claims nothing.

use crate::moves::{Bound, CUT, Change, Draft, MAX_CUT, Move, Reached, Seen, keeps, then_rest};
use crate::outline::Signed;
use crate::shape::{self, Reach};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn bounds(&self) -> &'static [Bound] {
        &[CUT]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        cut(seen, reached)
    }
}

/// The first bytes of the leaf, as a leaf of their own. In a leaf whose
/// size the description does not fix, they are there when there is room
/// for them: the views all have as many, and nothing says that a leaf is
/// never shorter. [`MAX_CUT`] bytes at most.
fn cut(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let shortest = leaf.views.iter().map(|view| view.bytes.len()).min();
    let longest = leaf.views.iter().map(|view| view.bytes.len()).max();
    // Something is left after the cut, in one view at least.
    let room = shortest.unwrap_or(0);
    let room = room.min(longest.unwrap_or(0).saturating_sub(1));
    if room > MAX_CUT {
        reached.at(&CUT);
    }
    let most = room.min(MAX_CUT);
    let fixed = matches!(leaf.reach, Reach::Fixed(_));
    let draft = |first: usize| {
        let firsts = seen.counts(|bytes| &bytes[..first]);
        let apart = shape::bytes(first as u64);
        let apart = match fixed {
            true => keeps(leaf, apart, first as u64),
            false => shape::when_room(apart, first as u64),
        };
        Draft {
            words: format!("its first {first} bytes apart"),
            change: Change::Parts(then_rest(leaf, vec![apart], first)),
            after: firsts.bits() + seen.bits_without(&firsts),
            determines: 0.0,
            claims: None,
            signed: Signed::default(),
            shown: None,
        }
    };
    (1..=most).map(draft).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::testing;
    use crate::views::Sums;

    #[test]
    fn a_cut_that_could_be_made_further_in_than_the_bound_is_counted() {
        let sums = Sums::of(&[]);
        let cuts = |bytes: &[u8]| {
            let mut leaf = testing::body(bytes);
            leaf.reach = Reach::ToEnd;
            let mut reached = Reached::default();
            let drafts = cut(&Seen::new(&leaf, &sums), &mut reached);
            (drafts.len(), reached.of("cut"))
        };
        // One byte is left after the last cut: no cut is left out.
        assert_eq!(cuts(&[0; 4]), (3, 0));
        assert_eq!(cuts(&[0; MAX_CUT + 1]), (MAX_CUT, 0));
        // One cut more could be made.
        assert_eq!(cuts(&[0; MAX_CUT + 2]), (MAX_CUT, 1));
        assert_eq!(cuts(&[0; 300]), (MAX_CUT, 1));
    }
}
