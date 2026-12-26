meta:
  id: tar_ustar
  title: tar archive, ustar
  license: MIT
  endian: le
  encoding: UTF-8
doc: |
  Every entry, with the records of pax and what GNU tar adds. Numbers are
  text, in octal: a size of 8 GiB or more, which is written otherwise, is
  refused.
doc-ref: https://pubs.opengroup.org/onlinepubs/9699919799/utilities/pax.html
seq:
  - id: entries
    type: entry(_index)
    repeat: until
    repeat-until: _.name == "" or _io.eof
    doc: The last has no name and is zeros, unless the archive is cut there.
  - id: end
    size-eos: true
    doc: Zeros, one block of 512 at least.
types:
  entry:
    params:
      - id: index
        type: u4
    seq:
      - id: name
        type: strz
        size: 100
      - id: header
        type: header
        if: name != ""
      - id: zeros
        size: 412
        if: name == ""
        valid:
          expr: index != 0
      - id: sparse_blocks
        type: sparse_block
        repeat: until
        repeat-until: _.goes_on == 0
        if: name != "" and header.is_gnu and header.more.as<gnu_header>.goes_on != 0
      - id: data
        size: header.len_data
        type:
          switch-on: header.type
          cases:
            entry_type::extended_header: records
            entry_type::global_header: records
            entry_type::gnu_long_name: long_name
            entry_type::gnu_long_link: long_name
        if: name != ""
      - id: padding
        size: -header.len_data % 512
        if: name != ""
  header:
    seq:
      - id: mode
        type: strz
        size: 8
      - id: user
        type: strz
        size: 8
      - id: group
        type: strz
        size: 8
      - id: size
        type: str
        size: 11
      - id: end_of_size
        type: u1
        valid:
          any-of: [0, 0x20]
      - id: modified
        type: strz
        size: 12
        doc: In seconds since 1970.
      - id: checksum
        type: str
        size: 8
        -relation: {checksum: sum, first: _parent.name, last: _parent.header, self: 0x20, base: 8}
      - id: type
        type: u1
        enum: entry_type
      - id: link_name
        type: strz
        size: 100
      - id: magic
        contents: ustar
      - id: version
        size: 3
        doc: A zero byte and two digits, or of GNU tar two spaces and a zero byte.
      - id: user_name
        type: strz
        size: 32
      - id: group_name
        type: strz
        size: 32
      - id: device_major
        type: strz
        size: 8
      - id: device_minor
        type: strz
        size: 8
      - id: more
        size: 167
        type:
          switch-on: is_gnu
          cases:
            true: gnu_header
            false: ustar_header
    instances:
      is_gnu:
        value: version[0] == 0x20
      has_data:
        value: 'type != entry_type::hard_link and type != entry_type::symbolic_link and type != entry_type::character_device and type != entry_type::block_device and type != entry_type::directory and type != entry_type::fifo'
      len_data:
        value: 'has_data ? size.to_i(8) : 0'
  ustar_header:
    seq:
      - id: prefix
        type: strz
        size: 155
        doc: Of the name, before a slash.
      - id: reserved
        size: 12
  gnu_header:
    doc-ref: https://www.gnu.org/software/tar/manual/html_node/Standard.html
    seq:
      - id: accessed
        type: strz
        size: 12
      - id: changed
        type: strz
        size: 12
      - id: offset
        type: strz
        size: 12
      - id: long_names
        size: 4
      - id: reserved
        size: 1
      - id: sparse
        type: sparse
        repeat: expr
        repeat-expr: 4
      - id: goes_on
        type: u1
      - id: real_size
        type: strz
        size: 12
      - id: reserved_2
        size: 17
  sparse:
    doc: Bytes of the file that the data holds. The others are zeros.
    seq:
      - id: offset
        type: strz
        size: 12
      - id: num_bytes
        type: strz
        size: 12
  sparse_block:
    seq:
      - id: sparse
        type: sparse
        repeat: expr
        repeat-expr: 21
      - id: goes_on
        type: u1
      - id: reserved
        size: 7
  records:
    seq:
      - id: records
        type: record
        repeat: eos
  record:
    seq:
      - id: len
        type: str
        terminator: 0x20
        doc: In decimal, of the whole record.
      - id: body
        type: record_body
        size: len.to_i - len.length - 1
  record_body:
    seq:
      - id: key
        type: str
        terminator: 0x3d
      - id: value
        type: str
        size: _io.size - _io.pos - 1
      - id: end
        contents: "\n"
  long_name:
    seq:
      - id: name
        type: strz
        size-eos: true
enums:
  entry_type:
    0x00: old_file
    0x30: file
    0x31: hard_link
    0x32: symbolic_link
    0x33: character_device
    0x34: block_device
    0x35: directory
    0x36: fifo
    0x37: contiguous_file
    0x44: gnu_directory
    0x4b: gnu_long_link
    0x4c: gnu_long_name
    0x4d: gnu_continued_file
    0x53: gnu_sparse_file
    0x56: gnu_volume_label
    0x67: global_header
    0x78: extended_header
