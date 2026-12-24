# expr/element of the array it is in, other than the one before it
# gives z: 120
seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].c == 121"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[0].a == 122"}]}
