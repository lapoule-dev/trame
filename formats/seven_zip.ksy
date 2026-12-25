meta:
  id: seven_zip
  title: 7z archive
  license: MIT
  endian: le
doc-ref: https://py7zr.readthedocs.io/en/latest/archive_format.html
seq:
  - id: magic
    contents: [55, 122, 188, 175, 39, 28]
  - id: version
    size: 2
  - id: start_header_crc
    type: u4
    -relation: {checksum: crc32, first: next_header_offset, last: next_header_crc}
  - id: next_header_offset
    type: u8
  - id: next_header_size
    type: u8
  - id: next_header_crc
    type: u4
