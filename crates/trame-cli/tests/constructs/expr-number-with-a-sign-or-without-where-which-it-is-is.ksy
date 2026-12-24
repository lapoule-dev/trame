# expr/number with a sign or without, where which it is is not kept
# gives z: 122
seq:
  - {id: x, type: {switch-on: n, cases: {2: u8, 3: s8}}, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[n - 1] > 5"}
