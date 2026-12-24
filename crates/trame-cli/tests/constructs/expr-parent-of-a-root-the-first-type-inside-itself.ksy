# expr/_parent of a root (the first type inside itself)
# gives z: 119
seq:
  - {id: x, type: p, if: n == 2}
  - {id: g, type: u1, if: n == 2 or _parent.as<p>.k == 122}
  - {id: z, type: u1, if: n == 2}
types:
  p: {seq: [{id: k, type: u1}, {id: i, type: t}]}
