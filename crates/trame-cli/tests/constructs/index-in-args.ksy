# _index in args
# gives z: [{"v":0},{"v":1}]
seq:
  - {id: z, type: pa(_index), repeat: expr, repeat-expr: 2}
types:
  pa: {params: [{id: p, type: u2}], instances: {v: {value: p}}}
