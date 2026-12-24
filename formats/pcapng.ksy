meta:
  id: pcapng
  title: pcapng capture
  license: MIT
  endian: le
doc-ref: https://www.ietf.org/archive/id/draft-ietf-opsawg-pcapng-02.html
seq:
  - id: magic
    contents: [10, 13, 13, 10]
  - id: len
    type: u4
  - id: body
    size: len - 8
