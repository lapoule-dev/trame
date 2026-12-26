//! The bounds of a run that what is only tried may pass.

use super::Op;

/// A bound of a run past which [`Op::Tried`] goes on. The number of fields
/// ([`MAX_FIELDS`](super::MAX_FIELDS)) is not one: what holds the most a
/// machine can hold has no room to go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// How deep operations nest: [`Error::TooDeep`](super::Error::TooDeep).
    Depth,
    /// The steps: [`Error::TooManySteps`](super::Error::TooManySteps).
    Steps,
    /// What the streams hold:
    /// [`Error::TooMuchDecoded`](super::Error::TooMuchDecoded).
    Decoded,
    /// That of what reads a type that is not in the plan, which gave up, or
    /// of a function that is handed what is not known yet:
    /// [`Broken::gave_up`](super::Broken::gave_up).
    Reader,
}

impl Bound {
    /// All of them, in the order in which [`Op::Tried`] has an operation
    /// for each.
    pub const ALL: [Bound; 4] = [Bound::Depth, Bound::Steps, Bound::Decoded, Bound::Reader];

    /// The operation of an [`Op::Tried`] for this bound.
    pub fn of(self, past: &[Op; 4]) -> &Op {
        &past[self as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::build::skip;

    #[test]
    fn each_bound_has_its_own_operation() {
        let past = [skip(0), skip(1), skip(2), skip(3)];
        for (place, bound) in Bound::ALL.into_iter().enumerate() {
            assert_eq!(bound.of(&past), &skip(place as i64));
        }
    }
}
