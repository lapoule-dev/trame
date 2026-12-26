meta:
  id: npy
  title: NumPy array
  license: MIT
  endian: le
doc: |
  The elements are numbers when descr, the first key of the header, is the
  type of a whole number or of a float. They are bytes otherwise.
doc-ref: https://numpy.org/doc/stable/reference/generated/numpy.lib.format.html
seq:
  - id: magic
    contents: [147, 78, 85, 77, 80, 89]
  - id: major
    type: u1
    valid:
      any-of: [1, 2, 3]
  - id: minor
    type: u1
  - id: len_header
    type:
      switch-on: major
      cases:
        1: u2
        _: u4
  - id: header
    type: str
    size: len_header
    encoding: UTF-8
    doc: |
      A dictionary in Python, then spaces for the data to start at a multiple
      of 64, and the end of the line. Its shape says how many elements there
      are.
  - id: data
    size-eos: true
    type:
      switch-on: header.substring(0, 15)
      cases:
        '"{''descr'': ''<f8''"': elements_f8le
        '"{''descr'': ''<f4''"': elements_f4le
        '"{''descr'': ''<i8''"': elements_s8le
        '"{''descr'': ''<i4''"': elements_s4le
        '"{''descr'': ''<i2''"': elements_s2le
        '"{''descr'': ''|i1''"': elements_s1
        '"{''descr'': ''<u8''"': elements_u8le
        '"{''descr'': ''<u4''"': elements_u4le
        '"{''descr'': ''<u2''"': elements_u2le
        '"{''descr'': ''|u1''"': elements_u1
        '"{''descr'': ''>f8''"': elements_f8be
        '"{''descr'': ''>f4''"': elements_f4be
        '"{''descr'': ''>i8''"': elements_s8be
        '"{''descr'': ''>i4''"': elements_s4be
        '"{''descr'': ''>i2''"': elements_s2be
        '"{''descr'': ''>u8''"': elements_u8be
        '"{''descr'': ''>u4''"': elements_u4be
        '"{''descr'': ''>u2''"': elements_u2be
types:
  elements_f8le:
    seq:
      - id: elements
        type: f8le
        repeat: eos
  elements_f4le:
    seq:
      - id: elements
        type: f4le
        repeat: eos
  elements_s8le:
    seq:
      - id: elements
        type: s8le
        repeat: eos
  elements_s4le:
    seq:
      - id: elements
        type: s4le
        repeat: eos
  elements_s2le:
    seq:
      - id: elements
        type: s2le
        repeat: eos
  elements_s1:
    seq:
      - id: elements
        type: s1
        repeat: eos
  elements_u8le:
    seq:
      - id: elements
        type: u8le
        repeat: eos
  elements_u4le:
    seq:
      - id: elements
        type: u4le
        repeat: eos
  elements_u2le:
    seq:
      - id: elements
        type: u2le
        repeat: eos
  elements_u1:
    seq:
      - id: elements
        type: u1
        repeat: eos
  elements_f8be:
    seq:
      - id: elements
        type: f8be
        repeat: eos
  elements_f4be:
    seq:
      - id: elements
        type: f4be
        repeat: eos
  elements_s8be:
    seq:
      - id: elements
        type: s8be
        repeat: eos
  elements_s4be:
    seq:
      - id: elements
        type: s4be
        repeat: eos
  elements_s2be:
    seq:
      - id: elements
        type: s2be
        repeat: eos
  elements_u8be:
    seq:
      - id: elements
        type: u8be
        repeat: eos
  elements_u4be:
    seq:
      - id: elements
        type: u4be
        repeat: eos
  elements_u2be:
    seq:
      - id: elements
        type: u2be
        repeat: eos
