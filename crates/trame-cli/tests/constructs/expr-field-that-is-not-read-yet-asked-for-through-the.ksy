# expr/field that is not read yet (asked for through the last element)
# gives z: 119
# missing
seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.last.v == 120}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}
