# instance/with no position, repeated until a condition
# gives w: [""]
seq:
  - {id: x, type: u1}
instances:
  w: {size: 0, repeat: until, repeat-until: n == 2}
