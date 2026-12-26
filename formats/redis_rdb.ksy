meta:
  id: redis_rdb
  title: Redis RDB
  license: MIT
  endian: le
doc: |
  Every key with its value, down to the elements that are packed in one
  string. What is compressed is left as bytes. So is all that comes from the
  first value whose type has no case here, as a stream or that of a module:
  such a value does not say how long it is.
doc-ref: https://rdb.fnordig.de/file_format.html
seq:
  - id: magic
    contents: [82, 69, 68, 73, 83]
  - id: version
    type: str
    size: 4
    encoding: ASCII
  - id: items
    type: item
    repeat: until
    repeat-until: _.kind == item_kind::end or _io.eof
  - id: checksum
    type: u8
    if: not _io.eof
    doc: The CRC-64 of Redis of all that comes before, or 0. From version 5 on.
    -relation: {checksum: unknown, first: magic, last: items, if: checksum != 0}
types:
  item:
    seq:
      - id: kind
        type: u1
        enum: item_kind
      - id: body
        type:
          switch-on: kind
          cases:
            item_kind::end: nothing
            item_kind::database: length
            item_kind::expires_in_seconds: u4
            item_kind::expires_in_milliseconds: u8
            item_kind::table_sizes: table_sizes
            item_kind::auxiliary: pair
            item_kind::idle_time: length
            item_kind::frequency: u1
            item_kind::function: string
            item_kind::string: pair
            item_kind::list: key_and_strings
            item_kind::set: key_and_strings
            item_kind::sorted_set: key_and_scores
            item_kind::sorted_set_of_doubles: key_and_doubles
            item_kind::hash: key_and_pairs
            item_kind::zipmap: pair
            item_kind::list_ziplist: key_and_packed(packing::ziplist)
            item_kind::set_intset: key_and_packed(packing::intset)
            item_kind::sorted_set_ziplist: key_and_packed(packing::ziplist)
            item_kind::hash_ziplist: key_and_packed(packing::ziplist)
            item_kind::list_quicklist: key_and_ziplists
            item_kind::hash_listpack: key_and_packed(packing::listpack)
            item_kind::sorted_set_listpack: key_and_packed(packing::listpack)
            item_kind::list_quicklist_2: key_and_nodes
            _: unknown
  nothing: {}
  unknown:
    seq:
      - id: data
        size-eos: true
  table_sizes:
    seq:
      - id: num_keys
        type: length
      - id: num_expiring_keys
        type: length
  pair:
    seq:
      - id: key
        type: string
      - id: value
        type: string
  key_and_strings:
    seq:
      - id: key
        type: string
      - id: num_elements
        type: length
      - id: elements
        type: string
        repeat: expr
        repeat-expr: num_elements.value
  key_and_pairs:
    seq:
      - id: key
        type: string
      - id: num_fields
        type: length
      - id: fields
        type: pair
        repeat: expr
        repeat-expr: num_fields.value
  key_and_scores:
    seq:
      - id: key
        type: string
      - id: num_elements
        type: length
      - id: elements
        type: element_and_score
        repeat: expr
        repeat-expr: num_elements.value
  element_and_score:
    seq:
      - id: element
        type: string
      - id: len_score
        type: u1
        doc: 253 for what is not a number, 254 for infinity, 255 for minus infinity.
      - id: score
        type: str
        size: len_score
        encoding: ASCII
        if: len_score < 253
  key_and_doubles:
    seq:
      - id: key
        type: string
      - id: num_elements
        type: length
      - id: elements
        type: element_and_double
        repeat: expr
        repeat-expr: num_elements.value
  element_and_double:
    seq:
      - id: element
        type: string
      - id: score
        type: f8
  key_and_packed:
    params:
      - id: packing
        type: u1
        enum: packing
    seq:
      - id: key
        type: string
      - id: elements
        type: packed(packing)
  key_and_ziplists:
    seq:
      - id: key
        type: string
      - id: num_nodes
        type: length
      - id: nodes
        type: packed(packing::ziplist)
        repeat: expr
        repeat-expr: num_nodes.value
  key_and_nodes:
    seq:
      - id: key
        type: string
      - id: num_nodes
        type: length
      - id: nodes
        type: node
        repeat: expr
        repeat-expr: num_nodes.value
  node:
    seq:
      - id: container
        type: length
        doc: 1 for one element as it is, 2 for a listpack.
      - id: elements
        type: 'packed(container.value == 2 ? packing::listpack : packing::one)'
  length:
    doc: |
      In the lowest six bits, in fourteen, or in the number that comes next.
      Form 3 is that of a string that is a number or compressed.
    seq:
      - id: form
        type: b2
      - id: high
        type: b6
      - id: low
        type: u1
        if: form == 1
      - id: long
        type: u4be
        if: form == 2 and high == 0
      - id: longer
        type: u8be
        if: form == 2 and high != 0
    instances:
      value:
        value: 'form == 1 ? high << 8 | low : form == 2 ? (high == 0 ? long : longer) : high'
        if: form != 3
  string:
    seq:
      - id: len
        type: length
      - id: value
        type: str
        size: len.value
        encoding: UTF-8
        if: len.form != 3
      - id: number
        type:
          switch-on: len.high
          cases:
            0: s1
            1: s2
            2: s4
        if: len.form == 3 and len.high < 3
      - id: compressed
        type: compressed
        if: len.form == 3 and len.high == 3
  compressed:
    seq:
      - id: len_data
        type: length
      - id: len_uncompressed
        type: length
      - id: data
        size: len_data.value
        doc: By LZF.
  packed:
    doc: A string that holds elements.
    params:
      - id: packing
        type: u1
        enum: packing
    seq:
      - id: len
        type: length
      - id: value
        size: len.value
        type:
          switch-on: packing
          cases:
            packing::ziplist: ziplist
            packing::intset: intset
            packing::listpack: listpack
        if: len.form != 3
      - id: compressed
        type: compressed
        if: len.form == 3
  intset:
    seq:
      - id: len_element
        type: u4
        valid:
          any-of: [2, 4, 8]
      - id: num_elements
        type: u4
      - id: elements
        type:
          switch-on: len_element
          cases:
            2: s2
            4: s4
            8: s8
        repeat: expr
        repeat-expr: num_elements
  ziplist:
    seq:
      - id: len
        type: u4
        -relation: {len: _io}
      - id: ofs_last
        type: u4
        doc: Of the last element, or of the end when there is none.
      - id: num_elements
        type: u2
        valid:
          max: 65534
      - id: elements
        type: ziplist_element(_index)
        repeat: expr
        repeat-expr: num_elements
      - id: end
        contents: [255]
    instances:
      last:
        pos: ofs_last
        size: 0
  ziplist_element:
    params:
      - id: index
        type: u4
    seq:
      - id: len_previous
        type: u1
        doc: Of the element before, 0 for the first, 254 when it is said next.
        -relation: {value: 'index == 0 ? 0 : _parent.elements[index - 1].len < 254 ? _parent.elements[index - 1].len : 254'}
      - id: len_previous_long
        type: u4
        if: len_previous == 254
        -relation: {value: '_parent.elements[index - 1].len'}
      - id: form
        type: b2
      - id: high
        type: b6
      - id: low
        type: u1
        if: form == 1
      - id: long
        type: u4be
        if: form == 2
      - id: text
        type: str
        size: 'form == 0 ? high : form == 1 ? high << 8 | low : long'
        encoding: UTF-8
        if: form != 3
      - id: number
        type:
          switch-on: high
          cases:
            0x00: s2
            0x10: s4
            0x20: s8
            0x30: s3
            0x3e: s1
        if: form == 3
        doc: One less than the lowest four bits of high, for the other values of it.
    instances:
      len:
        value: '(len_previous == 254 ? 5 : 1) + (form == 0 ? 1 + high : form == 1 ? 2 + (high << 8 | low) : form == 2 ? 5 + long : high == 0 ? 3 : high == 0x10 ? 5 : high == 0x20 ? 9 : high == 0x30 ? 4 : high == 0x3e ? 2 : 1)'
  s3:
    seq:
      - id: low
        type: u2
      - id: high
        type: s1
    instances:
      value:
        value: high << 16 | low
  listpack:
    doc-ref: https://github.com/antirez/listpack/blob/master/listpack.md
    seq:
      - id: len
        type: u4
        -relation: {len: _io}
      - id: num_elements
        type: u2
        valid:
          max: 65534
      - id: elements
        type: listpack_element
        repeat: expr
        repeat-expr: num_elements
      - id: end
        contents: [255]
  listpack_element:
    seq:
      - id: head
        type: u1
        doc: |
          Below 128, the number itself. Below 192, the length of a text in six
          bits. Below 224, the highest five bits of a number of thirteen. Below
          240, the highest four of a length of twelve.
      - id: low
        type: u1
        if: head >= 192 and head < 240
      - id: len_text
        type: u4
        if: head == 240
      - id: text
        type: str
        size: 'head < 192 ? head - 128 : head < 240 ? (head - 224) << 8 | low : len_text'
        encoding: UTF-8
        if: (head >= 128 and head < 192) or (head >= 224 and head <= 240)
      - id: number
        type:
          switch-on: head
          cases:
            241: s2
            242: s3
            243: s4
            244: s8
      - id: len_again
        type: 'group(_index, num_groups, len_element)'
        repeat: expr
        repeat-expr: num_groups
        doc: Of the element, to read them from the last to the first.
    instances:
      len_element:
        value: 'head < 128 ? 1 : head < 192 ? 1 + head - 128 : head < 224 ? 2 : head < 240 ? 2 + ((head - 224) << 8 | low) : head == 240 ? 5 + len_text : head == 241 ? 3 : head == 242 ? 4 : head == 243 ? 5 : 9'
      num_groups:
        value: 'len_element < 1 << 7 ? 1 : len_element < 1 << 14 ? 2 : len_element < 1 << 21 ? 3 : len_element < 1 << 28 ? 4 : 5'
  group:
    params:
      - id: index
        type: u1
      - id: num_groups
        type: u1
      - id: len
        type: u8
    seq:
      - id: goes_on
        type: b1
        -relation: {value: index != 0}
      - id: bits
        type: b7
        -relation: {value: 'len >> 7 * (num_groups - 1 - index) & 0x7f'}
enums:
  packing:
    0: one
    1: ziplist
    2: intset
    3: listpack
  item_kind:
    0: string
    1: list
    2: set
    3: sorted_set
    4: hash
    5: sorted_set_of_doubles
    9: zipmap
    10: list_ziplist
    11: set_intset
    12: sorted_set_ziplist
    13: hash_ziplist
    14: list_quicklist
    16: hash_listpack
    17: sorted_set_listpack
    18: list_quicklist_2
    245: function
    248: idle_time
    249: frequency
    250: auxiliary
    251: table_sizes
    252: expires_in_milliseconds
    253: expires_in_seconds
    254: database
    255: end
