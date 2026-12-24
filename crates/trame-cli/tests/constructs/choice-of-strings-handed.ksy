# choice of strings handed
# gives z: {"v":"78777a"}
seq:
  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: pa(x + "a")}
types:
  pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}
