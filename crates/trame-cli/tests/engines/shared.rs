//! Computed instances that depend on when they are asked for, and that an
//! element of an array may be the first to ask for.
//!
//! The data is what the compiler of Kaitai and its Python runtime give for
//! the same descriptions and bytes, but for the parameters, which the data
//! does not have, and for the instances of the elements that the data tells
//! it does not know.

use trame_core::lower::MAX_SHARED;
use trame_testing::engines::reads;
use trame_testing::lowering::{numbered, refused, refuses};

const STILL: &str =
    "expr/array that is still being read, for a value worked out when it is asked for";

#[test]
fn an_instance_is_what_it_was_for_the_first_that_asked() {
    reads(
        r#"
        seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: 'x[2].c == 119'}], types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i == 2 and _parent.x[0].m == 2'}], instances: {m: {value: _parent.x.size}}}}
            => 7a 79 78 77 7a => {"x":[{"a":122},{"a":121},{"a":120,"c":119}],"z":122}
        seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: 'x[2].c == 119'}], types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i > 0 and _parent.x.first.m == 1'}], instances: {m: {value: _parent.x.size}}}}
            => 7a 79 78 76 77 7a => {"x":[{"a":122},{"a":121,"c":120},{"a":118,"c":119}],"z":122}
        seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: 'x[1].m > 5'}], types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i == 2 and _parent.x[1].m > a'}], instances: {m: {value: _io.pos + a}}}}
            => 01 02 03 04 05 => {"x":[{"a":1},{"a":2},{"a":3,"c":4}]}
        => 01 02 09 04 05 => {"x":[{"a":1},{"a":2},{"a":9}]}
        seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: j == 1}], instances: {j: {value: x.size}}, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: 'a > 9 and _parent.j == 1'}]}}
            => 01 02 03 04 => {"x":[{"a":1},{"a":2},{"a":3}],"j":3}
        => 01 0a 0b 0c 0d 0e => {"x":[{"a":1},{"a":10,"b":11},{"a":12,"b":13}],"z":14,"j":1}
        => 0a 0b 0c 0d => {"x":[{"a":10},{"a":11},{"a":12}],"j":0}
        => 01 02 0a 03 => {"x":[{"a":1},{"a":2},{"a":10}],"j":2}
        seq: [{id: x, type: p, repeat: until, repeat-until: 'x.size == 3 or x.size == 2 and j == 4'}, {id: z, type: u1, if: j > 2}], instances: {j: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1}, {id: b, size: 'a > 9 ? _root.j : 1'}]}}
            => 01 02 03 04 05 06 => {"x":[{"a":1,"b":"02"},{"a":3,"b":"04"}],"z":5,"j":4}
        => 01 02 0a 03 04 05 06 07 => no match
        => 0a 01 02 03 04 05 06 => {"x":[{"a":10,"b":"01"},{"a":2,"b":"03"},{"a":4,"b":"05"}],"j":1}
        seq: [{id: s, type: q, repeat: expr, repeat-expr: 2}], types: {q: {seq: [{id: x, type: p, repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: j != 1}], instances: {j: {value: x.size}}}, p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: 'a > 9 and _parent.j == 1'}]}}
            => 01 0a 05 0a 0b 06 0c => {"s":[{"x":[{"a":1},{"a":10,"b":5}],"j":1},{"x":[{"a":10},{"a":11}],"z":6,"j":0}]}
        => 0a 0b 07 01 0a 05 06 => {"s":[{"x":[{"a":10},{"a":11}],"z":7,"j":0},{"x":[{"a":1},{"a":10,"b":5}],"j":1}]}
        seq: [{id: n, type: u1}, {id: x, type: p(_index), repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: 'x[1].m == 11'}], types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, valid: {expr: 'i < 2 or _parent.x[1].m > _parent.n'}}], instances: {m: {value: a + _parent.n + _parent.x.size}}}}
            => 07 01 02 02 03 03 04 05 => {"n":7,"x":[{"a":1,"c":2},{"a":2,"c":3},{"a":3,"c":4}],"z":5}
        => 01 01 02 08 03 03 04 05 => {"n":1,"x":[{"a":1,"c":2},{"a":8,"c":3},{"a":3,"c":4}],"z":5}
        seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 2}, {id: z, type: u1}], types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: 'a > 9 and _parent.x[1].m == 2'}], instances: {m: {value: _parent.x.size}}}}
            => 01 02 03 => {"x":[{"a":1},{"a":2}],"z":3}
        => 01 0a 03 => no match
        => 0a 02 03 => no match
        seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}, {id: y, type: p}], instances: {j: {value: x.size}}, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: 'a > 9 and _parent.j == 1'}]}}
            => 01 02 03 0a 04 => {"x":[{"a":1},{"a":2},{"a":3}],"y":{"a":10},"j":3}
        => 01 0a 02 03 0a 04 => {"x":[{"a":1},{"a":10,"b":2},{"a":3}],"y":{"a":10,"b":4},"j":1}
        seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}, {id: z, type: u1}], instances: {j: {value: x.last.a}}, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: 'a > 9 and _parent.j == 1'}]}}
            => 01 02 03 0a 04 => {"x":[{"a":1},{"a":2},{"a":3}],"z":10}
        => 01 0a 02 03 05 04 => {"x":[{"a":1},{"a":10,"b":2},{"a":3}],"z":5}
        "#,
    );
}

