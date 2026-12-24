# expr/cast in an instance that depends on where the stream is
# gives z: 121
seq:
  - {id: x, type: {switch-on: n, cases: {2: sub, 3: pt}}}
  - {id: z, type: u1, if: "w == 143"}
instances:
  w: {value: "_io.pos + x.as<sub>.q"}
