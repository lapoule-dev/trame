# switch number beside a terminator
# gives z2: 121
seq:
  - {id: z, terminator: 1, type: {switch-on: n, cases: {2: u1, _: sub}}}
  - {id: z2, type: u1}
