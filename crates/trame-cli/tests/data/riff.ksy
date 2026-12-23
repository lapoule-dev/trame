meta:
  id: riff
  endian: le
  encoding: ASCII
seq:
  - id: magic
    contents: RIFF
  - id: size
    type: u4
  - id: body
    type: body
    size: size
types:
  body:
    seq:
      - id: form
        type: str
        size: 4
      - id: chunks
        type: chunk
        repeat: eos
  chunk:
    seq:
      - id: id
        type: str
        size: 4
      - id: size
        type: u4
      - id: data
        size: size
      - id: pad
        size: size % 2
