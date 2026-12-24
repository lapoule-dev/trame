# param bytes as valid
# gives z: {"v":"7a79"}
seq:
  - {id: z, type: "pa([0x7a, 0x79])"}
types:
  pa: {params: [{id: p, type: bytes}], seq: [{id: v, size: 2, valid: p}]}
