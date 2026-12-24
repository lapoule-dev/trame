# expr/element of an array that an element of an array does not read (one of a choice of types)
# gives z: 120
# missing
seq:
  - {id: x, type: {switch-on: _index, cases: {0: p, 1: p}}, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].l[0] == 121"}
types:
  p: {seq: [{id: a, type: u1}], instances: {l: {value: "[a, 300]"}}}
