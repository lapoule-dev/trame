# type self recursive
# gives z: {"v":122,"nx":{"v":121,"nx":{"v":120}}}
seq:
  - {id: z, type: rec}
types:
  rec: {seq: [{id: v, type: u1}, {id: nx, type: rec, if: v != 0x78}]}
