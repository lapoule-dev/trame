# expr/a float where an integer is wanted
# gives z: 122
seq:
  - {id: x, type: p}
  - {id: z, type: u1, if: "[x, x][0].a > 1.5"}
types:
  p: {seq: [{id: a, type: f4}]}
