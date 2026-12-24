# param struct member string
# gives z: {"v":122}
seq:
  - {id: z, type: pa(_root)}
types:
  pa: {params: [{id: p, type: t}], seq: [{id: v, type: u1, if: p.s == "AbcA"}]}
