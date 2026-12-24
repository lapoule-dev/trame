# structure under an if
# gives w: "79"
seq:
  - {id: l, type: lw}
  - {id: w, size: o.x - 121}
types:
  lw: {seq: [{id: x, type: u1}]}
instances:
  o: {value: l, if: l.x > 0}
