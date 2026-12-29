//! An instance that joins the bytes of the elements of a list, in a file
//! that is made: the elements say these bytes, and it stands nowhere.

use super::Maker;
use crate::computed::At;

impl Maker<'_, '_> {
    /// Keeps what is given of an instance that joins as what follows from
    /// the rest: each value that holds no other, so that the one that is
    /// not what the elements make is told by its name.
    pub(super) fn follows_from_what_it_joins(&mut self, given: Option<At>) {
        let mut left: Vec<At> = given.into_iter().collect();
        while let Some(at) = left.pop() {
            let held = self.values.source().held(at);
            match held.is_empty() {
                true => drop(self.computed.insert(at)),
                false => left.extend(held.iter()),
            }
        }
    }
}
