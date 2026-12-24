# process twice
# gives z: {"v":"7a79"}
seq:
  - {id: z, type: se, size: 2, process: xor(1)}
types:
  se: {seq: [{id: v, size: 2, process: xor(1)}]}
