# instance/asked for by what is read in it
# gives i: "01"
# missing
seq:
  - {id: z, type: u1, if: m.a == 5}
types:
  p: {seq: [{id: a, type: u1}, {id: l, type: r}, {id: g, type: c, size: 2}]}
  c: {seq: [{id: v, size-eos: true}]}
  r: {seq: [{id: h, type: u1}], instances: {i: {io: _root.m.g._io, pos: 0, size: 1}}}
instances:
  m: {pos: 4, type: p}
  m2: {pos: 4, type: p}
