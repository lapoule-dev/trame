meta:
  id: orc
  title: Apache ORC
  license: MIT
  endian: le
doc: |
  The tail: what the footer and the statistics of the stripes say, when they
  are not compressed. The stripes are left as bytes: their columns are encoded
  in several ways, and most often compressed.
doc-ref: https://orc.apache.org/specification/ORCv1/
seq:
  - id: magic
    contents: [79, 82, 67]
  - id: stripes
    size: _io.size - _io.pos - postscript.fields.last.len_metadata - postscript.fields.last.len_footer - len_postscript - 1
  - id: metadata
    type: section(message_kind::metadata)
    size: postscript.fields.last.len_metadata
  - id: footer
    type: section(message_kind::footer)
    size: postscript.fields.last.len_footer
instances:
  len_postscript:
    pos: _io.size - 1
    type: u1
  postscript:
    pos: _io.size - 1 - len_postscript
    type: postscript
    size: len_postscript
types:
  postscript:
    seq:
      - id: fields
        type: 'postscript_field(_index != 0 ? fields[_index - 1].len_footer : 0, _index != 0 ? fields[_index - 1].len_metadata : 0, _index != 0 ? fields[_index - 1].compression : 0)'
        repeat: eos
  postscript_field:
    params:
      - id: len_footer_before
        type: u8
      - id: len_metadata_before
        type: u8
      - id: compression_before
        type: u8
    seq:
      - id: field
        type: field(message_kind::postscript)
    instances:
      len_footer:
        value: 'field.number == 1 ? field.value.value : len_footer_before'
      len_metadata:
        value: 'field.number == 5 ? field.value.value : len_metadata_before'
      compression:
        value: 'field.number == 2 ? field.value.value : compression_before'
  section:
    params:
      - id: kind
        type: u4
        enum: message_kind
    seq:
      - id: message
        type: message(kind)
        if: _root.postscript.fields.last.compression == 0
      - id: chunks
        type: chunk(kind)
        repeat: eos
        if: _root.postscript.fields.last.compression != 0
  chunk:
    meta:
      bit-endian: le
    params:
      - id: kind
        type: u4
        enum: message_kind
    seq:
      - id: is_original
        type: b1
        doc: The bytes as they are, for they got no shorter.
      - id: len_data
        type: b23
      - id: data
        size: len_data
        type:
          switch-on: is_original and len_data == _io.size - 3
          cases:
            true: message(kind)
  message:
    doc-ref: https://protobuf.dev/programming-guides/encoding/
    params:
      - id: kind
        type: u4
        enum: message_kind
    seq:
      - id: fields
        type: field(kind)
        repeat: eos
  field:
    params:
      - id: kind
        type: u4
        enum: message_kind
    seq:
      - id: key
        type: varint
      - id: value
        type: varint
        if: wire_type == 0
      - id: double
        type: f8
        if: wire_type == 1
      - id: float
        type: f4
        if: wire_type == 5
      - id: len_body
        type: varint
        if: wire_type == 2
      - id: body
        size: len_body.value
        if: wire_type == 2
        type:
          switch-on: meaning
          cases:
            meaning::postscript_version: varints
            meaning::postscript_magic: text
            meaning::metadata_stripe_statistics: message(message_kind::stripe_statistics)
            meaning::stripe_statistics_column: message(message_kind::column_statistics)
            meaning::footer_stripe: message(message_kind::stripe)
            meaning::footer_type: message(message_kind::type)
            meaning::footer_metadata: message(message_kind::user_metadata)
            meaning::footer_statistics: message(message_kind::column_statistics)
            meaning::footer_software_version: text
            meaning::type_subtypes: varints
            meaning::type_field_name: text
            meaning::type_attribute: message(message_kind::attribute)
            meaning::attribute_key: text
            meaning::attribute_value: text
            meaning::user_metadata_name: text
            meaning::column_integers: message(message_kind::integer_statistics)
            meaning::column_doubles: message(message_kind::double_statistics)
            meaning::column_strings: message(message_kind::string_statistics)
            meaning::column_buckets: message(message_kind::bucket_statistics)
            meaning::column_decimals: message(message_kind::decimal_statistics)
            meaning::column_dates: message(message_kind::integer_statistics)
            meaning::column_binaries: message(message_kind::binary_statistics)
            meaning::column_timestamps: message(message_kind::timestamp_statistics)
            meaning::string_minimum: text
            meaning::string_maximum: text
            meaning::bucket_counts: varints
            meaning::decimal_minimum: text
            meaning::decimal_maximum: text
            meaning::decimal_sum: text
    instances:
      number:
        value: key.value >> 3
      wire_type:
        value: key.value & 7
      meaning:
        value: 'kind.to_i * 100 + (number == 8000 ? 99 : number)'
        enum: meaning
      signed:
        value: 'value.value >> 1 ^ -(value.value & 1)'
        if: wire_type == 0 and kind.to_i >= 20
        doc: What a value of the statistics of numbers is worth.
  varints:
    seq:
      - id: values
        type: varint
        repeat: eos
  varint:
    doc: A number in groups of seven bits, the lowest first.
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
        valid: 'index < 9 and goes_on'
      - id: bits
        type: b7
    instances:
      so_far:
        value: before + (bits << 7 * index)
  text:
    seq:
      - id: text
        type: str
        size-eos: true
        encoding: UTF-8
enums:
  message_kind:
    1: postscript
    2: metadata
    3: stripe_statistics
    4: column_statistics
    5: footer
    6: stripe
    7: type
    8: attribute
    9: user_metadata
    10: double_statistics
    11: bucket_statistics
    12: decimal_statistics
    20: integer_statistics
    21: string_statistics
    22: binary_statistics
    23: timestamp_statistics
  meaning:
    101: postscript_len_footer
    102: postscript_compression
    103: postscript_compression_block_size
    104: postscript_version
    105: postscript_len_metadata
    106: postscript_writer_version
    199: postscript_magic
    201: metadata_stripe_statistics
    301: stripe_statistics_column
    401: column_num_values
    402: column_integers
    403: column_doubles
    404: column_strings
    405: column_buckets
    406: column_decimals
    407: column_dates
    408: column_binaries
    409: column_timestamps
    410: column_has_null
    501: footer_len_header
    502: footer_len_content
    503: footer_stripe
    504: footer_type
    505: footer_metadata
    506: footer_num_rows
    507: footer_statistics
    508: footer_row_index_stride
    509: footer_writer
    510: footer_encryption
    511: footer_calendar
    512: footer_software_version
    601: stripe_offset
    602: stripe_len_index
    603: stripe_len_data
    604: stripe_len_footer
    605: stripe_num_rows
    701: type_kind
    702: type_subtypes
    703: type_field_name
    704: type_maximum_length
    705: type_precision
    706: type_scale
    707: type_attribute
    801: attribute_key
    802: attribute_value
    901: user_metadata_name
    902: user_metadata_value
    1001: double_minimum
    1002: double_maximum
    1003: double_sum
    1101: bucket_counts
    1201: decimal_minimum
    1202: decimal_maximum
    1203: decimal_sum
    2001: integer_minimum
    2002: integer_maximum
    2003: integer_sum
    2101: string_minimum
    2102: string_maximum
    2103: string_sum_of_lengths
    2201: binary_sum_of_lengths
    2301: timestamp_minimum
    2302: timestamp_maximum
    2303: timestamp_minimum_utc
    2304: timestamp_maximum_utc
