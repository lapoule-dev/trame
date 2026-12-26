//! A cast to a type that is handed values of several sorts, where the file
//! says which of the types that are written for it was read: by every engine.
//! The data in the tables is what the reader that Kaitai's compiler writes
//! gives.

use trame_testing::engines::read;
use trame_testing::lowering::{refused, refuses};
use trame_testing::tables::{bytes, table};

const SORTS: &str = "expr/cast to a type that is handed values of several sorts";

/// A description with this inside, and these types.
fn described(inside: &str) -> String {
    let types = r#"
  one: {seq: [{id: a, type: u1}]},
  sub: {seq: [{id: s, type: u1}]},
  taker: {params: [{id: p, type: any}], seq: [{id: len, type: u1}, {id: sub, type: sub}, {id: arr, type: u1, repeat: expr, repeat-expr: 2}], instances: {ln: {value: len + 1}}},
  given: {params: [{id: q, type: struct}], seq: [{id: v, type: u1, if: q.as<taker>.len == 1}]},
  hold: {params: [{id: n, type: u1}], seq: [{id: q, type: u1}, {id: x, type: {switch-on: n + q, cases: {1: taker(5), 2: taker(n == 1), 3: 'taker("a")'}}}], instances: {y: {value: x.as<struct>}}}
"#;
    format!("{{meta: {{id: t, encoding: ASCII}}, {inside}, types: {{{types}}}}}")
}

