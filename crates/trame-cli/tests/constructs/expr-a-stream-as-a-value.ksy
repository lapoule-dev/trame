# expr/a stream as a value
# What a function is handed: `same` does not look at it.
# gives z: "7a"
seq:
  - {id: z, size: 1, process: same(_io)}
