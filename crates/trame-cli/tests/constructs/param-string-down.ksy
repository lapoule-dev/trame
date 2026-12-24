# param string down
# gives z: {"v":{"v":"7a7978777a"}}
seq:
  - {id: z, type: pa(s)}
types:
  pa: {params: [{id: p, type: str}], seq: [{id: v, type: pb(p + "x")}]}
  pb: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}
