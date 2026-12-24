# instance/with no position, repeated until a condition
# gives w: [""]
# missing
seq:
  - {id: x, type: u1}
instances:
  w: {size: 0, repeat: until, repeat-until: n == 2}
