meta:
  id: soundfont2
  title: SoundFont 2
  license: MIT
  endian: le
doc-ref: http://www.synthfont.com/sfspec24.pdf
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
        contents: [115, 102, 98, 107]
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
