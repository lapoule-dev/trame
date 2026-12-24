# param bool
# gives z: {"v":122}
seq:
  - {id: z, type: pa(n == 2)}
types:
  pa: {params: [{id: p, type: bool}], seq: [{id: v, type: u1, if: p}]}
