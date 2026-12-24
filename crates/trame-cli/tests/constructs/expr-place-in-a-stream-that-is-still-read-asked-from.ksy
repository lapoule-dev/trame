# expr/place in a stream that is still read, asked from another structure
# gives z: {"v":122}
# missing
seq:
  - {id: z, type: pa(_io)}
types:
  pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 20}]}
