# expr/field that is not read yet (asked for by an instance)
# gives z: 120
seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: j == 121}
instances:
  j: {value: x.v}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}
