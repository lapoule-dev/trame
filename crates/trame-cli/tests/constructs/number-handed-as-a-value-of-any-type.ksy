# number handed as a value of any type
# Parameters of any type, which are cast.
# gives z: {"v":122}
seq:
  - {id: z, type: pa(n)}
types:
  pa: {params: [{id: p, type: any}], seq: [{id: v, type: u1, if: p.as<u1> == 2}]}
