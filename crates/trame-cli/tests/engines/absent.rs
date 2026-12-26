//! Instances whose `if` says no: Kaitai has nothing there. It is equal to no
//! value, and a condition that does not hold; nothing is made of it.
//!
//! The data is what the compiler of Kaitai and its Python runtime give for
//! the same descriptions and bytes, but for the parameters, which the data
//! does not have.

use trame_testing::engines::reads;

#[test]
fn what_is_nothing_is_equal_to_nothing_else() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j == 2}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => {"a":1}
        => 09 05 => {"a":9,"z":5,"j":2}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j != 2}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => {"a":1,"z":5}
        => 09 05 => {"a":9,"j":2}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j == 0}], instances: {j: {pos: 1, type: u1, if: a == 9}}
            => 01 05 => {"a":1}
        => 09 00 => {"a":9,"z":0,"j":0}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j == k}], instances: {j: {value: 2, if: a == 9}, k: {value: a, if: a > 8}}
            => 01 05 => {"a":1,"z":5}
        => 09 05 => {"a":9,"j":2,"k":9}
        "#,
    );
}

#[test]
fn what_is_nothing_is_a_condition_that_does_not_hold() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j}], instances: {j: {value: true, if: a == 9}}
            => 01 05 => {"a":1}
        => 09 05 => {"a":9,"z":5,"j":true}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: not j}], instances: {j: {value: true, if: a == 9}}
            => 01 05 => {"a":1,"z":5}
        => 09 05 => {"a":9,"j":true}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j or a == 1}], instances: {j: {value: true, if: a == 9}}
            => 01 05 => {"a":1,"z":5}
        => 02 05 => {"a":2}
        seq: [{id: a, type: u1}, {id: z, size: 'j ? 1 : 0'}], instances: {j: {value: true, if: a == 9}}
            => 01 05 => {"a":1,"z":""}
        => 09 05 => {"a":9,"z":"05","j":true}
        "#,
    );
}

#[test]
fn nothing_is_made_of_what_is_nothing() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j < 3}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => no match
        => 09 05 => {"a":9,"z":5,"j":2}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: j + 1 == 3}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => no match
        => 09 05 => {"a":9,"z":5,"j":2}
        seq: [{id: a, type: u1}, {id: z, size: j}], instances: {j: {value: 1, if: a == 9}}
            => 01 05 => no match
        => 09 05 => {"a":9,"z":"05","j":1}
        seq: [{id: a, type: u1}, {id: z, type: u1, repeat: expr, repeat-expr: j}], instances: {j: {value: 1, if: a == 9}}
            => 01 05 => no match
        => 09 05 => {"a":9,"z":[5],"j":1}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: a == 9 and j < 3}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => {"a":1}
        => 09 05 => {"a":9,"z":5,"j":2}
        seq: [{id: a, type: u1}, {id: z, type: {switch-on: j, cases: {0: u2be, 2: u1, _: b1}}}], instances: {j: {value: 2, if: a == 9}}
            => 01 8500 => {"a":1,"z":true}
        => 09 8500 => {"a":9,"z":133,"j":2}
        seq: [{id: a, type: u1}, {id: z, type: u1, valid: {min: j}}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => no match
        => 09 05 => {"a":9,"z":5,"j":2}
        "#,
    );
}

/// Through a computed instance, a list, a parameter, and from another
/// structure.
#[test]
fn it_is_handed_as_a_value_is() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: z, type: u1, if: k == 2}], instances: {j: {value: 2, if: a == 9}, k: {value: j}}
            => 01 05 => {"a":1}
        => 09 05 => {"a":9,"z":5,"j":2,"k":2}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: '[j, 300][a - 1] == 300'}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => {"a":1}
        => 02 05 => {"a":2,"z":5}
        seq: [{id: a, type: u1}, {id: z, type: u1, if: '[j, 300].last == 300'}], instances: {j: {value: 2, if: a == 9}}
            => 01 05 => {"a":1,"z":5}
        => 09 05 => {"a":9,"z":5,"j":2}
        seq: [{id: a, type: u1}, {id: x, type: p(j)}], instances: {j: {value: 2, if: a == 9}}, types: {p: {params: [{id: q, type: u1}], seq: [{id: z, type: u1, if: q == 2}]}}
            => 01 05 => {"a":1,"x":{}}
        => 09 05 => {"a":9,"x":{"z":5},"j":2}
        seq: [{id: a, type: u1}, {id: x, type: p(j)}], instances: {j: {value: 2, if: a == 9}}, types: {p: {params: [{id: q, type: u1}], seq: [{id: z, size: q}]}}
            => 01 05 => no match
        => 09 0506 => {"a":9,"x":{"z":"0506"},"j":2}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.j != 2}], types: {p: {seq: [{id: a, type: u1}], instances: {j: {value: 2, if: a == 9}}}}
            => 01 05 => {"x":{"a":1},"z":5}
        => 09 05 => {"x":{"a":9,"j":2}}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.j != 2}], types: {p: {seq: [{id: a, type: u1}], instances: {j: {value: a + 1, if: a == 9}}}}
            => 01 05 => {"x":{"a":1},"z":5}
        => 09 05 => {"x":{"a":9,"j":10},"z":5}
        seq: [{id: a, type: u1}, {id: x, type: p(a)}, {id: z, type: u1, if: x.j != 2}], types: {p: {params: [{id: q, type: u8}], instances: {j: {value: q + 1, if: q == 9}}}}
            => 01 05 => {"a":1,"x":{},"z":5}
        => 09 05 => {"a":9,"x":{"j":10},"z":5}
        "#,
    );
}

