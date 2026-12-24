# expr/element of an array that another structure does not read, at a place that is not a constant
# gives z: 121
seq:
  - {id: x, type: p}
  - {id: z, type: u1, if: "x.l[n - 1] == 300"}
types:
  p: {seq: [{id: a, type: u1}], instances: {l: {value: "[a, 300]"}}}
