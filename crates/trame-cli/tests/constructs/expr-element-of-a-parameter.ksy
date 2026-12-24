# expr/element of a parameter
# gives z: {"v":122}
seq:
  - {id: z, type: pa(arr)}
types:
  pa: {params: [{id: p, type: "u1[]"}], seq: [{id: v, type: u1, if: "p[_root.n] == 1"}]}
