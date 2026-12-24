# instance io through two levels of process
# gives w: 123
seq:
  - {id: z, type: lev, size: 4, process: xor(1)}
types:
  lev: {seq: [{id: a, type: u1}, {id: m, type: sub, size: 2, process: xor(2)}]}
instances:
  w: {io: z.m._io, pos: 1, type: u1}
