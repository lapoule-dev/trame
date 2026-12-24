# size and pos of the io of processed in a condition
# gives w: 119
seq:
  - {id: z, type: sub, size: 3, process: xor(1)}
  - {id: w, type: u1, if: z._io.size == 3 and z._io.pos == 1}
