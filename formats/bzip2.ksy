meta:
  id: bzip2
  title: bzip2
  license: MIT
  endian: le
doc-ref: https://en.wikipedia.org/wiki/Bzip2#File_format
seq:
  - id: magic
    contents: [66, 90, 104]
  - id: level
    type: u1
    valid:
      any-of: [49, 50, 51, 52, 53, 54, 55, 56, 57]
