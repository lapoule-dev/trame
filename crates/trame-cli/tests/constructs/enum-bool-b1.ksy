# enum bool b1
# The words are booleans in YAML 1.1, and the names are theirs.
# gives z: {"name":"false","value":0}
seq:
  - {id: z, type: b1, enum: bb::eb}
types:
  bb: {enums: {eb: {0: no, 1: yes}}}
