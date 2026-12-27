meta:
  id: pcapng
  title: pcapng capture
  license: MIT
  endian:
    switch-on: byte_order
    cases:
      '[0x1a, 0x2b, 0x3c, 0x4d]': be
      _: le
doc: |
  Every block, with its options. The packets are left as bytes: what they are
  is said by the link type of their interface. The sections of a file are read
  in the order of bytes of the first.
doc-ref: https://www.ietf.org/archive/id/draft-ietf-opsawg-pcapng-02.html
seq:
  - id: magic
    contents: [10, 13, 13, 10]
  - id: len
    type: u4
    doc: Of the whole block, with the four bytes before.
  - id: body
    type: section_header
    size: len - 12
  - id: len_again
    type: u4
    valid: len
    -relation: {value: len}
  - id: blocks
    type: block
    repeat: eos
instances:
  byte_order:
    pos: 8
    size: 4
types:
  block:
    seq:
      - id: type
        type: u4
        enum: block_type
      - id: len
        type: u4
      - id: body
        size: len - 12
        type:
          switch-on: type
          cases:
            block_type::section_header: section_header
            block_type::interface_description: interface_description
            block_type::packet: packet
            block_type::simple_packet: simple_packet
            block_type::name_resolution: name_resolution
            block_type::interface_statistics: interface_statistics
            block_type::enhanced_packet: enhanced_packet
            block_type::decryption_secrets: decryption_secrets
            block_type::custom: custom
            block_type::custom_not_copied: custom
      - id: len_again
        type: u4
        valid: len
        -relation: {value: len}
  section_header:
    seq:
      - id: byte_order_magic
        type: u4
        valid: 0x1a2b3c4d
      - id: major
        type: u2
      - id: minor
        type: u2
      - id: len_section
        type: s8
        doc: Of the blocks up to the next section, -1 when it is not said.
      - id: options
        type: section_option
        repeat: eos
  section_option:
    seq:
      - id: code
        type: u2
        enum: section_option_code
      - id: len_value
        type: u2
      - id: value
        size: len_value
        type:
          switch-on: code
          cases:
            section_option_code::comment: text
            section_option_code::hardware: text
            section_option_code::system: text
            section_option_code::application: text
      - id: padding
        size: -len_value % 4
  interface_description:
    seq:
      - id: link_type
        type: u2
      - id: reserved
        type: u2
      - id: max_captured_len
        type: u4
        doc: 0 for no limit.
      - id: options
        type: interface_option
        repeat: eos
  interface_option:
    seq:
      - id: code
        type: u2
        enum: interface_option_code
      - id: len_value
        type: u2
      - id: value
        size: len_value
        type:
          switch-on: code
          cases:
            interface_option_code::comment: text
            interface_option_code::name: text
            interface_option_code::description: text
            interface_option_code::system: text
            interface_option_code::hardware: text
            interface_option_code::speed: number
            interface_option_code::time_offset: time_offset
            interface_option_code::transmit_speed: number
            interface_option_code::receive_speed: number
            interface_option_code::time_zone_name: text
      - id: padding
        size: -len_value % 4
  time_offset:
    seq:
      - id: seconds
        type: s8
  time:
    doc: In units of 10^-6 second since 1970, unless the interface says another.
    seq:
      - id: high
        type: u4
      - id: low
        type: u4
    instances:
      value:
        value: high << 32 | low
  enhanced_packet:
    seq:
      - id: interface_id
        type: u4
      - id: time
        type: time
      - id: len_captured
        type: u4
      - id: len_original
        type: u4
      - id: data
        size: len_captured
      - id: padding
        size: -len_captured % 4
      - id: options
        type: packet_option
        repeat: eos
  packet_option:
    seq:
      - id: code
        type: u2
        enum: packet_option_code
      - id: len_value
        type: u2
      - id: value
        size: len_value
        type:
          switch-on: code
          cases:
            packet_option_code::comment: text
            packet_option_code::num_dropped: number
            packet_option_code::packet_id: number
      - id: padding
        size: -len_value % 4
  packet:
    doc: What enhanced_packet took the place of.
    seq:
      - id: interface_id
        type: u2
      - id: num_dropped
        type: u2
      - id: time
        type: time
      - id: len_captured
        type: u4
      - id: len_original
        type: u4
      - id: data
        size: len_captured
      - id: padding
        size: -len_captured % 4
      - id: options
        type: packet_option
        repeat: eos
  simple_packet:
    seq:
      - id: len_original
        type: u4
      - id: data
        size-eos: true
        doc: With the padding. No longer than max_captured_len of the first interface.
  name_resolution:
    seq:
      - id: records
        type: name_record
        repeat: until
        repeat-until: _.type == name_record_type::end
      - id: options
        type: other_option
        repeat: eos
  name_record:
    seq:
      - id: type
        type: u2
        enum: name_record_type
      - id: len_value
        type: u2
      - id: value
        size: len_value
        type:
          switch-on: type
          cases:
            name_record_type::ipv4: names(4)
            name_record_type::ipv6: names(16)
            name_record_type::eui48: names(6)
            name_record_type::eui64: names(8)
      - id: padding
        size: -len_value % 4
  names:
    params:
      - id: len_address
        type: u1
    seq:
      - id: address
        size: len_address
      - id: names
        type: strz
        encoding: UTF-8
        repeat: eos
  other_option:
    seq:
      - id: code
        type: u2
        enum: other_option_code
      - id: len_value
        type: u2
      - id: value
        size: len_value
        type:
          switch-on: code
          cases:
            other_option_code::comment: text
            other_option_code::dns_name: text
      - id: padding
        size: -len_value % 4
  interface_statistics:
    seq:
      - id: interface_id
        type: u4
      - id: time
        type: time
      - id: options
        type: statistics_option
        repeat: eos
  statistics_option:
    seq:
      - id: code
        type: u2
        enum: statistics_option_code
      - id: len_value
        type: u2
      - id: value
        size: len_value
        type:
          switch-on: code
          cases:
            statistics_option_code::comment: text
            statistics_option_code::start_time: time
            statistics_option_code::end_time: time
            statistics_option_code::num_received: number
            statistics_option_code::num_dropped: number
            statistics_option_code::num_accepted: number
            statistics_option_code::num_dropped_by_system: number
            statistics_option_code::num_delivered: number
      - id: padding
        size: -len_value % 4
  decryption_secrets:
    seq:
      - id: type
        type: u4
      - id: len_secrets
        type: u4
      - id: secrets
        size: len_secrets
      - id: padding
        size: -len_secrets % 4
      - id: options
        type: other_option
        repeat: eos
  custom:
    seq:
      - id: enterprise_number
        type: u4
      - id: data
        size-eos: true
  text:
    seq:
      - id: text
        type: str
        size-eos: true
        encoding: UTF-8
  number:
    seq:
      - id: value
        type: u8
