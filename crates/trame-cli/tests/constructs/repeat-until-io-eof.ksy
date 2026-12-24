# repeat until _io.eof
# gives z: {"v":[122,121,120]}
seq:
  - {id: z, size: 3, type: se}
types:
  se: {seq: [{id: v, type: u1, repeat: until, repeat-until: _io.eof}]}
