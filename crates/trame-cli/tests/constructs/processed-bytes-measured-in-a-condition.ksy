# processed bytes measured in a condition
# gives w: 122
seq:
  - {id: z, size: 4, process: xor(1)}
  - {id: w, type: u1, if: 'z.size == 4 and z[n] == 0x79 and z.max == 0x7b'}
