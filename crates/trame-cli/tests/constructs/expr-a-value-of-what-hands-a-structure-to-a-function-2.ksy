# expr/a value of what hands a structure to a function, read ahead or again (by an instance)
# What a function is handed ahead has not the instances that are read later.
# gives k: {"b":122,"x":98}
# missing
seq:
  - {id: k, type: kid}
  - {id: z, type: nest}
types:
  kid:
    seq: [{id: b, type: u1}]
    instances: {x: {pos: '_root.z.v & 1', type: u1}}
  nest: {seq: [{id: v, type: u1}, {id: w, size: 0, process: same(_root.k)}]}
