meta:
  id: hdf5
  title: HDF5 with its superblock first
  license: MIT
  endian: le
  bit-endian: be
doc: |
  The superblock, then from the root group on every object: its header with
  every message, the names and the objects of the groups, and the elements of
  the datasets, as bytes when they are compressed or no number and no string.
  An object that has two names is given under both. Left aside: the links and
  the attributes that stand in a fractal heap, as when they are many, the
  chunks that an array or a tree of version 2 points at, and the layouts of
  version 1 and 2.
doc-ref: https://support.hdfgroup.org/documentation/hdf5/latest/_f_m_t3.html
seq:
  - id: magic
    contents: [137, 72, 68, 70, 13, 10, 26, 10]
  - id: version
    type: u1
    valid:
      max: 3
  - id: versions
    size: 4
    if: version < 2
    doc: Of the free space, of the entry of the root group, 0, and of the shared messages.
  - id: len_offset
    type: u1
    valid:
      any-of: [4, 8]
  - id: len_length
    type: u1
    valid:
      any-of: [4, 8]
  - id: reserved
    type: u1
    if: version < 2
  - id: raw_group_leaf_k
    type: u2
    if: version < 2
  - id: raw_group_internal_k
    type: u2
    if: version < 2
  - id: flags
    type:
      switch-on: version
      cases:
        0: u4
        1: u4
        _: u1
  - id: raw_chunk_k
    type: u2
    if: version == 1
  - id: reserved_2
    type: u2
    if: version == 1
  - id: base_address
    type: address
  - id: free_space_address
    type: address
    if: version < 2
  - id: extension_address
    type: address
    if: version >= 2
  - id: end_address
    type: end_address
  - id: driver_address
    type: address
    if: version < 2
  - id: root_entry
    type: root_entry
    if: version < 2
  - id: root_address
    type: address
    if: version >= 2
  - id: checksum
    type: u4
    if: version >= 2
    doc: The lookup3 of Jenkins, here and in the other blocks.
    -relation: {checksum: unknown, first: magic, last: root_address}
instances:
  group_leaf_k:
    value: 'version < 2 ? raw_group_leaf_k : 4'
    doc: Half the entries that a node has room for, by default from version 2 on.
  group_internal_k:
    value: 'version < 2 ? raw_group_internal_k : 16'
  chunk_k:
    value: 'version == 1 ? raw_chunk_k : 32'
  extension:
    pos: extension_address.value
    type: object
    if: version >= 2 and extension_address.is_defined
  root_group:
    pos: 'version < 2 ? root_entry.object_address.value : root_address.value'
    type: object
