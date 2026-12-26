//! What a plan records of the instances that an element of an array shares
//! with the structure that has it. What is read is held against Kaitai in
//! the tests of the engines.

use trame_testing::lowering::{lowered, recorded};

/// What an element keeps of an instance is not its own: it is recorded once,
/// by the structure that has it.
#[test]
fn what_is_shared_is_recorded_by_the_type_that_has_it() {
    let lowered = lowered(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: p, repeat: expr, repeat-expr: 3}]
instances: {j: {value: x.size}, k: {value: n * 2}}
types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: 'a > 9 and _parent.j == 1 and _parent.k > 1 and _parent.x[0].v > 1'}], instances: {v: {value: a + 1}}}}
",
    );
    let numbers = recorded(&lowered, &[1, 1, 10, 2, 3]);
    assert_eq!(numbers, "t::p/v 2, t::p/v 11, t::p/v 4, t/j 1, t/k 2");
}
