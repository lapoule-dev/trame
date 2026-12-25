//! The rounds of a repetition that goes on until a condition holds.
//!
//! A slot says whether there is one more round: 1 before the first, then
//! whether the condition does not hold of the element that was just read. A
//! round may take no byte, as a string that ends before a byte that is not
//! taken: it is an element as any other, and what ends the rounds is the
//! condition alone. Rounds without end are an error, as any run that takes
//! too many steps is; Kaitai goes on for ever.

use crate::plan::build::{as_long_as, set, slot};
use crate::plan::{Num, Op};

/// Reads the elements of a field until one makes `ended` hold. `one` reads
/// an element and works out what `ended` needs. `counter` counts the
/// elements read, and `more` is a slot for whether there is one more. The
/// first operation comes before the field, the other one inside it.
pub(super) fn rounds_until(
    more: usize,
    mut one: Vec<Op>,
    ended: Num,
    counter: Option<usize>,
) -> [Op; 2] {
    one.push(set(more, ended.is(0)));
    one.extend(counter.map(|counter| set(counter, slot(counter) + 1)));
    [set(more, 1), as_long_as(slot(more), Op::Seq(one))]
}
