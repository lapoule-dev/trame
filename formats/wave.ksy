meta:
  id: wave
  title: WAVE audio in RIFF
  license: MIT
  endian: le
doc-ref: http://soundfile.sapp.org/doc/WaveFormat/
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
        contents: [87, 65, 86, 69]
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
