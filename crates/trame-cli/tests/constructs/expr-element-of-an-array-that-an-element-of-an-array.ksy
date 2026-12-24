# expr/element of an array that an element of an array does not read
# gives z: 120
seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].l[0] == 121"}
types:
  p: {seq: [{id: a, type: u1}], instances: {l: {value: "[a, 300]"}}}
