# expr/a value of what hands a structure to a function, read ahead or again (by an instance)
# The function is not called where the structure is read ahead for the instance.
# gives k: {"b":122,"x":98}
seq:
  - {id: k, type: kid}
  - {id: z, type: nest}
types:
  kid:
    seq: [{id: b, type: u1}]
    instances: {x: {pos: '_root.z.v & 1', type: u1}}
  nest: {seq: [{id: v, type: u1}, {id: w, size: 0, process: same(_root.k)}]}
