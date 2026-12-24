# member of a choice of one type
# What a choice of types reads is of one sort where its types are.
# gives z: 121
seq:
  - {id: x, type: {switch-on: n, cases: {2: sub, 3: sub}}}
  - {id: z, type: u1, if: x.q == 122}
