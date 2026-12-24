# param element of strings
# gives z: {"v":122}
seq:
  - {id: z, type: 'pa(strs[n - 1])'}
types:
  pa: {params: [{id: p, type: str}], seq: [{id: v, type: u1, if: p.length == 2}]}
