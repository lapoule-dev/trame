# param io
# gives z: {"v":122,"w":65}
seq:
  - {id: z, type: pa(_io)}
types:
  pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1}], instances: {w: {io: p, pos: 0, type: u1}}}
