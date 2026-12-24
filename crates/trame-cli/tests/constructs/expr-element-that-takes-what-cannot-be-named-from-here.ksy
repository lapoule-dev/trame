# expr/element that takes what cannot be named from here
# gives z: ["7877","7a7978"]
seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: z, size: "x[_index].l[1].v - 118", repeat: expr, repeat-expr: 2}
types:
  p: {seq: [{id: c, type: u1}, {id: l, type: r(c), repeat: expr, repeat-expr: 2}]}
  r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k > 0}]}
