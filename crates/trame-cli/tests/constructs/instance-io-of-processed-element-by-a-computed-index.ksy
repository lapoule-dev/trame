# instance io of processed element by a computed index
# gives w: 118
seq:
  - {id: z, type: sub, size: 2, process: xor(1), repeat: expr, repeat-expr: 2}
instances:
  w: {io: "z[n - 1]._io", pos: 1, type: u1}
