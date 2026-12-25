# expr/a structure that is read later or read again, handed
# The array is written down as it is read: reading an element again would
# record its structures at another place.
# gives z: "78"
seq:
  - {id: k, type: nest, repeat: expr, repeat-expr: 2}
  - {id: z, size: 1, process: 'same(k[0].w)'}
types:
  nest: {seq: [{id: w, type: sub}]}
