# expr/array or structure in an instance that depends on where the stream is
# gives z: 122
seq:
  - {id: z, type: u1, if: "w[0] == 20"}
instances:
  w: {value: "[_io.pos, 300]"}
