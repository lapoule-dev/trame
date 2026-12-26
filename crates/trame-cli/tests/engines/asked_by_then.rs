//! Instances that depend on where the stream stands, asked for in their turn
//! by one that is computed, before the bytes of another ask for them. The
//! values are those of Kaitai's reader in Python, and what is not worked out
//! is told: `k` here is where Kaitai first asked for it.

use trame_testing::engines::reads;

#[test]
fn what_one_asked_for_in_its_turn_is_not_asked_for_from_the_bytes() {
    // `k` is of where the sequence ended, and not of where `i` is read.
    reads(
        r#"
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: k + 1}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: k + 1}, i: {pos: 1, size: 2, process: xor(k)}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0103"}
        # not computed: ['k2 (t/k2)', 'k (t/k)', 'k3 (t/k3)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: k3 + 1}, i: {pos: 1, size: k}, k: {value: _io.pos}, k3: {value: k * 2}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: "k > 1 ? a : b"}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: "[a, k]"}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: "k / (a - 2)"}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: k.to_s}, i: {pos: 1, type: u1, repeat: expr, repeat-expr: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":[3,1]}
        # not computed: ['k3 (t/k3)', 'k (t/k)', 'k2 (t/k2)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k3: {value: k2.length}, i: {pos: 1, size: k}, k: {value: _io.pos}, k2: {value: k.to_s}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        "#,
    );
}

#[test]
fn whether_one_asked_for_it_is_what_the_file_says() {
    // Where nothing did, `k` is of where `i` is read.
    reads(
        r#"
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: "a == 2 ? k : 1"}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        # not computed: ['k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: "a == 3 ? k : 1"}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"k2":1,"i":"03"}
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: k, if: a == 2}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        # not computed: ['k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: k, if: a == 3}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"03"}
        # not computed: ['k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: a == 3 and k > 1}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"k2":false,"i":"03"}
        # not computed: ['k3 (t/k3)', 'k (t/k)', 'k2 (t/k2)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k3: {value: k2, if: a == 2}, i: {pos: 1, size: k}, k: {value: _io.pos}, k2: {value: k + 1}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"0301"}
        "#,
    );
}

#[test]
fn what_nothing_asked_for_is_asked_for_from_the_bytes() {
    // `i` comes before what asks for `k`, or nothing does.
    reads(
        r#"
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {i: {pos: 1, size: k}, k2: {value: k + 1}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"i":"03"}
        # not computed: ['k (t/k)']
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {k2: {value: a + 1}, i: {pos: 1, size: k}, k: {value: _io.pos}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"b":3,"k2":3,"i":"03"}
        # not computed: ['k (t/k)']
        seq: [{id: a, type: u1}, {id: x, type: s}, {id: b, type: u1}], instances: {i: {pos: 1, size: k}, k: {value: _io.pos}}, types: {s: {seq: [{id: c, type: u1}], instances: {v: {value: c + 1}}}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"x":{"c":3,"v":4},"b":1,"i":"03"}
        # not computed: ['k (t/k)']
        seq: [{id: a, type: u1}, {id: x, type: s}, {id: b, type: u1}], instances: {i: {pos: 1, size: k}, x2: {pos: 0, type: s}, k: {value: _io.pos}}, types: {s: {seq: [{id: c, type: u1}], instances: {v: {value: c}}}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"x":{"c":3,"v":3},"b":1,"i":"03","x2":{"c":2,"v":2}}
        "#,
    );
}

#[test]
fn what_a_structure_asks_for_changes_nothing_where_one_is_sure_to() {
    // Whether `x` asked for `k` or not, `k2` did before `i` is read.
    reads(
        r#"
        # not computed: ['x/v (t::s/v)', 'k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: x, type: s}, {id: b, type: u1}], instances: {k2: {value: k}, i: {pos: 1, size: k}, k: {value: _io.pos}}, types: {s: {seq: [{id: c, type: u1}], instances: {v: {value: _parent.k}}}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"x":{"c":3},"b":1,"i":"030105"}
        # not computed: ['k2 (t/k2)', 'k (t/k)']
        seq: [{id: a, type: u1}, {id: x, type: s}, {id: b, type: u1}], instances: {k2: {value: k}, i: {pos: 1, size: k}, k: {value: _io.pos}}, types: {s: {seq: [{id: c, type: u1}], instances: {v: {value: _root.k, if: c == 9}}}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"x":{"c":3},"b":1,"i":"030105"}
        # So did the sequence here, before `x` could.
        seq: [{id: a, type: u1}, {id: x, type: s}, {id: b, type: u1, if: k > 0}], instances: {i: {pos: 1, size: k}, k: {value: _io.pos}}, types: {s: {seq: [{id: c, type: u1}], instances: {v: {value: _parent.k}}}} => 02 03 01 05 04 06 07 08 09 0a => {"a":2,"x":{"c":3,"v":2},"b":1,"i":"0301","k":2}
        "#,
    );
}
