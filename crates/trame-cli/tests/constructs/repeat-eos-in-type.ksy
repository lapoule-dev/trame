# repeat eos in type
# gives z: {"v":[122,121,120]}
seq:
  - {id: z, size: 3, type: se}
types:
  se: {seq: [{id: v, type: u1, repeat: eos}]}
