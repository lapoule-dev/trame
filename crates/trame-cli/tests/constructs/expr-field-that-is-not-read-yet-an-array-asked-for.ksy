# expr/field that is not read yet (an array, asked for through a structure)
# gives z: 119
# missing
seq:
  - {id: x, type: p}
  - {id: l, type: u1, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: x.v == 121}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.l.first}}}
