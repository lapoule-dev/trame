# integer in a list of floats that is handed
# gives z: {"a":122}
seq:
  - {id: z, type: 'lf([n, 0.5])'}
types:
  lf: {params: [{id: l, type: 'f8[]'}], seq: [{id: a, type: u1, if: 'l[0] / 4 == 0.5'}]}
