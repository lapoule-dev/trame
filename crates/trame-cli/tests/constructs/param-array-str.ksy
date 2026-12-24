# param array str
# gives z: {"v":122}
seq:
  - {id: z, type: pa(strs)}
types:
  pa: {params: [{id: p, type: "str[]"}], seq: [{id: v, type: u1, if: 'p[0] == "Ab"'}]}
