# terminator consume false
# gives z2: "x"
seq:
  - {id: z, terminator: 0x78, consume: false}
  - {id: z2, type: str, size: 1}
