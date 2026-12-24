# param array struct
# gives z: {"v":122}
seq:
  - {id: z, type: pa(pts)}
types:
  pa: {params: [{id: p, type: "pt[]"}], seq: [{id: v, type: u1, if: 'p[0].x == 5'}]}
