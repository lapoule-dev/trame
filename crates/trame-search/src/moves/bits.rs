//! The bits: two fields of bits in the place of a leaf of one byte or two.
//!
//! A leaf of one byte or two, plain bytes or a number, becomes two fields
//! of bits, cut where the two cost least, when they cost less than the
//! leaf does now. A field of bits may be cut again. Whatever is cut, the
//! fields of bits that are next to each other are [`MAX_BITS_ROW`] in a
//! row at most. It claims nothing, but on a field that is there when there
//! is room for it: the first field of bits keeps that condition and the
//! second cannot, so the two claim that the field is there. It leaves a
//! leaf that a field reads as it is.

use crate::moves::{Bound, Change, Draft, Move, Reached, Says, Seen, whole_bits};
use crate::outline::Signed;
use crate::shape::{self, Reach};
use crate::views::Is;

/// The most fields of bits in a row: a field is not cut where the row
/// that its two fields would be in has more. [`Reached`] counts, as
/// `bits`, the fields that were not cut for that, and that would cost less
/// once cut.
pub const MAX_BITS_ROW: usize = 8;

pub(crate) const ROW: Bound = Bound {
    name: "max_bits_row",
    most: MAX_BITS_ROW,
    reached: "bits",
};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    /// A number or bits that a move made is a leaf still for this one.
    fn takes(&self, _is: Is) -> bool {
        true
    }

    fn bounds(&self) -> &'static [Bound] {
        &[ROW]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        bits(seen, reached)
    }
}

/// Two fields of bits in the place of a leaf of one byte or two, or of a
/// field of bits: cut where the two cost least, when that is less than the
/// leaf costs now. Not on a leaf that a field reads.
fn bits(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    if leaf.cases > 0 {
        return Vec::new();
    }
    let width = leaf.views.first().map_or(0, |view| view.bytes.len());
    let same = leaf.views.iter().all(|view| view.bytes.len() == width);
    let small = same && matches!(width, 1 | 2);
    let (is, all) = match leaf.context.is {
        Is::Bytes if small && matches!(leaf.reach, Reach::Fixed(_)) => {
            (Is::Bytes, 8 * width as u32)
        }
        Is::Number(_) if small => (Is::Bytes, 8 * width as u32),
        Is::Bits { width, .. } if width >= 2 => (leaf.context.is, u32::from(width)),
        Is::Bytes | Is::Number(_) | Is::Bits { .. } => return Vec::new(),
    };
    // The row once it is cut: one field more where it is one of bits
    // already, two where it is bytes or a number, next to a row.
    let more = match leaf.context.is {
        Is::Bits { .. } => 1,
        Is::Bytes | Is::Number(_) => 2,
    };
    let values: Option<Vec<u64>> = leaf.views.iter().map(|view| is.value(view.bytes)).collect();
    let Some(values) = values else {
        return Vec::new();
    };
    let cost = |first: u32| {
        let low = all - first;
        let highs = values.iter().map(|value| value >> low);
        let lows = values.iter().map(|value| value & ((1u64 << low) - 1));
        (whole_bits(highs, first) + whole_bits(lows, low), first)
    };
    let least = (1..all)
        .map(cost)
        .min_by(|one, other| one.0.total_cmp(&other.0));
    let Some((after, first)) = least.filter(|(after, _)| *after < seen.now()) else {
        return Vec::new();
    };
    if leaf.context.row + more > MAX_BITS_ROW {
        reached.at(&ROW);
        return Vec::new();
    }
    // The first keeps the condition of the field. The second has none:
    // the writer could not make again bits that are there when there is
    // room for their byte, which the first took. So where the field is
    // there when there is room, the two claim that it is there.
    let fields = vec![shape::bits(first as u8), shape::bits((all - first) as u8)];
    let plain = !matches!(leaf.context.is, Is::Bits { .. });
    vec![Draft {
        words: format!("{first} bits and {} bits", all - first),
        change: Change::Fields(fields),
        after,
        determines: 0.0,
        claims: (plain && leaf.room).then_some(Says::There),
        signed: Signed::default(),
        shown: None,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Place;
    use crate::views::{Context, Leaf, Sums, View};

    #[test]
    fn bits_in_a_row_of_as_many_as_the_bound_are_not_cut_again() {
        // Four bits of two fields of two values each, in the high half of
        // one byte, seen sixty times.
        let high = |at: u8| [0b01u8, 0b11][usize::from(at % 2)];
        let low = |at: u8| [0b01u8, 0b10][usize::from(at / 2 % 2)];
        let files: Vec<[u8; 1]> = (0..60).map(|at| [(high(at) << 2 | low(at)) << 4]).collect();
        let slices: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        let sums = Sums::of(&slices);
        let views = slices.iter().enumerate().map(|(file, bytes)| View {
            file,
            start: 0,
            bytes,
            tag: None,
        });
        let mut leaf = Leaf {
            path: "null/f0".into(),
            place: Place {
                types: Vec::new(),
                attr: 0,
            },
            reach: Reach::Fixed(0),
            room: false,
            tag: None,
            cases: 0,
            context: Context {
                is: Is::Bits { taken: 0, width: 4 },
                row: MAX_BITS_ROW - 1,
                ..Context::default()
            },
            determined: 0.0,
            two_places: false,
            views: views.collect(),
        };
        let mut reached = Reached::default();
        let cut = |leaf: &Leaf, reached: &mut Reached| {
            let drafts = bits(&Seen::new(leaf, &sums), reached);
            let words = drafts.into_iter().map(|draft| draft.words);
            words.collect::<Vec<String>>()
        };
        assert_eq!(cut(&leaf, &mut reached).len(), 1);
        assert_eq!(reached.of("bits"), 0);
        leaf.context.row = MAX_BITS_ROW;
        assert_eq!(cut(&leaf, &mut reached), [""; 0]);
        assert_eq!(reached.of("bits"), 1);
        // Values that cost no less once cut lose nothing to the bound: it
        // is not counted.
        leaf.views.truncate(1);
        assert_eq!(cut(&leaf, &mut reached), [""; 0]);
        assert_eq!(reached.of("bits"), 1);
    }
}