types:
  address:
    seq:
      - id: value
        type:
          switch-on: _root.len_offset
          cases:
            4: u4
            8: u8
    instances:
      is_defined:
        value: '_root.len_offset == 4 ? value != 0xffffffff : value != 0xffffffffffffffff'
  end_address:
    seq:
      - id: value
        type:
          switch-on: _root.len_offset
          cases:
            4: u4
            8: u8
        -relation: {len: _root._io}
  length:
    seq:
      - id: value
        type:
          switch-on: _root.len_length
          cases:
            4: u4
            8: u8
  root_entry:
    seq:
      - id: ofs_name
        type: address
      - id: object_address
        type: address
      - id: cache_type
        type: u4
      - id: reserved
        type: u4
      - id: cache
        size: 16
        doc: The addresses of the tree and of the heap of the group, when the type is 1.
  entry:
    params:
      - id: ofs_names
        type: u8
    seq:
      - id: ofs_name
        type: address
      - id: object_address
        type: address
      - id: cache_type
        type: u4
        enum: cache_type
      - id: reserved
        type: u4
      - id: cache
        size: 16
        type:
          switch-on: cache_type
          cases:
            cache_type::group: group_cache
            cache_type::soft_link: soft_link_cache(ofs_names)
    instances:
      name:
        io: _root._io
        pos: ofs_names + ofs_name.value
        type: strz
        encoding: UTF-8
      object:
        io: _root._io
        pos: object_address.value
        type: object
        if: cache_type != cache_type::soft_link and object_address.is_defined
  group_cache:
    seq:
      - id: tree_address
        type: address
      - id: heap_address
        type: address
      - id: rest
        size-eos: true
  soft_link_cache:
    params:
      - id: ofs_names
        type: u8
    seq:
      - id: ofs_target
        type: u4
      - id: rest
        size-eos: true
    instances:
      target:
        io: _root._io
        pos: ofs_names + ofs_target
        type: strz
        encoding: UTF-8
  group_tree:
    params:
      - id: ofs_names
        type: u8
    seq:
      - id: magic
        contents: TREE
      - id: kind
        contents: [0]
      - id: level
        type: u1
      - id: num_children
        type: u2
      - id: left_address
        type: address
      - id: right_address
        type: address
      - id: children
        type: group_child(level, ofs_names)
        repeat: expr
        repeat-expr: num_children
      - id: ofs_last_name
        type: length
      - id: unused
        size: (2 * _root.group_internal_k - num_children) * (_root.len_length + _root.len_offset)
    instances:
      last_name:
        io: _root._io
        pos: ofs_names + ofs_last_name.value
        type: strz
        encoding: UTF-8
  group_child:
    params:
      - id: level
        type: u1
      - id: ofs_names
        type: u8
    seq:
      - id: ofs_name
        type: length
      - id: address
        type: address
    instances:
      name:
        io: _root._io
        pos: ofs_names + ofs_name.value
        type: strz
        encoding: UTF-8
        doc: The last one of the child before.
      tree:
        io: _root._io
        pos: address.value
        type: group_tree(ofs_names)
        if: level != 0
      node:
        io: _root._io
        pos: address.value
        type: group_node(ofs_names)
        if: level == 0
  group_node:
    params:
      - id: ofs_names
        type: u8
    seq:
      - id: magic
        contents: SNOD
      - id: version
        contents: [1]
      - id: reserved
        type: u1
      - id: num_entries
        type: u2
      - id: entries
        type: entry(ofs_names)
        repeat: expr
        repeat-expr: num_entries
        doc: In the order of the names.
      - id: unused
        size: (2 * _root.group_leaf_k - num_entries) * (2 * _root.len_offset + 24)
  heap:
    doc: The names of a group.
    seq:
      - id: magic
        contents: HEAP
      - id: version
        contents: [0]
      - id: reserved
        size: 3
      - id: len_data
        type: length
      - id: ofs_free
        type: length
      - id: data_address
        type: address
    instances:
      data:
        io: _root._io
        pos: data_address.value
        size: len_data.value
      free:
        io: _root._io
        pos: data_address.value + ofs_free.value
        type:
          switch-on: ofs_free.value
          cases:
            1: nothing
            _: free_space(data_address.value)
        doc: The offset 1 says that there is none.
  nothing: {}
  free_space:
    params:
      - id: ofs_names
        type: u8
    seq:
      - id: ofs_next
        type: length
      - id: len_space
        type: length
        doc: With these two fields.
    instances:
      next:
        io: _root._io
        pos: ofs_names + ofs_next.value
        type:
          switch-on: ofs_next.value
          cases:
            1: nothing
            _: free_space(ofs_names)
  object:
    seq:
      - id: first
        type: u1
        valid:
          any-of: [1, 0x4f]
      - id: header_1
        type: header_1
        if: first == 1
      - id: header_2
        type: header_2
        if: first != 1
      - id: checksum
        type: u4
        if: first != 1
        -relation: {checksum: unknown, first: first, last: header_2}
  header_1:
    seq:
      - id: reserved
        type: u1
      - id: num_messages
        type: u2
        doc: With those of the blocks that go on.
      - id: num_links
        type: u4
      - id: len_messages
        type: u4
      - id: reserved_2
        type: u4
      - id: messages
        type: messages_1(0)
        size: len_messages
  messages_1:
    params:
      - id: element
        type: u8
    seq:
      - id: messages
        type: 'message_1(_index != 0 ? messages[_index - 1].body.element : element)'
        repeat: eos
  message_1:
    params:
      - id: element
        type: u8
    seq:
      - id: kind
        type: u2
        enum: message_kind
      - id: len_body
        type: u2
      - id: flags
        type: message_flags
      - id: reserved
        size: 3
      - id: body
        type: message_body(kind, flags.is_shared, false, false, element)
        size: len_body
  header_2:
    seq:
      - id: rest_of_magic
        contents: HDR
      - id: version
        contents: [2]
      - id: reserved
        type: b2
      - id: has_times
        type: b1
      - id: has_limits
        type: b1
      - id: is_order_indexed
        type: b1
      - id: has_order
        type: b1
      - id: size_of_len
        type: b2
      - id: times
        type: u4
        repeat: expr
        repeat-expr: 4
        if: has_times
        doc: When it was read, written, changed and made, from 1970.
      - id: max_compact_attributes
        type: u2
        if: has_limits
      - id: min_dense_attributes
        type: u2
        if: has_limits
      - id: len_messages
        type:
          switch-on: size_of_len
          cases:
            0: u1
            1: u2
            2: u4
            3: u8
      - id: messages
        type: messages_2(has_order, 0)
        size: len_messages
  messages_2:
    params:
      - id: has_order
        type: bool
      - id: element
        type: u8
    seq:
      - id: messages
        type: 'message_2(has_order, _index != 0 ? messages[_index - 1].body.element : element)'
        repeat: until
        repeat-until: '_io.size - _io.pos < (has_order ? 6 : 4)'
        if: _io.size != 0
      - id: gap
        size-eos: true
  message_2:
    params:
      - id: has_order
        type: bool
      - id: element
        type: u8
    seq:
      - id: kind
        type: u1
        enum: message_kind
      - id: len_body
        type: u2
      - id: flags
        type: message_flags
      - id: order
        type: u2
        if: has_order
      - id: body
        type: message_body(kind, flags.is_shared, true, has_order, element)
        size: len_body
  message_flags:
    seq:
      - id: fails_when_unknown
        type: b1
      - id: is_shareable
        type: b1
      - id: was_unknown
        type: b1
      - id: marks_when_unknown
        type: b1
      - id: fails_to_write_when_unknown
        type: b1
      - id: is_never_shared
        type: b1
      - id: is_shared
        type: b1
      - id: is_constant
        type: b1
  message_body:
    params:
      - id: kind
        type: u2
        enum: message_kind
      - id: is_shared
        type: bool
      - id: is_header_2
        type: bool
      - id: has_order
        type: bool
      - id: before
        type: u8
        doc: The element that the messages before this one say, or 0.
    seq:
      - id: shared
        type: shared
        if: is_shared
      - id: content
        type:
          switch-on: kind
          cases:
            message_kind::dataspace: dataspace
            message_kind::link_info: link_info
            message_kind::datatype: datatype
            message_kind::old_fill_value: old_fill_value
            message_kind::fill_value: fill_value
            message_kind::link: link
            message_kind::layout: layout(before)
            message_kind::group_info: group_info
            message_kind::filters: filters
            message_kind::attribute: attribute
            message_kind::continuation: continuation(is_header_2, has_order, before)
            message_kind::symbol_table: symbol_table
            message_kind::modification_time: modification_time
            message_kind::tree_k: tree_k
            message_kind::attribute_info: attribute_info
            message_kind::reference_count: reference_count
        if: not is_shared
      - id: rest
        size-eos: true
        doc: What pads a message, or the whole of one of another kind.
    instances:
      element:
        value: 'is_shared ? before : kind == message_kind::datatype ? content.as<datatype>.element : kind == message_kind::filters ? 0 : before'
        doc: 0 when a filter changes the data, too.
  shared:
    seq:
      - id: version
        type: u1
      - id: kind
        type: u1
      - id: reserved
        size: 6
        if: version == 1
      - id: object_address
        type: address
        if: version < 3 or kind == 2
        doc: Where the message stands, that of a type that has a name.
  dataspace:
    seq:
      - id: version
        type: u1
      - id: num_dimensions
        type: u1
      - id: flags
        type: u1
        doc: 1 when the largest sizes are said.
      - id: reserved
        size: 5
        if: version == 1
      - id: kind
        type: u1
        enum: dataspace_kind
        if: version != 1
      - id: sizes
        type: 'dimension(_index != 0 ? sizes[_index - 1].product : 1)'
        repeat: expr
        repeat-expr: num_dimensions
      - id: max_sizes
        type: length
        repeat: expr
        repeat-expr: num_dimensions
        if: flags & 1 != 0
        doc: All bits set when there is no limit.
      - id: permutation
        type: length
        repeat: expr
        repeat-expr: num_dimensions
        if: flags & 2 != 0
    instances:
      num_elements:
        value: 'version != 1 and kind == dataspace_kind::empty ? 0 : num_dimensions == 0 ? 1 : sizes.last.product'
  dimension:
    params:
      - id: before
        type: u8
    seq:
      - id: size
        type: length
    instances:
      product:
        value: before * size.value
  link_info:
    seq:
      - id: version
        type: u1
      - id: flags
        type: u1
      - id: max_order
        type: u8
        if: flags & 1 != 0
      - id: heap_address
        type: address
      - id: names_address
        type: address
      - id: orders_address
        type: address
        if: flags & 2 != 0
  attribute_info:
    seq:
      - id: version
        type: u1
      - id: flags
        type: u1
      - id: max_order
        type: u2
        if: flags & 1 != 0
      - id: heap_address
        type: address
      - id: names_address
        type: address
      - id: orders_address
        type: address
        if: flags & 2 != 0
  datatype:
    seq:
      - id: version
        type: b4
      - id: class
        type: b4
        enum: datatype_class
      - id: bits
        type: u1
        doc: |
          Of a number, 1 when the highest byte is first and 8 when it has a
          sign. Of a string, what pads it, then in the highest four bits 1
          for UTF-8.
      - id: bits_8
        type: u1
      - id: bits_16
        type: u1
      - id: len_element
        type: u4
      - id: properties
        type:
          switch-on: class
          cases:
            datatype_class::integer: integer
            datatype_class::float: float
            datatype_class::time: time
            datatype_class::bit_field: integer
            datatype_class::opaque: opaque(bits)
            datatype_class::compound: compound(version, len_element, bits_8 << 8 | bits)
            datatype_class::enumeration: enumeration(version, bits_8 << 8 | bits)
            datatype_class::variable_length: datatype
            datatype_class::array: array(version)
            datatype_class::complex: datatype
    instances:
      element:
        value: 'len_element << 8 | (class == datatype_class::string ? 1 : class == datatype_class::variable_length ? 2 : len_element > 8 ? 0 : class == datatype_class::integer ? len_element * 10 + (bits & 8) / 4 + (bits & 1) : class == datatype_class::float ? len_element * 10 + 4 + (bits & 1) : 0)'
        doc: The size of an element, then the kind that `elements` tells apart.
  integer:
    seq:
      - id: ofs_bits
        type: u2
      - id: num_bits
        type: u2
  float:
    seq:
      - id: ofs_bits
        type: u2
      - id: num_bits
        type: u2
      - id: ofs_exponent
        type: u1
      - id: num_exponent_bits
        type: u1
      - id: ofs_mantissa
        type: u1
      - id: num_mantissa_bits
        type: u1
      - id: exponent_bias
        type: u4
  time:
    seq:
      - id: num_bits
        type: u2
  opaque:
    params:
      - id: len_tag
        type: u1
    seq:
      - id: tag
        type: strz
        size: len_tag
        encoding: ASCII
  compound:
    params:
      - id: version
        type: u1
      - id: len_element
        type: u4
      - id: num_members
        type: u2
    seq:
      - id: members
        type: member(version, len_element)
        repeat: expr
        repeat-expr: num_members
  member:
    params:
      - id: version
        type: u1
      - id: len_element
        type: u4
    seq:
      - id: name
        type: name(version)
      - id: offset
        type:
          switch-on: 'version < 3 or len_element >= 1 << 24 ? 4 : len_element < 1 << 8 ? 1 : len_element < 1 << 16 ? 2 : 3'
          cases:
            1: u1
            2: u2
            3: b24le
            4: u4
      - id: old_array
        type: old_array
        if: version == 1
      - id: type
        type: datatype
  old_array:
    seq:
      - id: num_dimensions
        type: u1
      - id: reserved
        size: 3
      - id: permutation
        type: u4
      - id: reserved_2
        type: u4
      - id: sizes
        type: u4
        repeat: expr
        repeat-expr: 4
  name:
    params:
      - id: version
        type: u1
    seq:
      - id: name
        type: strz
        encoding: ASCII
      - id: padding
        size: -(name.length + 1) % 8
        if: version < 3
  enumeration:
    params:
      - id: version
        type: u1
      - id: num_members
        type: u2
    seq:
      - id: base
        type: datatype
      - id: names
        type: name(version)
        repeat: expr
        repeat-expr: num_members
      - id: values
        size: base.len_element
        repeat: expr
        repeat-expr: num_members
  array:
    params:
      - id: version
        type: u1
    seq:
      - id: num_dimensions
        type: u1
      - id: reserved
        size: 3
        if: version < 3
      - id: sizes
        type: u4
        repeat: expr
        repeat-expr: num_dimensions
      - id: permutation
        type: u4
        repeat: expr
        repeat-expr: num_dimensions
        if: version < 3
      - id: base
        type: datatype
  old_fill_value:
    seq:
      - id: len_value
        type: u4
      - id: value
        size: len_value
  fill_value:
    seq:
      - id: version
        type: u1
      - id: flags
        type: u1
        doc: When space is taken, 1 at once, 2 late, 3 bit by bit. From version 3 on, all that is in the two fields that come after too.
      - id: when_written
        type: u1
        if: version < 3
      - id: is_defined
        type: u1
        if: version < 3
      - id: len_value
        type: u4
        if: has_value
      - id: value
        size: len_value
        if: has_value
    instances:
      has_value:
        value: 'version == 1 or (version == 2 ? is_defined != 0 : flags & 0x20 != 0)'
  link:
    seq:
      - id: version
        type: u1
      - id: reserved
        type: b3
      - id: has_charset
        type: b1
      - id: has_kind
        type: b1
      - id: has_order
        type: b1
      - id: size_of_len
        type: b2
      - id: raw_kind
        type: u1
        if: has_kind
      - id: order
        type: u8
        if: has_order
      - id: charset
        type: u1
        if: has_charset
      - id: len_name
        type:
          switch-on: size_of_len
          cases:
            0: u1
            1: u2
            2: u4
            3: u8
      - id: name
        type: str
        size: len_name
        encoding: UTF-8
      - id: target
        type:
          switch-on: kind
          cases:
            link_kind::hard: hard_link
            link_kind::soft: soft_link
            link_kind::external: external_link
            _: other_link
    instances:
      kind:
        value: 'has_kind ? raw_kind : 0'
        enum: link_kind
  hard_link:
    seq:
      - id: address
        type: address
    instances:
      object:
        io: _root._io
        pos: address.value
        type: object
        if: address.is_defined
  soft_link:
    seq:
      - id: len_path
        type: u2
      - id: path
        type: str
        size: len_path
        encoding: UTF-8
  external_link:
    seq:
      - id: len_data
        type: u2
      - id: data
        size: len_data
        type: external_path
  external_path:
    seq:
      - id: version_and_flags
        type: u1
      - id: file
        type: strz
        encoding: UTF-8
      - id: path
        type: strz
        encoding: UTF-8
  other_link:
    seq:
      - id: len_data
        type: u2
      - id: data
        size: len_data
  layout:
    params:
      - id: element
        type: u8
    seq:
      - id: version
        type: u1
      - id: class
        type: u1
        enum: layout_class
        if: version >= 3
      - id: storage
        type:
          switch-on: 'version < 3 ? -1 : class == layout_class::chunked and version > 3 ? 4 : class.to_i'
          cases:
            0: compact(element)
            1: contiguous(element)
            2: chunked(element)
            3: heap_object
            4: chunked_4(element)
  compact:
    params:
      - id: element
        type: u8
    seq:
      - id: len_data
        type: u2
      - id: data
        size: len_data
        type: elements(element)
  contiguous:
    params:
      - id: element
        type: u8
    seq:
      - id: address
        type: address
      - id: len_data
        type: length
    instances:
      data:
        io: _root._io
        pos: address.value
        size: len_data.value
        type: elements(element)
        if: address.is_defined
  chunked:
    params:
      - id: element
        type: u8
    seq:
      - id: num_sizes
        type: u1
      - id: tree_address
        type: address
      - id: sizes
        type: u4
        repeat: expr
        repeat-expr: num_sizes
        doc: Of a chunk in elements, then of an element in bytes.
    instances:
      tree:
        io: _root._io
        pos: tree_address.value
        type: chunk_tree(num_sizes, element)
        if: tree_address.is_defined
  chunk_tree:
    params:
      - id: num_sizes
        type: u1
      - id: element
        type: u8
    seq:
      - id: magic
        contents: TREE
      - id: kind
        contents: [1]
      - id: level
        type: u1
      - id: num_children
        type: u2
      - id: left_address
        type: address
      - id: right_address
        type: address
      - id: children
        type: chunk_child(level, num_sizes, element)
        repeat: expr
        repeat-expr: num_children
      - id: last_key
        type: chunk_key(num_sizes)
      - id: unused
        size: (2 * _root.chunk_k - num_children) * (8 + 8 * num_sizes + _root.len_offset)
  chunk_child:
    params:
      - id: level
        type: u1
      - id: num_sizes
        type: u1
      - id: element
        type: u8
    seq:
      - id: key
        type: chunk_key(num_sizes)
      - id: address
        type: address
    instances:
      tree:
        io: _root._io
        pos: address.value
        type: chunk_tree(num_sizes, element)
        if: level != 0
      data:
        io: _root._io
        pos: address.value
        size: key.len_data
        type: elements(element)
        if: level == 0
  chunk_key:
    params:
      - id: num_sizes
        type: u1
    seq:
      - id: len_data
        type: u4
      - id: skipped_filters
        type: u4
      - id: offsets
        type: u8
        repeat: expr
        repeat-expr: num_sizes
        doc: Of the first element of the chunk, then 0.
  chunked_4:
    params:
      - id: element
        type: u8
    seq:
      - id: flags
        type: u1
      - id: num_sizes
        type: u1
      - id: len_size
        type: u1
      - id: sizes
        type: 'chunk_size(len_size, _index != 0 ? sizes[_index - 1].product : 1)'
        repeat: expr
        repeat-expr: num_sizes
        doc: Of a chunk in elements, then of an element in bytes.
      - id: index_kind
        type: u1
        enum: chunk_index
      - id: len_filtered
        type: length
        if: index_kind == chunk_index::one_chunk and flags & 2 != 0
      - id: skipped_filters
        type: u4
        if: index_kind == chunk_index::one_chunk and flags & 2 != 0
      - id: index_settings
        size: 'index_kind == chunk_index::fixed_array ? 1 : index_kind == chunk_index::extensible_array ? 5 : index_kind == chunk_index::tree ? 6 : 0'
      - id: address
        type: address
    instances:
      data:
        io: _root._io
        pos: address.value
        size: 'flags & 2 != 0 ? len_filtered.value : sizes.last.product'
        type: elements(element)
        if: index_kind == chunk_index::one_chunk and address.is_defined
  chunk_size:
    params:
      - id: len
        type: u1
      - id: before
        type: u8
    seq:
      - id: value
        type:
          switch-on: len
          cases:
            1: b8le
            2: b16le
            3: b24le
            4: b32le
            5: b40le
            6: b48le
            7: b56le
            8: b64le
    instances:
      product:
        value: before * value
  group_info:
    seq:
      - id: version
        type: u1
      - id: flags
        type: u1
      - id: max_compact_links
        type: u2
        if: flags & 1 != 0
      - id: min_dense_links
        type: u2
        if: flags & 1 != 0
      - id: num_entries
        type: u2
        if: flags & 2 != 0
        doc: Expected, as the length of a name.
      - id: len_name
        type: u2
        if: flags & 2 != 0
  filters:
    seq:
      - id: version
        type: u1
      - id: num_filters
        type: u1
      - id: reserved
        size: 6
        if: version == 1
      - id: filters
        type: filter(version)
        repeat: expr
        repeat-expr: num_filters
  filter:
    params:
      - id: version
        type: u1
    seq:
      - id: kind
        type: u2
        enum: filter_kind
      - id: len_name
        type: u2
        if: has_name
      - id: flags
        type: u2
      - id: num_settings
        type: u2
      - id: name
        type: strz
        size: len_name
        encoding: ASCII
        if: has_name
      - id: settings
        type: u4
        repeat: expr
        repeat-expr: num_settings
      - id: padding
        type: u4
        if: version == 1 and num_settings % 2 != 0
    instances:
      has_name:
        value: version == 1 or kind.to_i >= 256
  attribute:
    seq:
      - id: version
        type: u1
      - id: reserved
        type: b6
      - id: is_space_shared
        type: b1
      - id: is_type_shared
        type: b1
      - id: len_name
        type: u2
      - id: len_datatype
        type: u2
      - id: len_dataspace
        type: u2
      - id: charset
        type: u1
        if: version >= 3
      - id: name
        type: strz
        size: len_name
        encoding: UTF-8
      - id: name_padding
        size: -len_name % 8
        if: version == 1
      - id: datatype
        size: len_datatype
        type:
          switch-on: is_type_shared
          cases:
            false: datatype
            true: shared
      - id: datatype_padding
        size: -len_datatype % 8
        if: version == 1
      - id: dataspace
        size: len_dataspace
        type:
          switch-on: is_space_shared
          cases:
            false: dataspace
            true: shared
      - id: dataspace_padding
        size: -len_dataspace % 8
        if: version == 1
      - id: values
        size: datatype.as<datatype>.len_element * dataspace.as<dataspace>.num_elements
        type: elements(datatype.as<datatype>.element)
        if: not is_type_shared and not is_space_shared
  elements:
    params:
      - id: element
        type: u8
    seq:
      - id: elements
        type:
          switch-on: element & 0xff
          cases:
            1: string(element >> 8)
            2: in_heap
            10: u1
            11: u1
            12: s1
            13: s1
            20: u2le
            21: u2be
            22: s2le
            23: s2be
            40: u4le
            41: u4be
            42: s4le
            43: s4be
            44: f4le
            45: f4be
            80: u8le
            81: u8be
            82: s8le
            83: s8be
            84: f8le
            85: f8be
            _: data(element >> 8)
        repeat: expr
        repeat-expr: 'element == 0 ? 0 : _io.size / (element >> 8)'
      - id: rest
        size-eos: true
  data:
    params:
      - id: len
        type: u4
    seq:
      - id: data
        size: len
  string:
    params:
      - id: len
        type: u4
    seq:
      - id: string
        type: strz
        size: len
        encoding: UTF-8
  in_heap:
    seq:
      - id: num_elements
        type: u4
      - id: object
        type: heap_object
  heap_object:
    seq:
      - id: address
        type: address
      - id: index
        type: u4
    instances:
      collection:
        io: _root._io
        pos: address.value
        type: collection
        if: index == 1
        doc: Every object of the heap, given where the first of them is meant.
  collection:
    seq:
      - id: magic
        contents: GCOL
      - id: version
        contents: [1]
      - id: reserved
        size: 3
      - id: len
        type: length
      - id: padding
        size: -_root.len_length % 8
      - id: objects
        type: collected_objects
        size: len.value - 16
  collected_objects:
    seq:
      - id: objects
        type: collected
        repeat: until
        repeat-until: _.index == 0 or _io.size - _io.pos < 16
      - id: rest
        size-eos: true
  collected:
    seq:
      - id: index
        type: u2
        doc: 0 for the space that is free.
      - id: num_references
        type: u2
      - id: reserved
        type: u4
      - id: len_data
        type: length
        doc: With this head, for the space that is free.
      - id: padding
        size: -_root.len_length % 8
      - id: data
        size: 'index == 0 ? len_data.value - 16 : len_data.value'
      - id: data_padding
        size: -len_data.value % 8
        if: index != 0
  continuation:
    params:
      - id: is_header_2
        type: bool
      - id: has_order
        type: bool
      - id: element
        type: u8
    seq:
      - id: address
        type: address
      - id: len_block
        type: length
    instances:
      messages:
        io: _root._io
        pos: address.value
        type: messages_1(element)
        size: len_block.value
        if: not is_header_2
      block:
        io: _root._io
        pos: address.value
        type: block_2(has_order, len_block.value - 8, element)
        if: is_header_2
  block_2:
    params:
      - id: has_order
        type: bool
      - id: len_messages
        type: u8
      - id: element
        type: u8
    seq:
      - id: magic
        contents: OCHK
      - id: messages
        type: messages_2(has_order, element)
        size: len_messages
      - id: checksum
        type: u4
        -relation: {checksum: unknown, first: magic, last: messages}
  symbol_table:
    seq:
      - id: tree_address
        type: address
      - id: heap_address
        type: address
    instances:
      heap:
        io: _root._io
        pos: heap_address.value
        type: heap
      tree:
        io: _root._io
        pos: tree_address.value
        type: group_tree(heap.data_address.value)
  modification_time:
    seq:
      - id: version
        type: u1
      - id: reserved
        size: 3
      - id: seconds
        type: u4
        doc: From 1970.
  tree_k:
    seq:
      - id: version
        type: u1
      - id: chunk_k
        type: u2
      - id: group_internal_k
        type: u2
      - id: group_leaf_k
        type: u2
  reference_count:
    seq:
      - id: version
        type: u1
      - id: num_links
        type: u4
