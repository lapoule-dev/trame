# bits/in a repeated choice that starts inside a byte
# gives z: [6,4]
# missing
seq:
  - {id: x, type: b3}
  - {id: z, type: {switch-on: x, cases: {3: b3, 2: b5}}, repeat: expr, repeat-expr: 2}
