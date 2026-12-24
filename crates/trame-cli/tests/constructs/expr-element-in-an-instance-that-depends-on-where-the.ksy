# expr/element in an instance that depends on where the stream is
# gives z: 122
seq:
  - {id: z, type: u1, if: "w == 5"}
instances:
  w: {value: "arr[_io.pos - 20]"}
