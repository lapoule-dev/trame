# values asked of an instance that reads what it is in
# gives z: {"v":122,"w":{"v":5,"w":{"path":"z/w"},"c":{"path":"z/w"},"x":6,"y":3},"c":{"path":"z/w"},"x":6,"y":3}
seq:
  - {id: z, type: se}
types:
  se:
    seq: [{id: v, type: u1}]
    instances:
      w: {pos: 4, type: se}
      c: {value: w.as<se>}
      x: {value: w.w.w.v + 1}
      y: {pos: w.v, type: u1}
