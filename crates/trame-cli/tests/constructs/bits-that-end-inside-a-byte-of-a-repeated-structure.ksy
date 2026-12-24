# bits/that end inside a byte of a repeated structure that may take less than a byte
# gives z: [{"a":3},{"a":6},{"a":4}]
# missing
seq:
  - {id: z, type: p, repeat: until, repeat-until: _.a == 4}
types:
  p: {seq: [{id: a, type: b3}]}
