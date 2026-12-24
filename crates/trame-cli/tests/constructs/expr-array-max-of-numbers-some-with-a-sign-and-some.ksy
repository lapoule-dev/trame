# expr/array: max of numbers some with a sign and some without
# gives z: 122
seq:
  - {id: x, type: {switch-on: n, cases: {2: u8, 3: s8}}, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: x.max > 5}
