# instance that reads what it is in
# `w` in `w` is the structure that is being read.
# gives z: {"v":122,"w":{"v":5,"w":{"path":"z/w"}}}
seq:
  - {id: z, type: se}
types:
  se: {seq: [{id: v, type: u1}], instances: {w: {pos: 4, type: se}}}
