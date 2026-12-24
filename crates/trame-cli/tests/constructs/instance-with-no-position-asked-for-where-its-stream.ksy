# instance/with no position, asked for where its stream may be elsewhere
# gives z: 122
# missing
seq:
  - {id: z, type: u1, if: y.a == 1}
types:
  p: {seq: [{id: v, type: u1, if: _parent.w == 5}, {id: a, type: u1}]}
instances:
  w: {type: u1}
  y: {pos: 4, type: p}
