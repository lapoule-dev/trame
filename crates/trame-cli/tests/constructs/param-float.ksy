# param float
# gives z: {"v":122}
seq:
  - {id: z, type: pa(f)}
types:
  pa: {params: [{id: p, type: f8}], seq: [{id: v, type: u1, if: p > 1.0}]}
