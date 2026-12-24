# param string as switch
# gives z: {"v":122}
seq:
  - {id: z, type: pa(s)}
types:
  pa: {params: [{id: p, type: str}], seq: [{id: v, type: {switch-on: p, cases: {'"AbcA"': u1, _: u2}}}]}
