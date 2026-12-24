# value bytes used
# gives z: "7a"
seq:
  - {id: z, size: "vb.length - vb[1]", if: "vb == b"}
instances:
  vb: {value: b}
