# param int widths
# gives z: {"v":122}
seq:
  - {id: z, type: "pa(true, neg, 7)"}
types:
  pa: {params: [{id: p, type: bool}, {id: r, type: s8}, {id: t, type: b3}], seq: [{id: v, type: u1, if: p and r < 0 and t == 7}]}
