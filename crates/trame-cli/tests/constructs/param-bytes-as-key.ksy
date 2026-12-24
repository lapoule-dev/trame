# param bytes as key
# gives z: {"v":"7f7a"}
seq:
  - {id: z, type: pa(b)}
types:
  pa: {params: [{id: p, type: bytes}], seq: [{id: v, size: 2, process: xor(p)}]}