/// Kaitai keeps nothing of one that says no. One that stands for it is kept:
/// `k` is nothing, though what it stands for is there by then. The data does
/// not say of what is computed when it was asked for: `j` of the first row
/// is told as not known.
#[test]
fn one_that_said_no_is_asked_for_again() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: b, type: u1, if: j == 5}, {id: c, type: u1}, {id: z, type: u1, if: j == 5}], instances: {j: {value: 5, if: _io.pos == 2}}
            => 01 02 03 04 => {"a":1,"c":2,"z":3}
        seq: [{id: a, type: u1}, {id: b, type: u1, if: j == 2}, {id: c, type: u1}, {id: z, type: u1, if: j == 2}], instances: {j: {pos: 1, type: u1, if: _io.pos == 2}}
            => 01 02 03 04 => {"a":1,"c":2,"z":3,"j":2}
        seq: [{id: a, type: u1}, {id: b, type: u1, if: k == 2}, {id: c, type: u1}, {id: z, type: u1, if: k == 2}], instances: {j: {pos: 1, type: u1, if: _io.pos == 2}, k: {value: j}}
            => 01 02 03 04 => {"a":1,"c":2,"j":2}
        seq: [{id: a, type: u1}, {id: b, type: u1, if: a == 7 and k == 5}, {id: c, type: u1}, {id: z, type: u1, if: k != 1}], instances: {j: {pos: 1, type: u1, if: _io.pos == 2}, k: {value: j}}
            => 07 05 03 04 => {"a":7,"c":5,"z":3}
        "#,
    );
}

/// The data does as the run where something is made of one, and leaves out
/// what is made of an instance that could not be read, and of a field that
/// was not.
#[test]
fn the_data_has_what_is_made_of_one() {
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: y, size: 2}], instances: {l: {value: '[1, 2]', if: n == 1}, v: {value: 'l == [1, 2]'}, w: {value: 'l != y'}, e: {value: 'l == l'}, f: {value: '[1, 2] == l'}, r: {pos: 1, size: 2, if: n == 1}, g: {value: 'r == l'}, h: {value: 'r == y'}}
            => 01 01 02 => {"n":1,"y":"0102","l":"0102","v":true,"w":false,"e":true,"f":true,"r":"0102","g":true,"h":true}
        => 02 01 02 => {"n":2,"y":"0102","v":false,"w":true,"e":true,"f":false,"g":true,"h":false}
        seq: [{id: n, type: u1}], instances: {j: {value: 5, if: n == 1}, s: {value: '"a"', if: n == 1}, v: {value: 'j == 5'}, w: {value: 'j != 5'}, e: {value: 's == "a"'}, f: {value: '"b" != s'}, g: {value: 'v == w'}, h: {value: 'j + 1'}, i: {value: 'j < 6'}}
            => 01 => {"n":1,"j":5,"s":"a","v":true,"w":false,"e":true,"f":true,"g":false,"h":6,"i":true}
        => 02 => {"n":2,"v":false,"w":true,"e":false,"f":true,"g":false}
        seq: [{id: n, type: u1}], instances: {b: {value: 'n == 1', if: n < 3}, v: {value: 'not b'}, w: {value: 'b and n == 3'}, e: {value: 'b or n == 3'}, f: {value: 'n == 3 or b'}, g: {value: 'b ? 1 : 2'}, h: {value: '(n > 0 and b) == false'}, i: {value: '6', if: b}, k: {value: 'n == 4 or b'}}
            => 01 => {"n":1,"b":true,"v":false,"w":false,"e":true,"f":true,"g":1,"h":false,"i":6,"k":true}
        => 02 => {"n":2,"b":false,"v":true,"w":false,"e":false,"f":false,"g":2,"h":true,"k":false}
        => 03 => {"n":3,"v":true,"e":true,"f":true,"g":2,"h":false}
        seq: [{id: n, type: u1}], instances: {r: {pos: 50, type: u1, if: n == 1}, v: {value: 'r == 5'}, w: {value: 'r != 5'}, c: {value: 'n == 1 ? r : 5'}, e: {value: 'c == 5'}}
            => 01 => {"n":1}
        => 02 => {"n":2,"v":false,"w":true,"c":5,"e":true}
        seq: [{id: n, type: u1}, {id: x, type: u1, if: n == 1}], instances: {j: {value: 5, if: n == 1}, v: {value: 'x == 5'}, w: {value: 'x == j'}, e: {value: 'j == x'}}
            => 01 05 => {"n":1,"x":5,"j":5,"v":true,"w":true,"e":true}
        => 02 => {"n":2}
        seq: [{id: n, type: u1}], instances: {b: {value: 'n == 1', if: n < 3}, i: {value: '6', if: b}, v: {value: 'i == 6'}}
            => 01 => {"n":1,"b":true,"i":6,"v":true}
        => 02 => {"n":2,"b":false,"v":false}
        => 05 => {"n":5,"v":false}
        "#,
    );
}

