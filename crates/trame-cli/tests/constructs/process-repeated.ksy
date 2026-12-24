# process repeated
# gives z: ["7b","78"]
seq:
  - {id: z, size: 1, process: xor(1), repeat: expr, repeat-expr: 2}
