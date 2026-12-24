# expr/field that is not read yet (asked for through a structure, under a condition)
# gives z: 120
# missing
seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 121}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m, if: a == 122}}}
