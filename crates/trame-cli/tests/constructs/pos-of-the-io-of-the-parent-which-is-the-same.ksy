# pos of the io of the parent, which is the same
# gives z: {"v":122,"w":121}
seq:
  - {id: z, type: ch}
types:
  ch: {seq: [{id: v, type: u1}, {id: w, type: u1, if: _parent._io.pos == _io.pos}]}
