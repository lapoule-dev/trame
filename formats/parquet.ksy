meta:
  id: parquet
  title: Apache Parquet
  license: MIT
  endian: le
doc-ref: https://parquet.apache.org/docs/file-format/
seq:
  - id: magic
    contents: [80, 65, 82, 49]
  - id: row_groups
    size: _io.size - 12 - len_footer_at_end
  - id: footer
    size: len_footer_at_end
  - id: len_footer
    type: u4
  - id: magic_end
    contents: [80, 65, 82, 49]
instances:
  len_footer_at_end:
    pos: _io.size - 8
    type: u4
