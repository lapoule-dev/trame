# aliases and merged keys
# gives w: 120
seq:
  - &one {id: u, type: u1}
  - {<<: *one, id: v}
  - {<<: [{id: w}, *one]}
