# expr/element read again inside itself
# gives z: 122
seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].c == 119"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[_root.n - 2].c == 121"}]}
