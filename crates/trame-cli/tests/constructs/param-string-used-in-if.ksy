# param string used in if
# gives z: {"v":122}
seq:
  - {id: z, type: pa(s)}
types:
  pa: {params: [{id: p, type: str}], seq: [{id: v, type: u1, if: p == "AbcA"}]}
