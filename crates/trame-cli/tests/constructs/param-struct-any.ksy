# param struct any
# gives z: {"v":122}
seq:
  - {id: z, type: pa(sb)}
types:
  pa: {params: [{id: p, type: struct}], seq: [{id: v, type: u1, if: p.as<sub>.q == 5}]}
