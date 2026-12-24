# element read again inside itself, of the type that each chooses
# gives z: 121
seq:
  - {id: x, type: {switch-on: _index % 2, cases: {0: p(_index), 1: pt}}, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].as<p>.c == 122"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 2 and _parent.x[1].as<pt>.y == 120"}]}
