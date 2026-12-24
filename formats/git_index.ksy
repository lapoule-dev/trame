meta:
  id: git_index
  title: Git index
  license: MIT
  endian: be
doc-ref: https://git-scm.com/docs/index-format
seq:
  - id: magic
    contents: [68, 73, 82, 67]
  - id: version
    type: u4
    valid:
      any-of: [2, 3, 4]
  - id: num_entries
    type: u4
