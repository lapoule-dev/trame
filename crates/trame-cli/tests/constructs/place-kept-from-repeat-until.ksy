# place kept from repeat-until
# gives w: "77"
seq:
  - {id: u, type: u1, repeat: until, repeat-until: at == 21 and _ == 120}
  - {id: w, size: at - 20}
instances:
  at: {value: _io.pos}
