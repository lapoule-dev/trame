# switch float case computed
# gives z: 122
seq:
  - {id: z, type: {switch-on: f, cases: {_: u2, n / 2.0: u4, n - 0.5: u1}}}
