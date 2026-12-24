# size of the io of processed element in a condition
# gives w: 121
seq:
  - {id: z, type: sub, size: n + _index, process: xor(1), repeat: expr, repeat-expr: 2}
  - {id: w, type: u1, if: 'z[n - 1]._io.size == 3'}
