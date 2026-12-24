# param io of processed
# gives k: {"w":120}
seq:
  - {id: z, type: sub, size: 2, process: xor(1)}
  - {id: k, type: far(z._io)}
types:
  far: {params: [{id: st, type: io}], instances: {w: {io: st, pos: 1, type: u1}}}
