# expr/array that is still being read, for a value worked out when it is asked for
# gives z: 122
# missing
seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].c == 119"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 2 and _parent.x[0].m == 2"}], instances: {m: {value: _parent.x.size}}}
