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
    size: 157
  - id: magic
    contents: [117, 115, 116, 97, 114]
  - id: rest
    size: 250
