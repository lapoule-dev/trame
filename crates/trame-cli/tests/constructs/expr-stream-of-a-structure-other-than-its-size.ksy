# expr/stream of a structure, other than its size
# gives z: "7a"
# missing
seq:
  - {id: x, type: p, size: 8}
  - {id: z, size: x.w._io.pos}
types:
  p: {seq: [{id: a, size: 2, type: sub}], instances: {w: {io: a._io, pos: 0, type: sub}}}
