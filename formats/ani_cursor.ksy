meta:
  id: ani_cursor
  title: Animated cursor (ANI)
  license: MIT
  endian: le
doc-ref: https://www.daubnet.com/en/file-format-ani
seq:
  - id: magic
    contents: [82, 73, 70, 70]
  - id: len
    type: u4
  - id: body
    type: body
    size: len
types:
  body:
    seq:
      - id: form
        contents: [65, 67, 79, 78]
      - id: chunks
        type: chunk
        repeat: eos
  chunk:
    seq:
      - id: id
        size: 4
      - id: len
        type: u4
      - id: data
        size: len
      - id: padding
        size: len % 2
