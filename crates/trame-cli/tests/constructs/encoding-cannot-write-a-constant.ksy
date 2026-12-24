# encoding/cannot write a constant
# gives z: 122
seq:
  - {id: z, type: u1, if: 'b.to_s("ASCII") != "\ufffd"'}
