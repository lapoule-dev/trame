# expr/array: min of the array it is in, while an element is read again
# gives z: "7a79"
seq:
  - {id: x, type: str, size: '_index > 0 and x.min == "z" ? 2 : 1', repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[1].length"}
