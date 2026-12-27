meta:
  id: xz
  title: xz
  license: MIT
  endian: le
doc: |
  Every block, down to the chunks of LZMA2 that its data is made of: what is
  compressed is left as bytes.
doc-ref: https://tukaani.org/xz/xz-file-format.txt
seq:
  - id: magic
    contents: [253, 55, 122, 88, 90, 0]
  - id: stream
    type: stream
  - id: more
    type: padding_or_stream
    repeat: eos
types:
  padding_or_stream:
    seq:
      - id: start
        type: u1
        valid:
          any-of: [0, 253]
      - id: padding
        contents: [0, 0, 0]
        if: start == 0
      - id: rest_of_magic
        contents: [55, 122, 88, 90, 0]
        if: start != 0
      - id: stream
        type: stream
        if: start != 0
  stream:
    seq:
      - id: flags
        type: flags
      - id: flags_crc32
        type: u4
        -relation: {checksum: crc32, field: flags}
      - id: parts
        type: 'part(_index != 0 ? parts[_index - 1].num_blocks : 0)'
        repeat: until
        repeat-until: _.len_header == 0
        doc: The blocks, then the index.
      - id: footer
        type: footer
      - id: end
        contents: [89, 90]
  flags:
    seq:
      - id: reserved
        contents: [0]
      - id: check
        type: u1
        enum: check
        valid:
          expr: _.to_i < 16
    instances:
      len_check:
        value: 'check.to_i == 0 ? 0 : check.to_i < 4 ? 4 : check.to_i < 7 ? 8 : check.to_i < 10 ? 16 : check.to_i < 13 ? 32 : 64'
  part:
    params:
      - id: num_blocks_before
        type: u8
    seq:
      - id: len_header
        type: u1
        doc: In fours of bytes, one less. 0 for the index.
      - id: header
        type: block_header
        size: 4 * len_header - 1
        if: len_header != 0
      - id: header_crc32
        type: u4
        if: len_header != 0
        -relation: {checksum: crc32, first: len_header, last: header}
      - id: block
        type: block
        if: len_header != 0
      - id: index
        type: index(num_blocks_before)
        if: len_header == 0
      - id: index_crc32
        type: u4
        if: len_header == 0
        -relation: {checksum: crc32, first: len_header, last: index}
    instances:
      num_blocks:
        value: num_blocks_before + 1
  block:
    seq:
      - id: chunks
        type: 'chunk(_index != 0 ? chunks[_index - 1].len_so_far : 0, _index != 0 ? chunks[_index - 1].len_uncompressed_so_far : 0)'
        repeat: until
        repeat-until: _.control == 0
      - id: padding
        size: -chunks.last.len_so_far % 4
        valid:
          expr: _.length == 0 or (_[0] == 0 and _[_.length - 1] == 0)
      - id: check
        size: _parent._parent.flags.len_check
        doc: Of what is decoded.
        -relation: {checksum: unknown, field: chunks, if: _parent._parent.flags.len_check != 0}
    instances:
      len_unpadded:
        value: 4 * _parent.len_header + 4 + chunks.last.len_so_far + _parent._parent.flags.len_check
      len_uncompressed:
        value: chunks.last.len_uncompressed_so_far
  block_header:
    seq:
      - id: num_filters_less_1
        type: b2le
      - id: reserved
        type: b4le
        valid: 0
      - id: has_len_compressed
        type: b1le
      - id: has_len_uncompressed
        type: b1le
      - id: len_compressed
        type: number
        if: has_len_compressed
      - id: len_uncompressed
        type: number
        if: has_len_uncompressed
      - id: filters
        type: filter
        repeat: expr
        repeat-expr: num_filters_less_1 + 1
      - id: padding
        type: u1
        valid: 0
        repeat: eos
  filter:
    seq:
      - id: id
        type: number
      - id: len_properties
        type: number
      - id: properties
        size: len_properties.value
        type:
          switch-on: kind
          cases:
            filter_kind::delta: delta
            filter_kind::lzma2: lzma2
            filter_kind::x86: jumps
            filter_kind::power_pc: jumps
            filter_kind::ia64: jumps
            filter_kind::arm: jumps
            filter_kind::arm_thumb: jumps
            filter_kind::sparc: jumps
            filter_kind::arm64: jumps
            filter_kind::riscv: jumps
    instances:
      kind:
        value: id.value
        enum: filter_kind
  delta:
    seq:
      - id: distance_less_1
        type: u1
  jumps:
    seq:
      - id: ofs_start
        type: u4
        if: not _io.eof
  lzma2:
    seq:
      - id: raw_len_dictionary
        type: u1
        valid:
          max: 40
    instances:
      len_dictionary:
        value: 'raw_len_dictionary == 40 ? 0xffffffff : (2 | raw_len_dictionary & 1) << raw_len_dictionary / 2 + 11'
  chunk:
    doc-ref: https://en.wikipedia.org/wiki/LZMA#LZMA2_format
    params:
      - id: len_before
        type: u8
      - id: len_uncompressed_before
        type: u8
    seq:
      - id: control
        type: u1
        valid:
          expr: _ < 3 or _ >= 128
        doc: |
          0 for the end, 1 and 2 for data that is not compressed. From 128 on,
          what is reset, then the highest five bits of the length once decoded.
      - id: len_uncompressed_less_1
        type: u2be
        if: control != 0
      - id: len_data_less_1
        type: u2be
        if: control >= 128
      - id: properties
        type: u1
        if: control >= 192
      - id: data
        size: '(control >= 128 ? len_data_less_1 : len_uncompressed_less_1) + 1'
        if: control != 0
    instances:
      len_so_far:
        value: 'len_before + (control == 0 ? 1 : control < 128 ? 4 + len_uncompressed_less_1 : (control < 192 ? 6 : 7) + len_data_less_1)'
      len_uncompressed_so_far:
        value: 'len_uncompressed_before + (control == 0 ? 0 : 1 + len_uncompressed_less_1 + (control < 128 ? 0 : (control & 31) << 16))'
  index:
    params:
      - id: num_blocks
        type: u8
    seq:
      - id: num_records
        type: worked_out(num_blocks)
      - id: records
        type: 'record(_index, _index != 0 ? records[_index - 1].len_so_far : 0)'
        repeat: expr
        repeat-expr: num_blocks
      - id: padding
        size: -len_unpadded % 4
        valid:
          expr: _.length == 0 or (_[0] == 0 and _[_.length - 1] == 0)
    instances:
      len_unpadded:
        value: '1 + num_records.num_groups + (num_blocks != 0 ? records.last.len_so_far : 0)'
  record:
    params:
      - id: index
        type: u8
      - id: len_before
        type: u8
    seq:
      - id: len_unpadded
        type: worked_out(_parent._parent._parent.parts[index].block.len_unpadded)
        doc: Of the block, without its padding.
      - id: len_uncompressed
        type: worked_out(_parent._parent._parent.parts[index].block.len_uncompressed)
    instances:
      len_so_far:
        value: len_before + len_unpadded.num_groups + len_uncompressed.num_groups
  footer:
    seq:
      - id: crc32
        type: u4
        -relation: {checksum: crc32, first: len_index, last: check}
      - id: len_index
        type: u4
        valid: (_parent.parts.last.index.len_unpadded + 3) / 4
        -relation: {value: (_parent.parts.last.index.len_unpadded + 3) / 4}
        doc: In fours of bytes, one less.
      - id: reserved
        contents: [0]
      - id: check
        type: u1
        enum: check
        valid: _parent.flags.check
        -relation: {value: _parent.flags.check.to_i}
  number:
    doc: In groups of seven bits, the lowest first.
    seq:
      - id: groups
        type: 'group(_index, _index != 0 ? groups[_index - 1].so_far : 0)'
        repeat: until
        repeat-until: not _.goes_on
    instances:
      value:
        value: groups.last.so_far
  group:
    params:
      - id: index
        type: u1
      - id: before
        type: u8
    seq:
      - id: goes_on
        type: b1
        valid:
          expr: not _ or index < 8
      - id: bits
        type: b7
    instances:
      so_far:
        value: before + (bits << 7 * index)
  worked_out:
    doc: A number like the others, that the rest of the file says.
    params:
      - id: value
        type: u8
    seq:
      - id: groups
        type: worked_out_group(_index)
        repeat: expr
        repeat-expr: num_groups
    instances:
      num_groups:
        value: 'value < 1 << 7 ? 1 : value < 1 << 14 ? 2 : value < 1 << 21 ? 3 : value < 1 << 28 ? 4 : value < 1 << 35 ? 5 : value < 1 << 42 ? 6 : value < 1 << 49 ? 7 : value < 1 << 56 ? 8 : 9'
  worked_out_group:
    params:
      - id: index
        type: u1
    seq:
      - id: goes_on
        type: b1
        valid: index != _parent.num_groups - 1
        -relation: {value: index != _parent.num_groups - 1}
      - id: bits
        type: b7
        valid: _parent.value >> 7 * index & 0x7f
        -relation: {value: _parent.value >> 7 * index & 0x7f}
enums:
  check:
    0: none
    1: crc32
    4: crc64
    10: sha256
  filter_kind:
    0x03: delta
    0x04: x86
    0x05: power_pc
    0x06: ia64
    0x07: arm
    0x08: arm_thumb
    0x09: sparc
    0x0a: arm64
    0x0b: riscv
    0x21: lzma2
