meta:
  id: tar_ustar
  title: tar archive, ustar
  license: MIT
  endian: le
  encoding: ASCII
doc-ref: https://pubs.opengroup.org/onlinepubs/9699919799/utilities/pax.html
seq:
  - id: name
    size: 100
  - id: numbers
    size: 48
  - id: checksum
    type: str
    size: 8
    -relation: {checksum: sum, first: name, last: rest, self: 0x20, base: 8}
  - id: link
    size: 101
  - id: magic
    contents: [117, 115, 116, 97, 114]
  - id: rest
    size: 250
