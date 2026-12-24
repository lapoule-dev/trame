# cast to bool
# gives z: 121
seq:
  - {id: x, type: b1}
  - {id: z, type: u1, if: "not x.as<bool>"}
