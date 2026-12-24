meta:
  id: flac
  title: FLAC
  license: MIT
  endian: be
doc-ref: https://www.rfc-editor.org/rfc/rfc9639
seq:
  - id: magic
    contents: [102, 76, 97, 67]
  - id: is_last
    type: b1
  - id: block_type
    type: b7
  - id: len
    size: 3
