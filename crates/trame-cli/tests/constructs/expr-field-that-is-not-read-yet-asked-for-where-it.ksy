# expr/field that is not read yet (asked for where it is not reached)
# missing
# gives z: 119
seq:
  - {id: x, type: p}
  - {id: y, type: u1, if: x.v == 122}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.w == 120}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: 'a > 100 ? a : _root.m'}, w: {value: _root.m}}}