enums:
  block_type:
    0x00000001: interface_description
    0x00000002: packet
    0x00000003: simple_packet
    0x00000004: name_resolution
    0x00000005: interface_statistics
    0x00000006: enhanced_packet
    0x00000009: journal_entry
    0x0000000a: decryption_secrets
    0x00000bad: custom
    0x40000bad: custom_not_copied
    0x0a0d0d0a: section_header
  section_option_code:
    0: end
    1: comment
    2: hardware
    3: system
    4: application
  interface_option_code:
    0: end
    1: comment
    2: name
    3: description
    4: ipv4_address
    5: ipv6_address
    6: mac_address
    7: eui_address
    8: speed
    9: time_resolution
    10: time_zone
    11: filter
    12: system
    13: len_frame_check
    14: time_offset
    15: hardware
    16: transmit_speed
    17: receive_speed
    18: time_zone_name
  packet_option_code:
    0: end
    1: comment
    2: flags
    3: hash
    4: num_dropped
    5: packet_id
    6: queue
    7: verdict
  statistics_option_code:
    0: end
    1: comment
    2: start_time
    3: end_time
    4: num_received
    5: num_dropped
    6: num_accepted
    7: num_dropped_by_system
    8: num_delivered
  other_option_code:
    0: end
    1: comment
    2: dns_name
    3: dns_ipv4_address
    4: dns_ipv6_address
  name_record_type:
    0: end
    1: ipv4
    2: ipv6
    3: eui48
    4: eui64
