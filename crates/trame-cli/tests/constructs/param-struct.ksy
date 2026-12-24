# param struct
# gives z: {"v":122}
seq:
  - {id: z, type: pa(sb)}
types:
  pa: {params: [{id: p, type: sub}], seq: [{id: v, type: u1, if: p.q == 5}]}
