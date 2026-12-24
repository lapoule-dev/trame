# element read again inside itself, by an array that it holds
# gives z: 119
seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].l[0].w == 122"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: l, type: r(i), repeat: expr, repeat-expr: "i == 0 ? 1 : 2"}]}
  r: {params: [{id: k, type: u1}], seq: [{id: v, type: u1}, {id: w, type: u1, if: "k == 1 and _parent._parent.x[0].l[0].v == 121"}]}
