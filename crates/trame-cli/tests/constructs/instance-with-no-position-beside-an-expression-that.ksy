# instance/with no position, beside an expression that asks where a stream is
# gives z: 121
# missing
seq:
  - {id: z, type: u1, if: w + _io.pos == 143}
instances:
  w: {type: u1}
