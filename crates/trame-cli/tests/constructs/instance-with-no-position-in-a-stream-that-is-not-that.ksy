# instance/with no position, in a stream that is not that of its structure
# gives z: 121
# missing
seq:
  - {id: x, type: p}
  - {id: z, type: u1, if: x.w == 122}
types:
  p: {instances: {w: {type: u1}}}
