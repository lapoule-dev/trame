# valid on a choice of strings
# gives z: 120
seq:
  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}, valid: '"zy"'}
  - {id: z, type: u1}
