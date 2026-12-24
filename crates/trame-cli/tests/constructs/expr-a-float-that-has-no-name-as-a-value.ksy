# expr/a float that has no name as a value
# gives z: 122
seq:
  - {type: f4, repeat: until, repeat-until: _ > 1.0}
  - {id: z, type: u1}
