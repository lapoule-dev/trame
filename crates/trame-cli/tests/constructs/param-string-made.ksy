# param string made
# gives z: {"v":8}
seq:
  - {id: z, type: pa(s + d)}
types:
  pa: {params: [{id: p, type: str}], instances: {v: {value: p.length}}}
