# valid string other field
# gives z2: "zyxw"
seq:
  - {id: z, type: str, size: 4}
  - {id: z2, type: str, size: 4, valid: z}
