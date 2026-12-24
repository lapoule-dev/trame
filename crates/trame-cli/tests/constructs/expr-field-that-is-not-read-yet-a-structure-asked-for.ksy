# expr/field that is not read yet (a structure, asked for through an element)
# gives z: 119
seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 1}
  - {id: y, type: h}
  - {id: z, type: u1, if: 'x[0].v.b == 121'}
types:
  h: {seq: [{id: b, type: u1}, {id: c, type: u1}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.y}}}
