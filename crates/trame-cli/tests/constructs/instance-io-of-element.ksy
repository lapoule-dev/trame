# instance io of element
# gives w: 119
seq:
  - {id: z, type: sub, size: 2, repeat: expr, repeat-expr: 2}
instances:
  w: {io: "z[1]._io", pos: 1, type: u1}
