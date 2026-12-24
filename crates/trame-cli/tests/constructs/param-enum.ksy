# param enum
# gives z: {"v":122}
seq:
  - {id: z, type: pa(en)}
types:
  pa: {params: [{id: p, type: u1, enum: e}], seq: [{id: v, type: u1, if: p == e::three}]}
