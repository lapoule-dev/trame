# expr/a computed value compared with bytes (a list of bytes, in a list)
# gives z: 122
seq:
  - {id: z, type: u1, if: "[b, [n].as<bytes>][1] == [2]"}
