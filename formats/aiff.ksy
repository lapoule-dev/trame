meta:
  id: aiff
  title: AIFF audio
  license: MIT
  endian: be
doc-ref: https://www.mmsp.ece.mcgill.ca/Documents/AudioFormats/AIFF/AIFF.html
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
        contents: [65, 73, 70, 70]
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
