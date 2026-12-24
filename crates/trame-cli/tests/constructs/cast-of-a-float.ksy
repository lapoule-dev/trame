# cast of a float
# Casts, to what a value is less, to bits, to conditions, and to and from
# floats.
# gives z: 122
seq:
  - {id: z, type: u1, if: "(f * 2).as<u1> == 3"}
