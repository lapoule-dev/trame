# expr/field that is not read yet (asked for through one of two structures of a type)
# gives z: 119
# missing
seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: y, type: p}
  - {id: z, type: u1, if: x.v == y.v}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}
