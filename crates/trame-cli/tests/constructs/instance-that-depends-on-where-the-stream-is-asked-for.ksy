# instance/that depends on where the stream is, asked for before by a field that may not ask
# gives z: 122
# missing
seq:
  - {id: x, type: u1, if: n == 3 and w == 122}
  - {id: z, type: u1, if: w == 122}
instances:
  w: {pos: _io.pos, type: u1}
