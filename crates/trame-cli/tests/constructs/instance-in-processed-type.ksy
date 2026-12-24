# instance in processed type
# gives z: {"v":123,"w":121}
seq:
  - {id: z, type: se, size: 3, process: xor(1)}
types:
  se: {seq: [{id: v, type: u1}], instances: {w: {pos: 2, type: u1}}}