#[test]
fn what_is_asked_of_a_structure_is_asked_of_the_type_that_was_read() {
    let rows = r#"
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: taker(5), 2: 'taker("a")', 3: one}}}, {id: z, size: x.as<taker>.len}]
            => 01 02 07 08 09 0a 0b => {"n":1,"x":{"len":2,"sub":{"s":7},"arr":[8,9],"ln":3},"z":"0a0b"}
        => 02 01 07 08 09 0a => {"n":2,"x":{"len":1,"sub":{"s":7},"arr":[8,9],"ln":2},"z":"0a"}
        => 03 01 07 08 09 0a => no match
        => 04 01 07 08 09 => no match
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: taker(5), _: 'taker("a")'}}}, {id: z, type: u1, if: 'x.as<taker>.sub.s == 7 and x.as<taker>.arr[n % 2] == 8'}, {id: y, size: x.as<taker>.ln}]
            => 01 01 07 09 08 05 04 03 => {"n":1,"x":{"len":1,"sub":{"s":7},"arr":[9,8],"ln":2},"z":5,"y":"0403"}
        => 02 00 07 08 09 05 04 => {"n":2,"x":{"len":0,"sub":{"s":7},"arr":[8,9],"ln":1},"z":5,"y":"04"}
        => 02 00 06 08 09 05 => {"n":2,"x":{"len":0,"sub":{"s":6},"arr":[8,9],"ln":1},"y":"05"}
        seq: [{id: n, type: u1}, {id: w, type: taker(n)}, {id: x, type: {switch-on: n, cases: {1: 'taker("a")', _: taker(5)}}}, {id: z, size: x.as<taker>.len}]
            => 01 02 03 04 05 01 07 08 09 0a => {"n":1,"w":{"len":2,"sub":{"s":3},"arr":[4,5],"ln":3},"x":{"len":1,"sub":{"s":7},"arr":[8,9],"ln":2},"z":"0a"}
        => 02 02 03 04 05 01 07 08 09 0a => {"n":2,"w":{"len":2,"sub":{"s":3},"arr":[4,5],"ln":3},"x":{"len":1,"sub":{"s":7},"arr":[8,9],"ln":2},"z":"0a"}
        seq: [{id: n, type: u1}, {id: k, type: u1}, {id: x, type: {switch-on: n, cases: {1: taker(5), k: 'taker("a")'}}}, {id: z, size: x.as<taker>.len}]
            => 01 01 02 07 08 09 0a 0b => {"n":1,"k":1,"x":{"len":2,"sub":{"s":7},"arr":[8,9],"ln":3},"z":"0a0b"}
        => 02 02 01 07 08 09 0a => {"n":2,"k":2,"x":{"len":1,"sub":{"s":7},"arr":[8,9],"ln":2},"z":"0a"}
        seq: [{id: n, type: u1}, {id: w, type: 'taker("a")'}, {id: x, type: {switch-on: n, cases: {1: taker(5), 2: one}}}, {id: z, size: y.as<taker>.len}], instances: {y: {value: x.as<struct>}}
            => 01 02 03 04 05 01 07 08 09 0a => {"n":1,"w":{"len":2,"sub":{"s":3},"arr":[4,5],"ln":3},"x":{"len":1,"sub":{"s":7},"arr":[8,9],"ln":2},"z":"0a","y":{"path":"x"}}
        => 02 02 03 04 05 01 07 08 => no match
        seq: [{id: n, type: u1}, {id: h, type: hold(n)}, {id: z, type: u1, if: h.x.as<taker>.len > 1}, {id: w, type: u1, if: 'h.y.as<taker>.len == 2'}]
            => 01 00 02 07 08 09 05 06 => {"n":1,"h":{"q":0,"x":{"len":2,"sub":{"s":7},"arr":[8,9],"ln":3},"y":{"path":"h/x"}},"z":5,"w":6}
        => 01 01 03 07 08 09 05 => {"n":1,"h":{"q":1,"x":{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4},"y":{"path":"h/x"}},"z":5}
        => 02 01 01 07 08 09 => {"n":2,"h":{"q":1,"x":{"len":1,"sub":{"s":7},"arr":[8,9],"ln":2},"y":{"path":"h/x"}}}
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: taker(5), 2: 'taker("a")', 3: one}}, repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: 'x[n - 1].as<taker>.len == 3'}, {id: w, type: u1, if: 'x.last.as<taker>.len == 3'}]
            => 01 03 07 08 09 01 07 08 09 05 => {"n":1,"x":[{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4},{"len":1,"sub":{"s":7},"arr":[8,9],"ln":2}],"z":5}
        => 02 03 07 08 09 03 07 08 09 05 06 => {"n":2,"x":[{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4},{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4}],"z":5,"w":6}
        => 03 03 03 05 => no match
        seq: [{id: n, type: u1}, {id: z, type: u1, if: i.as<taker>.len == 3}], instances: {i: {pos: 1, type: {switch-on: n, cases: {1: taker(5), 2: 'taker("a")'}}}}
            => 01 03 07 08 09 => {"n":1,"z":3,"i":{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4}}
        => 02 03 07 08 09 => {"n":2,"z":3,"i":{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4}}
        => 02 02 07 08 09 => {"n":2,"i":{"len":2,"sub":{"s":7},"arr":[8,9],"ln":3}}
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: taker(5), 2: 'taker("a")'}}, if: n > 0}, {id: z, type: u1, if: 'n > 0 and x.as<taker>.len == 3'}, {id: w, type: u1, if: 'x.as<taker>.len == 3'}]
            => 01 03 07 08 09 05 06 => {"n":1,"x":{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4},"z":5,"w":6}
        => 02 03 07 08 09 05 06 => {"n":2,"x":{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4},"z":5,"w":6}
        => 00 03 => no match
        seq: [{id: s, size: 1, type: str}, {id: x, type: {switch-on: s, cases: {'"a"': taker(5), '"b"': 'taker("a")'}}}, {id: z, type: u1, if: x.as<taker>.len == 3}]
            => 61 03 07 08 09 05 => {"s":"a","x":{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4},"z":5}
        => 62 03 07 08 09 05 => {"s":"b","x":{"len":3,"sub":{"s":7},"arr":[8,9],"ln":4},"z":5}
        => 63 03 => no match
        "#;
    table(rows, |cells| match cells {
        [part, input] => read(&described(part), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

/// Which one it was is asked again of what the choice was made on: that is
/// refused where it may be another value by then, and where nothing says it.
#[test]
fn a_structure_that_may_be_another_when_it_is_asked_again_is_refused() {
    let rows = r#"
        # Where a stream stands, and what is read under an `if`.
        {switch-on: _io.pos, CASES}}, {id: z, type: u1, if: x.as<taker>.len == 2}] => t/z: SORTS
        {switch-on: j, CASES}}, {id: z, type: u1, if: x.as<taker>.len == 2}], instances: {j: {pos: 0, type: u1, if: n > 0}} => t/z: SORTS
        {switch-on: j, CASES}}, {id: z, type: u1, if: x.as<taker>.len == 2}], instances: {j: {pos: 0, type: u1}} => lowered
        {switch-on: j, CASES}}, {id: z, type: u1, if: x.as<taker>.len == 2}], instances: {j: {pos: 0, type: {switch-on: k, cases: {1: u1, 2: s1}}}, k: {pos: 0, type: u1, if: n > 0}} => t/z: SORTS
        {switch-on: j, CASES}}, {id: z, type: u1, if: x.as<taker>.len == 2}], instances: {j: {pos: 0, type: {switch-on: n, cases: {1: u1, 2: s1}}}} => lowered
        # The place of an element, and a list that may have grown.
        {switch-on: _index, CASES}, repeat: eos}, {id: z, type: u1, if: 'x[1].as<taker>.len == 2'}] => t/z: SORTS
        {switch-on: x.size, CASES}, repeat: eos}, {id: z, type: u1, if: 'x[1].as<taker>.len == 2'}] => t/z: SORTS
        # An instance that may be nothing, and one that is seen as the type.
        {switch-on: n, CASES}}, {id: z, type: u1, if: y.as<taker>.len == 2}], instances: {y: {value: x.as<struct>, if: n > 0}} => t/z: SORTS
        {switch-on: n, CASES}}, {id: z, type: u1, if: y.len == 2}], instances: {y: {value: x.as<taker>}} => t/z: SORTS
        # A structure that is handed on, which nothing says the type of.
        {switch-on: n, CASES}}, {id: z, type: given(x)}] => t::given/v: SORTS
    "#;
    let rows = rows.replace("CASES", r#"cases: {1: taker(5), 2: 'taker("a")'}"#);
    refuses(
        &described("seq: [{id: n, type: u1}, {id: x, type: $"),
        &rows.replace("SORTS", SORTS),
    );
}

/// What is asked is written once for each type, and so is what is asked
/// inside of it: twice as much each time.
#[test]
fn what_is_written_for_the_casts_of_a_library_is_bounded() {
    let of = |deep: usize| {
        let asked = (0..deep).fold("0".to_string(), |at, _| format!("x.as<taker>.arr[{at}]"));
        refused(&described(&format!(
            "seq: [{{id: n, type: u1}}, {{id: x, type: {{switch-on: n, cases: {{1: taker(5), 2: taker(true)}}}}}}, {{id: z, size: '{asked}'}}]"
        )))
    };
    assert_eq!(of(4), ["lowered"]);
    assert_eq!(of(20), [format!("t/z: {SORTS}")]);
}
