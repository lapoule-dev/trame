# expr/a structure that is read later or read again, handed
# What a function is handed is the data of a structure where it was read:
# reading ahead, and reading an element again, records nothing.
# gives z: "78"
# missing
seq:
  - {id: k, type: nest, repeat: expr, repeat-expr: 2}
  - {id: z, size: 1, process: 'same(k[0].w)'}
types:
  nest: {seq: [{id: w, type: sub}]}
