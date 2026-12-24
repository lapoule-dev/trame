# instance/with no position
# Instances with no position: each is read where the stream is when it is
# first asked for, by an expression or by who writes the data, which asks
# for them in order once the fields are read.
# gives z: 121
# missing
seq:
  - {id: x, type: p}
  - {id: z, type: u1, if: x.w == 122}
types:
  p: {instances: {w: {io: _root._io, type: u1}}}
