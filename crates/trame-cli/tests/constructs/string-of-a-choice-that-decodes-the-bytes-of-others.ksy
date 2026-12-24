# string of a choice that decodes the bytes of others
# gives z: "zy"
seq:
  - {id: z, type: {switch-on: n, cases: {1: pt, 2: str}}, size: 2, process: xor(1)}
