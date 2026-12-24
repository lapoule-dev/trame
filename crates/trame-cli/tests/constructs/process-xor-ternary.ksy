# process xor ternary
# gives z: "7f7a"
seq:
  - {id: z, size: 2, process: "xor(n == 2 ? b : [1].as<bytes>)"}
