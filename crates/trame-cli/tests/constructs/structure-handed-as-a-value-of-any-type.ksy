# structure handed as a value of any type
# gives z: {"v":122}
seq:
  - {id: z, type: pa(sb)}
types:
  pa: {params: [{id: p, type: any}], seq: [{id: v, type: u1, if: p.as<sub>.q == 5}]}
