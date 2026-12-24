# expr/a value of what hands a structure to a function, read ahead or again
# gives z: 120
# missing
seq:
  - {id: k, type: nest, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: 'k[0].w.q == 0x7a'}
types:
  nest: {seq: [{id: w, type: sub}, {id: v, size: 0, process: same(w)}]}
