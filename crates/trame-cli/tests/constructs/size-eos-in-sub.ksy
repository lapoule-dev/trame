# size-eos in sub
# gives z: {"v":"zyx"}
seq:
  - {id: z, size: 3, type: se}
types:
  se: {seq: [{id: v, type: str, size-eos: true}]}
