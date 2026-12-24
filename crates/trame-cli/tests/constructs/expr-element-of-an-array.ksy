# expr/element of an array
# gives z: 122
seq:
  - {id: z, type: u1, if: "w[0][1] == 300"}
instances:
  w: {value: "[[n, 300], [n, 400]]"}
