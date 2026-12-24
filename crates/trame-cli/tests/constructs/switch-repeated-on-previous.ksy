# switch repeated on previous
# gives z: [122,30841]
seq:
  - {id: z, type: {switch-on: "_index == 0 ? 0 : z.last", cases: {122: u2, _: u1}}, repeat: expr, repeat-expr: 2}
