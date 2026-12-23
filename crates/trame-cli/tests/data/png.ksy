meta:
  id: png
  endian: be
seq:
  - id: signature
    contents: [0x89, "PNG", 13, 10, 26, 10]
  - id: chunks
    type: chunk
    repeat: eos
types:
  chunk:
    seq:
      - id: length
        type: u4
      - id: type
        type: u4
        enum: chunk_types
      - id: body
        size: length
        type:
          switch-on: type
          cases:
            'chunk_types::ihdr': header
      - id: crc
        type: u4
  header:
    seq:
      - id: width
        type: u4
      - id: height
        type: u4
      - id: bit_depth
        type: u1
      - id: color_type
        type: u1
        enum: color_types
      - id: compression
        type: u1
      - id: filter
        type: u1
      - id: interlaced
        type: b8
enums:
  chunk_types:
    0x49484452: ihdr
    0x49444154: idat
    0x49454e44: iend
  color_types:
    0: greyscale
    2: truecolor
    3: indexed
    4: greyscale_alpha
    6: truecolor_alpha
