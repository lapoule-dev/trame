# instance/with no position, before or after part of a byte
# gives z: 120
# missing
seq:
  - {id: x, type: b3}
  - {id: z, type: u1, if: w == 121}
instances:
  w: {type: u1}
