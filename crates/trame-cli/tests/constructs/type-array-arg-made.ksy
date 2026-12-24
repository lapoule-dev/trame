# type array arg made
# gives z: {"v":"7a7978"}
seq:
  - {id: z, type: pa(n + 1)}
types:
  pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}
