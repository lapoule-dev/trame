# param string
# gives z: {"v":4}
seq:
  - {id: z, type: pa(s)}
types:
  pa: {params: [{id: p, type: str}], instances: {v: {value: p.length}}}
