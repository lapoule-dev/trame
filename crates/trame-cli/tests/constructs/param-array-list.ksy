# param array list
# gives z: {"v":122}
seq:
  - {id: z, type: "pa([300, 2])"}
types:
  pa: {params: [{id: p, type: "u2[]"}], seq: [{id: v, type: u1, if: 'p[0] == 300'}]}
