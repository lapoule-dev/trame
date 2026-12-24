meta:
  id: git_pack
  title: Git pack
  license: MIT
  endian: be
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