/// What would have to be known elsewhere is refused by name.
#[test]
fn an_instance_that_others_ask_for_is_not_shared() {
    refuses(
        "
meta: {id: t}
seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}, {id: y, type: r}]
instances: {j: {value: x.size}}
types:
  p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: _parent.j == 1}]}
  r: $
",
        &"
        {seq: [{id: a, type: u1}]} => lowered
        {seq: [{id: a, type: u1, if: _parent.j == 3}]} => t/x: STILL
        {seq: [{id: a, type: u1}], instances: {v: {value: _parent.j}}} => t/x: STILL
        "
        .replace("STILL", STILL),
    );
    refuses(
        "
meta: {id: t}
seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}]
instances: {j: {value: x.size}, k: {value: x.size, if: x.size > 1}, s: {value: x.size.to_s}}
types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: $}]}}
",
        &"
        # Kaitai asks again for one whose `if` said no.
        _parent.k == 2 => t/x: STILL
        # It is no number.
        _parent.s == '1' => t/x: STILL
        "
        .replace("STILL", STILL),
    );
}

/// Nor is one where the type that asks for it is read in another way, or
/// where it is made of where another stream stands.
#[test]
fn a_type_that_is_not_read_by_the_sequence_alone_shares_nothing() {
    refuses(
        "{meta: {id: t}, $, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: _parent.j == 1}]}}}",
        &"
        seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}], instances: {j: {value: x.size}, y: {pos: 0, type: p}} => t/x: STILL
        seq: [{id: x, type: p, size: 2, repeat: expr, repeat-expr: 3}], instances: {j: {value: x.size}} => lowered
        seq: [{id: x, type: p, size: 2, repeat: expr, repeat-expr: 3}], instances: {j: {value: _io.pos}} => t/x: type/arguments that ask first for an instance that depends on where the stream is
        "
        .replace("STILL", STILL),
    );
}

/// Each value that is shared is looked for through the whole library, so
/// there are so many of them at most.
#[test]
fn so_many_instances_are_shared_at_most() {
    let of = |count: usize| {
        let seq = numbered(0..count, ", ", "{id: s#, type: q#}");
        let types = numbered(
            0..count,
            "",
            "
  q#: {seq: [{id: x, type: p#, repeat: expr, repeat-expr: 3}], instances: {j: {value: x.size}}}
  p#: {seq: [{id: a, type: u1}, {id: b, type: u1, if: _parent.j == 1}]}",
        );
        refused(&format!("meta: {{id: t}}\nseq: [{seq}]\ntypes:{types}\n"))
    };
    assert_eq!(of(MAX_SHARED), ["lowered"]);
    let refused = of(MAX_SHARED + 1);
    let named = |one: &String| one.ends_with(STILL);
    assert!(refused.iter().all(named), "{refused:?}");
    assert_eq!(refused.len(), MAX_SHARED + 1);
}
