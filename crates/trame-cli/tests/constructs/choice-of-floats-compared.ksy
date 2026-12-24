# choice of floats compared
# gives z: 122
seq:
  - {id: x, type: {switch-on: n, cases: {2: f4, _: f8}}}
  - {id: z, type: u1, if: x > 1.5}
