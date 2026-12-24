# param io of sub
# gives z: {"v":122,"w":5}
seq:
  - {id: z, type: pa(sb._io)}
types:
  pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1}], instances: {w: {io: p, pos: 0, type: u1}}}
