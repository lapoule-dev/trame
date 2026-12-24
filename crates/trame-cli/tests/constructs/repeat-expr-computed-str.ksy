# repeat expr computed str
# gives z: [122,121]
seq:
  - {id: z, type: u1, repeat: expr, repeat-expr: d.to_i - 1232}
