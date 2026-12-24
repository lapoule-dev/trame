//! What an array is while it is read, for what Kaitai works out then and
//! keeps.

use trame_testing::lowering::refuses;

/// Kaitai keeps the value that an instance has where it is first asked for:
/// what follows it here is what it gives, and a run that would work it out
/// again at each element would give another.
#[test]
fn an_instance_that_an_element_asks_for_is_not_worked_out_again() {
    refuses(
        "
meta: {id: t}
seq: [$, {id: z, type: u1}]
instances:
  k: {value: m - 1}
  m: {value: j}
  j: {value: x.size}
  l: {value: x.last}
  o: {value: 4, if: x.size == 1}
  f: {value: 'x[0]'}
types:
  p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: _parent.j == 1}]}
  q: {params: [{id: i, type: u1}], seq: [{id: a, type: u1, if: i == 1}]}
  r: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.j}}}
",
        "
        # It is 1 at each element.
        {id: x, type: u1, repeat: until, repeat-until: j == 2} => t/x: STILL
        {id: x, type: u1, repeat: until, repeat-until: x.size == 3 or k == 1} => t/x: STILL
        {id: x, type: u1, repeat: until, repeat-until: x.size == 3 or o != 4} => t/x: STILL
        # It is the first that is read, at each.
        {id: x, type: u1, repeat: until, repeat-until: l == 0} => t/x: STILL
        {id: x, size: 1, repeat: until, repeat-until: 'l[0] == 0'} => t/x: STILL
        # It is 0 at each.
        {id: x, size: j + 1, repeat: expr, repeat-expr: 3} => t/x: STILL
        {id: x, type: u1, valid: {expr: j == 0}, repeat: expr, repeat-expr: 3} => t/x: STILL
        {id: x, type: p, repeat: expr, repeat-expr: 3} => t/x: STILL
        {id: x, type: q(j), repeat: expr, repeat-expr: 3} => t/x: STILL
        # It is the same whenever it is asked for.
        {id: x, type: u1, repeat: until, repeat-until: f == 122 or x.size == 3} => lowered
        # It is asked for once they are read.
        {id: x, type: r, repeat: expr, repeat-expr: 3}, {id: y, type: u1, if: j == 3} => lowered
        "
        .replace(
            "STILL",
            "expr/array that is still being read, for a value worked out when it is asked for",
        )
        .as_str(),
    );
}
