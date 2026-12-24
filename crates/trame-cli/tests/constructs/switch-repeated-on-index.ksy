# switch repeated on _index
# gives z: [122,30841]
seq:
  - {id: z, type: {switch-on: _index, cases: {0: u1, _: u2}}, repeat: expr, repeat-expr: 2}
