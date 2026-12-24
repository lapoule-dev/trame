meta:
  id: riff_file
  title: RIFF file
  license: MIT
  endian: le
doc-ref: https://learn.microsoft.com/en-us/windows/win32/xaudio2/resource-interchange-file-format--riff-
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
        size: 4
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
