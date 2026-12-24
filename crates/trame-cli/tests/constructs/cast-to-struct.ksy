# cast to struct
# gives z: 122
seq:
  - {id: z, type: u1, if: "sb.as<struct>._io.size == 3"}
