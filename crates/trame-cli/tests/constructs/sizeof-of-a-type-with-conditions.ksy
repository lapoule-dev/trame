# _sizeof of a type with conditions
# A field counts whatever its condition: so the compiler does.
# gives z: {"v":122}
seq:
  - {id: z, type: ch}
types:
  ch: {seq: [{id: v, type: u1, if: _sizeof == 3}, {id: k, type: u2, if: v == 0}]}
