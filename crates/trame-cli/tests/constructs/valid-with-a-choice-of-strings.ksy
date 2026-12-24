# valid with a choice of strings
# gives z: "xw"
seq:
  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: str, size: 2, valid: {max: x}}
