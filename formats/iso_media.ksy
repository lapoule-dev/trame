meta:
  id: iso_media
  title: ISO base media file that starts with ftyp
  license: MIT
  endian: be
  imports:
    - iso_boxes
doc-ref: https://mp4ra.org/registered-types/brands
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
        size: 4
      - id: minor_version
        type: u4
      - id: compatible_brands
        size: 4
        repeat: eos
