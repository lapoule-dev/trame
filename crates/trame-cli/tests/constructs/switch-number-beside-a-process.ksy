# switch number beside a process
# gives z: 122
seq:
  - {id: z, size: 1, process: xor(1), type: {switch-on: n, cases: {2: u1, _: sub}}}
  - {id: z2, type: u1}
