# bits/before an instance that an expression needs (of another structure of the stream)
# Whether something asked for it before is told from one structure to the other.
# gives z: {"a":3,"b":15}
seq:
  - {id: z, type: beg}
types:
  beg: {seq: [{id: a, type: b3}, {id: b, type: b5, if: "_root.en.to_i == 3"}]}
