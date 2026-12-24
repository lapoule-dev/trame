meta:
  id: ilbm
  title: ILBM image
  license: MIT
  endian: be
doc-ref: https://wiki.amigaos.net/wiki/ILBM_IFF_Interleaved_Bitmap
seq:
  - id: magic
    contents: [70, 79, 82, 77]
  - id: len
    type: u4
  - id: body
    type: body
    size: len
types:
  body:
    seq:
      - id: form
        contents: [73, 76, 66, 77]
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
