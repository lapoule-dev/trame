meta:
  id: zstd_frame
  title: Zstandard frame
  license: MIT
  endian: le
doc: |
  The first frame, then those that may follow it. What a compressed block holds
  is left as bytes.
doc-ref: https://www.rfc-editor.org/rfc/rfc8878
seq:
  - id: magic
    contents: [40, 181, 47, 253]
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
          any-of: [0xfd2fb528, 0x184d2a50, 0x184d2a51, 0x184d2a52, 0x184d2a53, 0x184d2a54, 0x184d2a55, 0x184d2a56, 0x184d2a57, 0x184d2a58, 0x184d2a59, 0x184d2a5a, 0x184d2a5b, 0x184d2a5c, 0x184d2a5d, 0x184d2a5e, 0x184d2a5f]
      - id: frame
        type:
          switch-on: magic
          cases:
            0xfd2fb528: frame
            _: skippable_frame
  skippable_frame:
    seq:
      - id: len_data
        type: u4
      - id: data
        size: len_data
  frame:
    seq:
      - id: content_size_flag
        type: b2
      - id: is_single_segment
        type: b1
      - id: unused
        type: b1
      - id: reserved
        type: b1
        valid: false
      - id: has_checksum
        type: b1
      - id: dictionary_id_flag
        type: b2
      - id: window
        type: window
        if: not is_single_segment
      - id: dictionary_id
        type:
          switch-on: dictionary_id_flag
          cases:
            1: u1
            2: u2
            3: u4
      - id: content_size
        type:
          switch-on: 'content_size_flag == 0 and is_single_segment ? 1 : content_size_flag * 2'
          cases:
            1: u1
            2: u2
            4: u4
            6: u8
        doc: Of what is decoded. 256 less than it when there are two bytes.
      - id: blocks
        type: block
        repeat: until
        repeat-until: _.is_last
      - id: checksum
        type: u4
        if: has_checksum
        doc: The lowest bytes of the XXH64 of what is decoded.
        -relation: {checksum: unknown, field: blocks}
  window:
    doc: |
      Of 2^(10 + exponent) bytes, and as many eighths of that more as the
      mantissa says.
    seq:
      - id: exponent
        type: b5
      - id: mantissa
        type: b3
  block:
    meta:
      bit-endian: le
    seq:
      - id: is_last
        type: b1
      - id: type
        type: b2
        enum: block_type
        valid:
          any-of: ['block_type::raw', 'block_type::repeated', 'block_type::compressed']
      - id: size
        type: b21
        doc: Of the content, or of what a byte that is repeated gives.
      - id: content
        size: 'type == block_type::repeated ? 1 : size'
enums:
  block_type:
    0: raw
    1: repeated
    2: compressed
