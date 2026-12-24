# instance io chosen
# gives w: 121
seq:
  - {id: z, type: sub, size: 2}
instances:
  w: {io: "n == 2 ? z._io : _io", pos: 1, type: u1}
