# instance io from inside processed to the root and back
# gives out: {"a":5,"w":120}
seq:
  - {id: z, type: inn, size: 2, process: xor(1)}
types:
  inn: {instances: {out: {io: _root._io, pos: 4, type: far}}}
  far: {seq: [{id: a, type: u1}], instances: {w: {io: _parent._io, pos: a - 4, type: u1}}}
