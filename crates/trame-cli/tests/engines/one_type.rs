//! A choice whose cases are all of one type gives structures of that type,
//! whatever each case hands them: an element of what they have is asked of
//! them as of the structures of a field that names the type. What the
//! table says is what the reader that Kaitai's compiler writes does.

use trame_testing::engines::{agreed, parsers};
use trame_testing::lowering::refuses;
use trame_testing::tables::{bytes, table};

#[test]
fn an_element_is_asked_of_an_element_that_a_choice_of_one_type_reads() {
    let source = "
meta: {id: t, encoding: ASCII}
seq:
  - {id: n, type: u1}
  - {id: x, type: {switch-on: _index, cases: {0: p(1), 1: p(3)}}, repeat: expr, repeat-expr: n & 3}
  - {id: y, type: {switch-on: n, cases: {1: p(1), _: p(3)}}}
  - {id: z, type: u1, if: '$'}
types:
  p:
    params: [{id: k, type: u1}]
    seq: [{id: a, type: u1}, {id: m, type: u1, repeat: expr, repeat-expr: a & 1}]
    instances: {l: {value: '[a, 300 + k]'}, q: {value: '[[k, 300], [k + 2, 1]]'}}
";
    let input = bytes("7a02790777760178");
    table(
        r#"
        # A list that the type computes: at a written place, at both ends, at
        # one that is worked out, and what is asked of it whole.
        x[1].l[0] == 121 => holds
        x.last.l[1] == 303 => holds
        x.first.l.last == 301 => holds
        x[n - 121].l[0] == 121 => holds
        x[1].l[n - 121] == 303 => holds
        x[1].l.size == 2 => holds
        x.last.l.max == 303 => holds
        x[1].q[1][0] == 5 => holds
        # An array that it reads.
        x.last.m[0] == 7 => holds
        x.first.m.last == 7 => no match
        # Past the end of either.
        x[2].l[0] == 121 => no match
        x[1].l[2] == 121 => no match
        # A field that is one structure.
        y.l[0] == 119 => holds
        y.m[n - 122] == 118 => holds
        "#,
        |cells| {
            let source = source.replace('$', cells[0]);
            let data = agreed(&parsers(&source), &input);
            data.map_or("no match".into(), |data| {
                let holds = data.ends_with(r#","z":1}"#);
                String::from(if holds { "holds" } else { "does not" })
            })
        },
    );
}

/// Kaitai has no type for what two types read: it does not compile this.
#[test]
fn an_element_of_what_two_types_have_is_refused() {
    refuses(
        "
meta: {id: t}
seq:
  - {id: x, type: {switch-on: _index, cases: {0: p, 1: q}}, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: '$ == 121'}
types:
  p: {seq: [{id: a, type: u1}], instances: {l: {value: '[a, 300]'}}}
  q: {seq: [{id: a, type: u1}], instances: {l: {value: '[a, 300]'}}}
",
        "
        x[1].l[0] => t/z: expr/element of an array that an element of an array does not read
        x.last.l.last => t/z: expr/field of a choice of types
        ",
    );
}
