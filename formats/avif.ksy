meta:
  id: avif
  title: AVIF image
  license: MIT
  endian: be
  imports:
    - iso_boxes
doc-ref: https://aomediacodec.github.io/av1-avif/
seq:
  - id: len
    type: u4
  - id: type
    contents: [102, 116, 121, 112]
  - id: body
    type: body
    size: len - 8
  - id: after
    type: iso_boxes
types:
  body:
    seq:
      - id: major_brand
        contents: [97, 118, 105, 102]
      - id: minor_version
        type: u4
      - id: compatible_brands
        size: 4
        repeat: eos
