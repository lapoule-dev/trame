# parent expr
# gives z: {"v":122}
seq:
  - {id: z, type: ch, parent: sb}
types:
  ch: {seq: [{id: v, type: u1, if: _parent.q == 5}]}
