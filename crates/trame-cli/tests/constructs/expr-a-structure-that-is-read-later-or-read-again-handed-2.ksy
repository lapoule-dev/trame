# expr/a structure that is read later or read again, handed (by an instance)
# What was read ahead is recorded nowhere once it was.
# gives k: {"b":122,"x":"41"}
# missing
seq:
  - {id: k, type: kid}
  - {id: z, type: sub}
types:
  kid:
    seq: [{id: b, type: u1}]
    instances: {x: {pos: 0, size: 1, process: same(_root.z)}}
