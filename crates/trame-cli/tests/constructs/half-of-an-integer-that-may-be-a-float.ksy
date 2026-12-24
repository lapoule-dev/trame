# half of an integer that may be a float
# gives half: 0.5
instances:
  either: {pos: 6, type: {switch-on: n, cases: {1: f4, 2: u1}}}
  half: {value: either / 2}
