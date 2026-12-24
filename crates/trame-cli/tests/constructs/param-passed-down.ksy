# param passed down
# gives z: {"v":{"v":"7a7978"}}
seq:
  - {id: z, type: pa(n)}
types:
  pa: {params: [{id: p, type: u1}], seq: [{id: v, type: pb(p + 1)}]}
  pb: {params: [{id: p, type: u1}], seq: [{id: v, size: p}]}
