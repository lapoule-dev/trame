meta:
  id: seven_zip
  title: 7z archive
  license: MIT
  endian: le
doc: |
  Every packed stream and the whole header: how the streams are coded, their
  sizes and checksums, and the files. A header that is itself coded says only
  how; what is coded is left as bytes, for they are compressed.
doc-ref: https://py7zr.readthedocs.io/en/latest/archive_format.html
seq:
  - id: magic
    contents: [55, 122, 188, 175, 39, 28]
  - id: version_major
    type: u1
  - id: version_minor
    type: u1
  - id: start_header_crc
    type: u4
    -relation: {checksum: crc32, first: next_header_offset, last: next_header_crc}
  - id: next_header_offset
    type: u8
    doc: From byte 32 on.
  - id: next_header_size
    type: u8
  - id: next_header_crc
    type: u4
    -relation: {checksum: crc32, field: header, if: next_header_size != 0}
  - id: packed
    type: packed
    size: next_header_offset
instances:
  header:
    pos: 32 + next_header_offset
    type: header
    size: next_header_size
    if: next_header_size != 0
types:
  packed:
    seq:
      - id: before
        size: _root.header.streams.pack_info.ofs_streams.value
        if: _root.next_header_size != 0 and _root.header.has_streams
        doc: The streams of the files, when the header is coded.
      - id: streams
        size: _root.header.streams.pack_info.len_streams.sizes[_index].value
        repeat: expr
        repeat-expr: _root.header.streams.pack_info.num_streams.value
        if: _root.next_header_size != 0 and _root.header.has_streams
      - id: after
        size-eos: true
  header:
    seq:
      - id: kind
        type: u1
        enum: property
        valid:
          any-of: ['property::header', 'property::coded_header']
      - id: first
        type: u1
        enum: property
        if: kind == property::header
      - id: streams
        type: streams
        if: has_streams
        doc: Those of the files, or that of the header when it is coded.
      - id: second
        type: u1
        enum: property
        if: kind == property::header and has_streams
      - id: files
        type: files
        if: has_files
      - id: end
        contents: [0]
        if: has_files
      - id: rest
        size-eos: true
        doc: Starts with the properties of the archive or with other streams, when first says so.
    instances:
      has_streams:
        value: kind == property::coded_header or first == property::main_streams
      has_files:
        value: 'kind == property::header and (has_streams ? second == property::files : first == property::files)'
  streams:
    seq:
      - id: pack_info
        type: pack_info
      - id: unpack_info
        type: unpack_info
      - id: next
        type: u1
        enum: property
        valid:
          any-of: ['property::end', 'property::substreams']
      - id: substreams
        type: substreams
        if: next == property::substreams
      - id: end
        contents: [0]
        if: next == property::substreams
  pack_info:
    seq:
      - id: id
        contents: [6]
      - id: ofs_streams
        type: number
        doc: From byte 32 of the file on.
      - id: num_streams
        type: number
      - id: sizes_id
        contents: [9]
      - id: len_streams
        type: sizes(num_streams.value)
      - id: next
        type: u1
        enum: property
        valid:
          any-of: ['property::end', 'property::crc']
      - id: digests
        type: digests(num_streams.value)
        if: next == property::crc
      - id: end
        contents: [0]
        if: next == property::crc
  unpack_info:
    seq:
      - id: id
        contents: [7, 11]
      - id: num_folders
        type: number
      - id: is_external
        type: u1
        valid: 0
      - id: folders
        type: folder
        repeat: expr
        repeat-expr: num_folders.value
      - id: sizes_id
        contents: [12]
      - id: len_unpacked
        type: sizes(folders[_index].num_out)
        repeat: expr
        repeat-expr: num_folders.value
        doc: Of each stream that a folder gives.
      - id: next
        type: u1
        enum: property
        valid:
          any-of: ['property::end', 'property::crc']
      - id: digests
        type: digests(num_folders.value)
        if: next == property::crc
      - id: end
        contents: [0]
        if: next == property::crc
    instances:
      num_digests:
        value: 'next == property::crc ? digests.num_defined : 0'
  sizes:
    params:
      - id: num_sizes
        type: u8
    seq:
      - id: sizes
        type: number
        repeat: expr
        repeat-expr: num_sizes
  digests:
    params:
      - id: num_digests
        type: u8
    seq:
      - id: are_all_defined
        type: u1
      - id: defined
        type: 'flags(_index != 0 ? defined[_index - 1].num_set : 0)'
        repeat: expr
        repeat-expr: (num_digests + 7) / 8
        if: are_all_defined == 0
      - id: crc32
        type: u4
        repeat: expr
        repeat-expr: num_defined
        doc: Of what the stream decodes to.
    instances:
      num_defined:
        value: 'are_all_defined != 0 ? num_digests : num_digests == 0 ? 0 : defined.last.num_set'
  flags:
    params:
      - id: num_set_before
        type: u8
    seq:
      - id: bits
        type: u1
        doc: Of eight items, that of the first the highest.
    instances:
      num_set:
        value: num_set_before + (bits >> 7) + (bits >> 6 & 1) + (bits >> 5 & 1) + (bits >> 4 & 1) + (bits >> 3 & 1) + (bits >> 2 & 1) + (bits >> 1 & 1) + (bits & 1)
  folder:
    seq:
      - id: num_coders
        type: number
      - id: coders
        type: 'coder(_index != 0 ? coders[_index - 1].num_in_so_far : 0, _index != 0 ? coders[_index - 1].num_out_so_far : 0)'
        repeat: expr
        repeat-expr: num_coders.value
      - id: bonds
        type: bond
        repeat: expr
        repeat-expr: num_out - 1
      - id: packed_streams
        type: number
        repeat: expr
        repeat-expr: num_in - num_out + 1
        if: num_in > num_out
        doc: The inputs that are packed streams.
    instances:
      num_in:
        value: coders.last.num_in_so_far
      num_out:
        value: coders.last.num_out_so_far
  coder:
    params:
      - id: num_in_before
        type: u8
      - id: num_out_before
        type: u8
    seq:
      - id: reserved
        type: b2
        valid: 0
      - id: has_properties
        type: b1
      - id: is_complex
        type: b1
      - id: len_method
        type: b4
      - id: method
        size: len_method
        doc: 00 for a copy, 03 for differences, 21 for LZMA2, 030101 for LZMA, ...
      - id: num_in
        type: number
        if: is_complex
      - id: num_out
        type: number
        if: is_complex
      - id: len_properties
        type: number
        if: has_properties
      - id: properties
        size: len_properties.value
        if: has_properties
    instances:
      num_in_so_far:
        value: 'num_in_before + (is_complex ? num_in.value : 1)'
      num_out_so_far:
        value: 'num_out_before + (is_complex ? num_out.value : 1)'
  bond:
    doc: What one coder gives is what another takes.
    seq:
      - id: in_index
        type: number
      - id: out_index
        type: number
  substreams:
    doc: The files that each folder decodes to, one for each when it does not say.
    seq:
      - id: first
        type: u1
        enum: property
        valid:
          any-of: ['property::end', 'property::num_unpack_streams', 'property::size', 'property::crc']
      - id: num_unpack_streams
        type: 'count(_index, _index != 0 ? num_unpack_streams[_index - 1].num_sizes : 0, _index != 0 ? num_unpack_streams[_index - 1].num_digests : 0)'
        repeat: expr
        repeat-expr: _parent.unpack_info.num_folders.value
        if: has_counts
      - id: second
        type: u1
        enum: property
        if: has_counts
      - id: len_unpacked
        type: 'sizes(has_counts and _parent.unpack_info.num_folders.value != 0 ? num_unpack_streams.last.num_sizes : 0)'
        if: has_sizes
        doc: That of the last file of a folder is what is left.
      - id: third
        type: u1
        enum: property
        if: has_sizes
      - id: digests
        type: 'digests(has_counts and _parent.unpack_info.num_folders.value != 0 ? num_unpack_streams.last.num_digests : _parent.unpack_info.num_folders.value - _parent.unpack_info.num_digests)'
        if: has_digests
        doc: Of the files whose checksum is not that of the folder.
      - id: end
        contents: [0]
        if: has_digests
    instances:
      has_counts:
        value: first == property::num_unpack_streams
      has_sizes:
        value: '(has_counts ? second : first) == property::size'
      has_digests:
        value: '(has_sizes ? third : has_counts ? second : first) == property::crc'
  count:
    params:
      - id: index
        type: u8
      - id: num_sizes_before
        type: u8
      - id: num_digests_before
        type: u8
    seq:
      - id: num_streams
        type: number
    instances:
      unpack_info:
        value: _parent._parent.unpack_info
      is_known:
        value: 'unpack_info.next == property::crc and (unpack_info.digests.are_all_defined != 0 or (unpack_info.digests.defined[index / 8].bits >> 7 - index % 8 & 1) != 0)'
      num_sizes:
        value: 'num_sizes_before + (num_streams.value == 0 ? 0 : num_streams.value - 1)'
      num_digests:
        value: 'num_digests_before + (num_streams.value == 1 and is_known ? 0 : num_streams.value)'
  files:
    seq:
      - id: num_files
        type: number
      - id: properties
        type: file_property
        repeat: until
        repeat-until: _.id == property::end
  file_property:
    seq:
      - id: id
        type: u1
        enum: property
      - id: len_body
        type: number
        if: id != property::end
      - id: body
        size: len_body.value
        if: id != property::end
        type:
          switch-on: id
          cases:
            property::empty_stream: file_flags
            property::empty_file: file_flags
            property::anti: file_flags
            property::names: names
            property::creation_times: times
            property::access_times: times
            property::modification_times: times
            property::attributes: attributes
            property::start_positions: times
  file_flags:
    seq:
      - id: flags
        type: u1
        repeat: eos
        doc: Of eight files each, that of the first the highest bit.
  names:
    seq:
      - id: is_external
        type: u1
      - id: index_of_stream
        type: number
        if: is_external != 0
      - id: names
        type: name
        repeat: expr
        repeat-expr: _parent._parent.num_files.value
        if: is_external == 0
  name:
    seq:
      - id: name
        type: strz
        encoding: UTF-16LE
  times:
    seq:
      - id: are_all_defined
        type: u1
      - id: defined
        type: u1
        repeat: expr
        repeat-expr: (_parent._parent.num_files.value + 7) / 8
        if: are_all_defined == 0
      - id: is_external
        type: u1
      - id: index_of_stream
        type: number
        if: is_external != 0
      - id: times
        type: u8
        repeat: eos
        if: is_external == 0
        doc: In units of 100 ns, from the start of 1601.
  attributes:
    seq:
      - id: are_all_defined
        type: u1
      - id: defined
        type: u1
        repeat: expr
        repeat-expr: (_parent._parent.num_files.value + 7) / 8
        if: are_all_defined == 0
      - id: is_external
        type: u1
      - id: index_of_stream
        type: number
        if: is_external != 0
      - id: attributes
        type: u4
        repeat: eos
        if: is_external == 0
        doc: Those of Windows, with the mode of Unix from bit 16 on when bit 15 is set.
  number:
    doc: |
      The first bits that are set count the bytes that come after. The bits
      that are left are the highest of the number.
    seq:
      - id: more
        type: b1
        repeat: until
        repeat-until: not _ or _index == 7
      - id: high
        type:
          switch-on: more.size
          cases:
            1: b7
            2: b6
            3: b5
            4: b4
            5: b3
            6: b2
        if: more.size < 7
      - id: highest
        type: b1
        if: more.size == 7
      - id: low
        type: 'low(_index, _index != 0 ? low[_index - 1].so_far : 0)'
        repeat: expr
        repeat-expr: num_low
    instances:
      num_low:
        value: 'more.last ? 8 : more.size - 1'
      value:
        value: '(num_low == 0 ? 0 : low.last.so_far) | (num_low < 6 ? high << 8 * num_low : num_low == 6 and highest ? 1 << 48 : 0)'
  low:
    params:
      - id: index
        type: u1
      - id: before
        type: u8
    seq:
      - id: byte
        type: u1
    instances:
      so_far:
        value: before | byte << 8 * index
enums:
  property:
    0x00: end
    0x01: header
    0x02: archive_properties
    0x03: additional_streams
    0x04: main_streams
    0x05: files
    0x06: pack_info
    0x07: unpack_info
    0x08: substreams
    0x09: size
    0x0a: crc
    0x0b: folder
    0x0c: coders_unpack_size
    0x0d: num_unpack_streams
    0x0e: empty_stream
    0x0f: empty_file
    0x10: anti
    0x11: names
    0x12: creation_times
    0x13: access_times
    0x14: modification_times
    0x15: attributes
    0x16: comment
    0x17: coded_header
    0x18: start_positions
    0x19: padding