enums:
  cache_type:
    0: none
    1: group
    2: soft_link
  message_kind:
    0x00: nothing
    0x01: dataspace
    0x02: link_info
    0x03: datatype
    0x04: old_fill_value
    0x05: fill_value
    0x06: link
    0x07: external_files
    0x08: layout
    0x0a: group_info
    0x0b: filters
    0x0c: attribute
    0x0d: comment
    0x0e: old_modification_time
    0x0f: shared_message_table
    0x10: continuation
    0x11: symbol_table
    0x12: modification_time
    0x13: tree_k
    0x14: driver_info
    0x15: attribute_info
    0x16: reference_count
    0x17: file_space_info
  dataspace_kind:
    0: scalar
    1: simple
    2: empty
  datatype_class:
    0: integer
    1: float
    2: time
    3: string
    4: bit_field
    5: opaque
    6: compound
    7: reference
    8: enumeration
    9: variable_length
    10: array
    11: complex
  link_kind:
    0: hard
    1: soft
    64: external
  layout_class:
    0: compact
    1: contiguous
    2: chunked
    3: virtual
  chunk_index:
    1: one_chunk
    2: implicit
    3: fixed_array
    4: extensible_array
    5: tree
  filter_kind:
    1: deflate
    2: shuffle
    3: fletcher32
    4: szip
    5: nbit
    6: scale_offset
