# string made in another type
# gives z: 122
seq:
  - {id: v, type: pa(s)}
  - {id: z, type: u1, if: 'v.g == "AbcA!" and v.g.length == 5'}
types:
  pa: {params: [{id: p, type: str}], instances: {g: {value: 'p + "!"'}}}
