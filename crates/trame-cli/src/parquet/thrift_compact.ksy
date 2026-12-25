meta:
  id: thrift_compact
  title: A structure in the compact protocol of Thrift
  license: MIT
doc-ref: https://github.com/apache/thrift/blob/master/doc/specs/thrift-compact-protocol.md
doc: |
  The metadata of Parquet are such structures: the footer, and the header of
  each page. A structure is a list of fields up to a byte 0. A field says
  its type, on the four low bits of its first byte, and its number, as a
  difference from the one before on the four high bits, or in full after a
  difference of 0. Whoever reads the data finds the fields by their numbers.

  Every value takes a byte at least, but for a boolean field, which is its
  type: 1 for true, 2 for false. So a list is never longer than the file.
seq:
  - {id: fields, type: field, repeat: until, repeat-until: _.header == 0}
types:
  field:
    seq:
      - id: header
        type: u1
        valid: {expr: '_ == 0 or ((_ & 15) != 0 and (_ & 15) < 14)'}
      - {id: number, type: number, if: header != 0 and header < 16}
      - id: value
        if: (header & 15) > 2
        type:
          switch-on: header & 15
          cases:
            3: u1
            4: number
            5: number
            6: number
            7: eight
            8: binary
            9: list
            10: list
            11: map
            12: thrift_compact
            13: sixteen
  # Seven bits for each byte, the lowest first, up to a byte under 128. Here
  # a number is signed: 0, -1, 1, -2 are written 0, 1, 2, 3.
  number:
    seq:
      - {id: groups, type: u1, repeat: until, repeat-until: _ < 128}
  # The same, not signed, where the description needs it: up to 2^28.
  length:
    seq:
      - {id: a, type: u1}
      - {id: b, type: u1, if: a > 127}
      - {id: c, type: u1, if: a > 127 and b > 127}
      - {id: d, type: u1, if: a > 127 and b > 127 and c > 127, valid: {max: 127}}
    instances:
      value:
        value: >-
          a < 128 ? a :
          b < 128 ? (a & 127) + b * 128 :
          c < 128 ? (a & 127) + (b & 127) * 128 + c * 16384 :
          (a & 127) + (b & 127) * 128 + (c & 127) * 16384 + d * 2097152
  binary:
    seq:
      - {id: len, type: length}
      - {id: bytes, size: len.value}
  eight: {seq: [{id: bytes, size: 8}]}
  sixteen: {seq: [{id: bytes, size: 16}]}
  list:
    seq:
      - id: header
        type: u1
        valid: {expr: '_ == 0 or ((_ & 15) != 0 and (_ & 15) < 14)'}
      - {id: long, type: length, if: header >= 240}
      - id: items
        type:
          switch-on: header & 15
          cases:
            1: u1
            2: u1
            3: u1
            4: number
            5: number
            6: number
            7: eight
            8: binary
            9: list
            10: list
            11: map
            12: thrift_compact
            13: sixteen
        repeat: expr
        repeat-expr: 'header >= 240 ? long.value : header >> 4'
  map:
    seq:
      - {id: len, type: length}
      - id: kinds
        type: u1
        if: len.value != 0
        valid: {expr: '(_ & 15) != 0 and (_ & 15) < 14 and _ >= 16 and _ < 224'}
      - {id: entries, type: 'entry(kinds)', repeat: expr, repeat-expr: len.value, if: len.value != 0}
  entry:
    params: [{id: kinds, type: u1}]
    seq:
      - {id: key, type: 'element(kinds >> 4)'}
      - {id: value, type: 'element(kinds & 15)'}
  element:
    params: [{id: kind, type: u1}]
    seq:
      - id: value
        type:
          switch-on: kind
          cases:
            1: u1
            2: u1
            3: u1
            4: number
            5: number
            6: number
            7: eight
            8: binary
            9: list
            10: list
            11: map
            12: thrift_compact
            13: sixteen
