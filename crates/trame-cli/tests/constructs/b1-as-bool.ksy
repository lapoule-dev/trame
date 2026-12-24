# b1 as bool
# gives z3: 121
seq:
  - {id: z, type: b1}
  - {id: z2, type: b1}
  - {id: z3, type: u1, if: z2 and not z}
