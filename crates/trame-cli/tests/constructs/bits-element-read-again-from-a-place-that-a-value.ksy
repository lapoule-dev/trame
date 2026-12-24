# bits/element read again from a place that a value decides
# An array asked while its elements are read, or elements read again.
# gives z: 119
seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[n - 1].a"}
types:
  p: {seq: [{id: a, type: b1}, {id: c, type: b2}, {id: g, type: b8, if: a}]}
