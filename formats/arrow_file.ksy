meta:
  id: arrow_file
  title: Apache Arrow IPC file
  license: MIT
  endian: le
doc-ref: https://arrow.apache.org/docs/format/Columnar.html#ipc-file-format
seq:
  - id: magic
    contents: [65, 82, 82, 79, 87, 49]
  - id: padding
    contents: [0, 0]
  - id: stream
    size: _io.size - 14
  - id: magic_end
    contents: [65, 82, 82, 79, 87, 49]
