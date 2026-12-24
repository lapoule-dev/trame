# instance io of processed
# gives w: 120
seq:
  - {id: z, type: sub, size: 2, process: xor(1)}
instances:
  w: {io: z._io, pos: 1, type: u1}
