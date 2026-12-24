# expr/the array it is in, handed while an element is read again
# gives z: 119
seq:
  - {id: x, size: 1, process: same(x), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[1][0] == 121"}
