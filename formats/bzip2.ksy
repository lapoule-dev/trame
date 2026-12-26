meta:
  id: bzip2
  title: bzip2
  license: MIT
  endian: be
doc: |
  The header of the first block. What comes after it is left as bytes: every
  code starts on any bit, and so does each of the other blocks.
doc-ref: https://en.wikipedia.org/wiki/Bzip2#File_format
seq:
  - id: magic
    contents: [66, 90, 104]
  - id: level
    type: u1
    valid:
      any-of: [49, 50, 51, 52, 53, 54, 55, 56, 57]
    doc: The most that a block holds, in 100 000 bytes, as a digit.
  - id: kind
    type: b48
    enum: kind
    valid:
      any-of: ['kind::block', 'kind::end']
  - id: crc32
    type: u4
    doc: Of what the block decodes to, or of the whole stream at its end.
    -relation: {checksum: unknown, first: block, last: data, if: kind == kind::block}
  - id: block
    type: block
    if: kind == kind::block
  - id: data
    size-eos: true
types:
  block:
    seq:
      - id: is_randomized
        type: b1
      - id: origin
        type: b24
        doc: Where the first row stands once the rotations are sorted.
      - id: used_ranges
        type: b16
        doc: Of 16 values each, those that hold a byte of the block, the first first.
      - id: first_bits
        type: b7
        doc: Of the data.
enums:
  kind:
    0x177245385090: end
    0x314159265359: block
