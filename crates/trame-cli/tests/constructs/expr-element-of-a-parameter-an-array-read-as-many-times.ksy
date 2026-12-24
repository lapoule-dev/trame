# expr/element of a parameter (an array read as many times as a field says, at a place that its type reads)
# An element of a list of a length that no description says.
# gives z: {"a":119,"v":122}
# missing
seq:
  - {id: x, type: u1, repeat: expr, repeat-expr: n + 1}
  - {id: z, type: pa(x)}
types:
  pa: {params: [{id: p, type: "u1[]"}], seq: [{id: a, type: u1}, {id: v, type: u1, if: "p[a - 118] == 121"}]}
