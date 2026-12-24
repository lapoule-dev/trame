# process/on a string
# gives z: "z"
seq:
  - {id: z, size: 1, process: xor(1), type: {switch-on: n, cases: {2: str, _: sub}}}
