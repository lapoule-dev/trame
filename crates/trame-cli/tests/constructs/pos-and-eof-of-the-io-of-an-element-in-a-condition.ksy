# pos and eof of the io of an element in a condition
# gives w: 119
seq:
  - {id: z, type: sub, size: 3, repeat: expr, repeat-expr: 1}
  - {id: w, type: u1, if: 'z[0]._io.pos == 1 and not z.last._io.eof'}
