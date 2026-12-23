meta:
  id: mixed
  endian: le
  encoding: UTF-8
seq:
  - id: magic
    contents: MIX
  - id: version
    type: u1
  - id: flags
    type: flags
  - id: head
    type: head
  - id: name
    type: str
    size: head.name_size
    pad-right: 0x20
  - id: title
    type: strz
  - id: ratio
    type: f4
  - id: count
    type: u1
  - id: records
    type: record
    repeat: expr
    repeat-expr: count
  - id: rest
    size-eos: true
types:
  flags:
    seq:
      - id: compressed
        type: b1
      - id: level
        type: b3
        enum: levels
      - id: spare
        type: b4
  head:
    seq:
      - id: name_size
        type: u1
  record:
    seq:
      - id: kind
        type: u1
        enum: kinds
      - id: value
        type:
          switch-on: kind
          cases:
            'kinds::small': u1
            'kinds::wide': s2
            'kinds::pair': pair
  pair:
    seq:
      - id: left
        type: u1
      - id: right
        type: u1
enums:
  kinds:
    1: small
    2: wide
    3: pair
  levels:
    0: none
    5: high
