# processed bytes compared with bytes
# gives w: 122
seq:
  - {id: z, size: 4, process: xor(0)}
  - {id: v, size: 4}
  - {id: w, type: u1, if: z == v}
