# param bytes no type
# gives z: {"v":"7a797877"}
seq:
  - {id: z, type: pa(b)}
types:
  pa: {params: [{id: p}], seq: [{id: v, size: p.length}]}
