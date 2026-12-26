meta:
  id: git_pack
  title: Git pack
  license: MIT
  endian: be
doc: |
  Of a repository whose objects are named by SHA-1: nothing in the file says
  so. The objects are left as bytes: each is compressed and does not say in how
  many bytes, so that only decoding one tells where the next starts.
doc-ref: https://git-scm.com/docs/pack-format
seq:
  - id: magic
    contents: [80, 65, 67, 75]
  - id: version
    type: u4
    valid:
      any-of: [2, 3]
  - id: num_objects
    type: u4
  - id: objects
    size: _io.size - _io.pos - 20
  - id: checksum
    size: 20
    -relation: {checksum: sha1, first: magic, last: objects}