/// What is read by a choice that takes no case is nothing too.
#[test]
fn an_instance_whose_choice_takes_no_case_is_nothing() {
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: r != n}], instances: {r: {pos: 0, type: {switch-on: n, cases: {1: u1, 2: u1}}}, v: {value: 'r == n'}}
            => 01 05 => {"n":1,"r":1,"v":true}
        => 00 05 => {"n":0,"z":5,"v":false}
        => 03 05 => {"n":3,"z":5,"v":false}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: r == 0}], instances: {r: {pos: 0, type: {switch-on: n, cases: {1: u1, 0: u1}}, if: n < 9}}
            => 00 05 => {"n":0,"z":5,"r":0}
        => 03 05 => {"n":3}
        => 09 05 => {"n":9}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: r == 0}], instances: {r: {pos: 0, type: {switch-on: n, cases: {1: u1, _: u2le}}}}
            => 00 00 => {"n":0,"z":0,"r":0}
        => 01 00 => {"n":1,"r":1}
        seq: [{id: n, type: u1}, {id: o, type: p(r), if: n < 9}], instances: {r: {pos: 0, type: {switch-on: n, cases: {1: u1, 0: u1}}, if: n < 9}}, types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1, if: i == 0}, {id: b, type: u1}]}}
            => 00 05 06 => {"n":0,"o":{"a":5,"b":6},"r":0}
        => 03 05 => {"n":3,"o":{"b":5}}
        => 01 05 => {"n":1,"o":{"b":5},"r":1}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: a.size == 0}], instances: {a: {pos: 1, type: {switch-on: n, cases: {1: u1}}, repeat: expr, repeat-expr: 1}}
            => 03 05 => {"n":3,"z":5,"a":[]}
        => 01 05 => {"n":1,"a":[5]}
        seq: [{id: n, type: u1}, {id: z, size: r}], instances: {r: {pos: 0, type: {switch-on: n, cases: {1: u1}}}}
            => 01 05 => {"n":1,"z":"05","r":1}
        => 00 05 => no match
        seq: [{id: n, type: u1}, {id: o, type: p(r)}], instances: {r: {pos: 0, type: {switch-on: n, cases: {1: u1}}}}, types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: b, type: u1, if: i == 0}], instances: {v: {value: i}, w: {value: 'i != 1'}}}}
            => 01 05 => {"n":1,"o":{"a":5,"v":1,"w":false},"r":1}
        => 00 05 => {"n":0,"o":{"a":5,"w":true}}
        "#,
    );
}

/// What a structure was handed is not known in the end where it was one that
/// may have been nothing by then: it is told, and Kaitai has `false`.
#[test]
fn what_was_handed_too_early_is_not_in_the_data() {
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: o, type: p(r)}, {id: y, size: 2}], instances: {r: {pos: 0, type: u1, if: _io.pos > 2}, q: {pos: 0, type: p(r)}}, types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}], instances: {w: {value: 'i == 1'}}}}
            => 01 02 03 04 => {"n":1,"o":{"a":2},"y":"0304","r":1,"q":{"a":1,"w":true}}
        "#,
    );
}
