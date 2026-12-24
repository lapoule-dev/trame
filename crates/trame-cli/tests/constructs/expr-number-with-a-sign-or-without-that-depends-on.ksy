# expr/number with a sign or without, that depends on where the stream is
# gives z: 122
seq:
  - {id: x, type: u8}
  - {id: z, type: u1, if: w > 5}
instances:
  w: {value: (x + n) / _io.pos}
