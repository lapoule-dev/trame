# choice of an integer or a float
# gives z: 122
seq:
  - {id: z, type: u1, if: either / 3 == 0.5}
instances:
  either: {pos: 8, type: {switch-on: n, cases: {1: u1, 2: f4}}}
