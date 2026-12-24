# place as a key
# gives w: "6f"
seq:
  - {id: w, size: 1, process: xor(at)}
instances:
  at: {value: _io.pos}
