# expr/stream of one type of a choice, with no bytes of its own
# gives z: 121
# missing
seq:
  - {id: x, type: {switch-on: n, cases: {2: sub, 3: pt}}}
  - {id: z, type: u1, if: x.as<sub>._io.pos == 21}
