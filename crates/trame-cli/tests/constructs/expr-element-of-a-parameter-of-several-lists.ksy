# expr/element of a parameter (of several lists)
# The type is handed an array that is read, and a list of another length.
# gives z: {"a":119,"v":122}
# missing
seq:
  - {id: x, type: u1, repeat: expr, repeat-expr: n + 1}
  - {id: z, type: pa(x)}
  - {id: y, type: "pa([n, 300])", if: n == 9}
types:
  pa: {params: [{id: p, type: "u1[]"}], seq: [{id: a, type: u1}, {id: v, type: u1, if: "p[a - 118] == 121"}]}
