# param array bytes
# gives z: {"v":122,"k":121,"b0":"05030109"}
seq:
  - {id: z, type: "pa([b, b])"}
types:
  pa: {params: [{id: p, type: "bytes[]"}], seq: [{id: v, type: u1, if: 'p[0] == b0'}, {id: k, type: u1, if: p.size == 2}], instances: {b0: {value: "[5,3,1,9].as<bytes>"}}}
