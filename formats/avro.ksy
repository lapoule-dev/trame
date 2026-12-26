meta:
  id: avro
  title: Apache Avro object container
  license: MIT
  endian: le
doc: |
  The metadata, and the blocks of records. The records are left as bytes: how
  they are laid out is said by the schema that the metadata holds.
doc-ref: https://avro.apache.org/docs/1.11.1/specification/#object-container-files
seq:
  - id: magic
    contents: [79, 98, 106, 1]
  - id: metadata
    type: metadata
    repeat: until
    repeat-until: _.count.value == 0
  - id: sync
    size: 16
  - id: blocks
    type: block
    repeat: eos
types:
  metadata:
    doc: |
      Some entries of the map, which ends with none. A count below zero is
      followed by the size of the entries in bytes.
    seq:
      - id: count
        type: long
      - id: len_entries
        type: long
        if: count.value < 0
      - id: entries
        type: entry
        repeat: expr
        repeat-expr: 'count.value < 0 ? -count.value : count.value'
  entry:
    seq:
      - id: len_key
        type: long
      - id: key
        type: str
        size: len_key.value
        encoding: UTF-8
      - id: len_value
        type: long
      - id: value
        size: len_value.value
  block:
    seq:
      - id: num_records
        type: long
      - id: len_records
        type: long
      - id: records
        size: len_records.value
      - id: sync
        size: 16
        valid: _root.sync
  long:
    doc: |
      A number in groups of seven bits, the lowest first. The lowest bit of
      all tells the numbers below zero from the others.
    doc-ref: https://avro.apache.org/docs/1.11.1/specification/#primitive-types-1
    seq:
      - id: groups
        type: 'group(_index, _index != 0 ? groups[_index - 1].so_far : 0)'
        repeat: until
        repeat-until: not _.goes_on
    instances:
      value:
        value: '(groups.last.so_far >> 1) ^ -(groups.last.so_far & 1)'
  group:
    params:
      - id: index
        type: u1
      - id: before
        type: u8
    seq:
      - id: goes_on
        type: b1
        valid: 'index < 9 and goes_on'
      - id: bits
        type: b7
    instances:
      so_far:
        value: before + (bits << 7 * index)
