# expr/element that is bytes: the last of the array it is in, where an element is read
# gives z: "7a79"
seq:
  - {id: x, size: "_index > 0 and x.last == [122] ? 2 : 1", repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[1].length"}
