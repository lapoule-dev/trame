# size of a choice of one type
# gives z: 120
seq:
  - {id: x, type: {switch-on: n, cases: {2: pt, _: pt}}}
  - {id: z, type: u1, if: x._sizeof == 2}
