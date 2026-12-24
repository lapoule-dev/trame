# expr/array: min of bytes (one of them being a list)
# gives z: 122
seq:
  - {id: z, type: u1, if: "[b, [n].as<bytes>].min == [2]"}
