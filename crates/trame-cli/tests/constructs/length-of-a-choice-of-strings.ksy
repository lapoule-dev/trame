# length of a choice of strings
# gives z: "7877"
seq:
  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, size: x.length}
