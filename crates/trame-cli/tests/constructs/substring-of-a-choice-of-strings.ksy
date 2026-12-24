# substring of a choice of strings
# gives z: 120
seq:
  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: u1, if: 'x.substring(0, 1) == "z"'}
