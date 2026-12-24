# decoded bytes in a condition
# gives z: 120
seq:
  - {id: v, size: 2, process: xor(1)}
  - {id: z, type: u1, if: 'v == [0x7b, 0x78]'}
