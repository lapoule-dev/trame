# instance/with no position, asked for by a field that may not ask
# gives z: 121
# missing
seq:
  - {id: z, type: u1, if: n == 2 and w == 122}
instances:
  w: {type: u1}
