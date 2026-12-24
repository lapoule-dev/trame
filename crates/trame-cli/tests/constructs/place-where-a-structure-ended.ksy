# place where a structure ended
# gives w: "79"
seq:
  - {id: l, type: lw}
  - {id: w, size: l.at - 20}
types:
  lw: {seq: [{id: x, type: u1}], instances: {at: {value: _io.pos}}}
