# expr/element of a list at a place that is not a constant, asked for more than its number
# gives z: 121
seq:
  - {id: x, type: sub}
  - {id: z, type: u1, if: "[sb, x][n - 1].q == 122"}
