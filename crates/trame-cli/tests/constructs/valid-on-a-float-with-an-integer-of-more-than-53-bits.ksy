# valid/on a float with an integer of more than 53 bits
# gives z: 122
seq:
  - {id: x, type: f4, valid: {min: 0x20000000000001}}
  - {id: z, type: u1}
