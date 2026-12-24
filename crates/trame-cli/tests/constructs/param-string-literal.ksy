# param string literal
# gives z: {"v":3}
seq:
  - {id: z, type: 'pa("abc")'}
types:
  pa: {params: [{id: p, type: str}], instances: {v: {value: p.length}}}
