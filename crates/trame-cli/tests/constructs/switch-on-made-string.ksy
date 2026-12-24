# switch on made string
# gives z: 122
seq:
  - {id: z, type: {switch-on: s + "x", cases: {'"AbcAx"': u1, _: u2}}}
