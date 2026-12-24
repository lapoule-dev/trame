# expr/_io in what is read in another stream
# gives z: "7a79"
# missing
seq:
  - {id: z, size: "l[1].v - 1"}
types:
  r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 52}]}
instances:
  l: {io: sb._io, pos: 0, type: r(_io.size), repeat: expr, repeat-expr: 2}
