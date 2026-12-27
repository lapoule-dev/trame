meta:
  id: lz4_frame
  title: LZ4 frame
  license: MIT
  endian: le
doc: |
  The first frame, then those that may follow it. What the blocks hold is left
  as bytes.
doc-ref: https://github.com/lz4/lz4/blob/dev/doc/lz4_Frame_format.md
seq:
  - id: magic
    contents: [4, 34, 77, 24]
  - id: frame
    type: frame
  - id: after
    type: next_frame
    repeat: eos
types:
  next_frame:
    seq:
      - id: magic
        type: u4
        valid:
          any-of: [0x184d2204, 0x184d2a50, 0x184d2a51, 0x184d2a52, 0x184d2a53, 0x184d2a54, 0x184d2a55, 0x184d2a56, 0x184d2a57, 0x184d2a58, 0x184d2a59, 0x184d2a5a, 0x184d2a5b, 0x184d2a5c, 0x184d2a5d, 0x184d2a5e, 0x184d2a5f]
      - id: frame
        type:
          switch-on: magic
          cases:
            0x184d2204: frame
            _: skippable_frame
  skippable_frame:
    seq:
      - id: len_data
        type: u4
      - id: data
        size: len_data
  frame:
    seq:
      - id: descriptor
        type: descriptor
      - id: header_checksum
        type: u1
        doc: The second byte of the XXH32 of the descriptor.
        -relation: {checksum: unknown, field: descriptor}
      - id: blocks
        type: block(descriptor.has_block_checksums)
        repeat: until
        repeat-until: _.len_data == 0 and not _.is_uncompressed
      - id: content_checksum
        type: u4
        if: descriptor.has_content_checksum
        doc: The XXH32 of what is decoded.
        -relation: {checksum: unknown, field: blocks}
  descriptor:
    seq:
      - id: version
        type: b2
        valid: 1
      - id: has_independent_blocks
        type: b1
      - id: has_block_checksums
        type: b1
      - id: has_content_size
        type: b1
      - id: has_content_checksum
        type: b1
      - id: reserved
        type: b1
        valid: false
      - id: has_dictionary_id
        type: b1
      - id: reserved_2
        type: b1
        valid: false
      - id: max_block_size
        type: b3
        enum: block_size
        valid:
          in-enum: true
      - id: reserved_3
        type: b4
        valid: 0
      - id: content_size
        type: u8
        if: has_content_size
        doc: Of what is decoded.
      - id: dictionary_id
        type: u4
        if: has_dictionary_id
  block:
    doc: The last has no byte and no checksum.
    meta:
      bit-endian: le
    params:
      - id: has_checksum
        type: bool
    seq:
      - id: len_data
        type: b31
      - id: is_uncompressed
        type: b1
      - id: data
        size: len_data
      - id: checksum
        type: u4
        if: has_checksum and (len_data != 0 or is_uncompressed)
        doc: The XXH32 of the data as it is here.
        -relation: {checksum: unknown, field: data}
enums:
  block_size:
    4: kib_64
    5: kib_256
    6: mib_1
    7: mib_4
