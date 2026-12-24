# expr/element that is bytes of the array it is in, while an element is read again
# gives z: "7978"
seq:
  - {id: x, size: "_index == 0 ? 1 : x[0].length + 1", repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[n].length"}
