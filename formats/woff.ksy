meta:
  id: woff
  title: WOFF font
  license: MIT
  endian: be
doc-ref: https://www.w3.org/TR/WOFF/
seq:
  - id: magic
    contents: [119, 79, 70, 70]
  - id: flavor
    type: u4
  - id: length
    type: u4
  - id: num_tables
    type: u2
  - id: reserved
    type: u2
  - id: sizes
    size: 28
  - id: tables
    size: 20
    repeat: expr
    repeat-expr: num_tables
