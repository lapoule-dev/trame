# expr/_sizeof of what has no fixed size
# gives z: 122
seq:
  - {id: z, type: u1, if: "pts[1]._sizeof == 2"}
