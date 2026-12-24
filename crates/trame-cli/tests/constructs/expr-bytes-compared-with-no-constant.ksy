# expr/bytes compared with no constant
# gives z: 122
seq:
  - {id: z, type: u1, if: "[sb.q, 3, 1, 9].as<bytes> == b"}
