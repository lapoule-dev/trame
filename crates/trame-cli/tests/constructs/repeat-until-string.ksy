# repeat until _ string
# gives z: ["z","y","x"]
seq:
  - {id: z, type: str, size: 1, repeat: until, repeat-until: _ == "x"}
