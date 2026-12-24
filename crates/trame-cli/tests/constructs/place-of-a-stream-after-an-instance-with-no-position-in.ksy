# place of a stream after an instance with no position, in the data
# gives v: 22
# missing
seq:
  - {id: x, type: u1, if: w == 122}
  - {id: z, type: u1, if: v == 22}
instances:
  w: {type: u1}
  v: {value: _io.pos}
