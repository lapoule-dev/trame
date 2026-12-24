# switch on bytes
# gives z: 122
seq:
  - {id: z, type: {switch-on: b, cases: {"[5,3,1,9]": u1, _: u2}}}
