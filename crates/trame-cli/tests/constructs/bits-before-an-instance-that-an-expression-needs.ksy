# bits/before an instance that an expression needs
# Bits: `7a 79 78 77` is 011 11010 01111001 01111000 01110111. To read the
# instance moves the stream, which forgets the rest of the byte.
# gives z: 15
# missing
seq:
  - {id: x, type: b3}
  - {id: z, type: b5, if: "pts[0].x == 5"}
