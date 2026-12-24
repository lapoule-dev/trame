meta:
  id: npy
  title: NumPy array
  license: MIT
  endian: le
doc-ref: https://numpy.org/doc/stable/reference/generated/numpy.lib.format.html
seq:
  - id: magic
    contents: [147, 78, 85, 77, 80, 89]
  - id: major
    contents: [1]
  - id: minor
    type: u1
  - id: len_header
    type: u2
  - id: header
    size: len_header
