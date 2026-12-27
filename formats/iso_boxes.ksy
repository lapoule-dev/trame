meta:
  id: iso_boxes
  title: Boxes of ISO base media, one after another
  license: MIT
  endian: be
doc: |
  What MP4, QuickTime, HEIF and AVIF files are made of, and the segments that
  are sent of them. A box whose type has no case here is left as bytes, and so
  is the media.

  The offsets that are counted from the start of the file have an instance of
  no byte at the place they give, by which they follow what they point to. The
  data_offset of a fragment and the sizes of sidx are counted from elsewhere,
  and do not.
doc-ref: https://mp4ra.org/registered-types/boxes
seq:
  - id: boxes
    type: box
    repeat: eos
types:
  box:
    seq:
      - id: len
        type: u4
        doc: |
          With the eight bytes of these two fields. 1 for a longer box, 0 for
          the last box of a file, which goes to its end. QuickTime may end a
          list with a length of 0 alone.
      - id: type
        type: str
        size: 4
        encoding: ISO-8859-1
        if: len != 0 or not _io.eof
      - id: len_long
        type: u8
        if: len == 1
      - id: body
        size: 'len == 1 ? len_long - 16 : len - 8'
        if: len != 0
        type:
          switch-on: type
          cases:
            '"moov"': iso_boxes
            '"trak"': iso_boxes
            '"edts"': iso_boxes
            '"mdia"': iso_boxes
            '"minf"': iso_boxes
            '"dinf"': iso_boxes
            '"stbl"': iso_boxes
            '"mvex"': iso_boxes
            '"moof"': iso_boxes
            '"traf"': iso_boxes
            '"mfra"': iso_boxes
            '"udta"': iso_boxes
            '"iprp"': iso_boxes
            '"ipco"': iso_boxes
            '"sinf"': iso_boxes
            '"schi"': iso_boxes
            '"rinf"': iso_boxes
            '"gmhd"': iso_boxes
            '"wave"': iso_boxes
            '"ftyp"': file_type
            '"styp"': file_type
            '"meta"': meta_box
            '"mvhd"': movie_header
            '"tkhd"': track_header
            '"tref"': track_references
            '"elst"': edit_list
            '"mdhd"': media_header
            '"hdlr"': handler
            '"vmhd"': video_header
            '"smhd"': sound_header
            '"dref"': data_references
            '"url "': data_location
            '"stsd"': sample_descriptions
            '"stts"': time_to_sample
            '"ctts"': composition_offsets
            '"stss"': sync_samples
            '"stsc"': sample_to_chunk
            '"stsz"': sample_sizes
            '"stco"': chunk_offsets
            '"co64"': chunk_offsets_long
            '"sdtp"': sample_dependencies
            '"sbgp"': sample_to_group
            '"sgpd"': group_descriptions
            '"mehd"': fragments_header
            '"trex"': track_extends
            '"mfhd"': fragment_header
            '"tfhd"': track_fragment_header
            '"tfdt"': track_fragment_time
            '"trun"': track_run
            '"tfra"': track_fragments
            '"mfro"': fragments_offset
            '"sidx"': segment_index
            '"emsg"': event_message
            '"pssh"': protection_header
            '"schm"': scheme_type
            '"tenc"': track_encryption
            '"frma"': four_letters
            '"esds"': elementary_stream
            '"avcC"': avc_config
            '"hvcC"': hevc_config
            '"av1C"': av1_config
            '"btrt"': bit_rates
            '"pasp"': pixel_aspect
            '"clap"': clean_aperture
            '"colr"': colour
            '"pitm"': primary_item
            '"iinf"': item_infos
            '"infe"': item_info
            '"iref"': item_references
            '"iloc"': item_locations
            '"ipma"': item_properties
            '"ispe"': image_size
            '"pixi"': pixel_info
            '"irot"': rotation
            '"imir"': mirror
            '"auxC"': auxiliary_type
            '"keys"': metadata_keys
            '"ilst"': metadata_items
      - id: rest
        size-eos: true
        if: len == 0
  file_type:
    seq:
      - id: major_brand
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: minor_version
        type: u4
      - id: compatible_brands
        type: str
        size: 4
        encoding: ISO-8859-1
        repeat: eos
  meta_box:
    doc: In QuickTime, only boxes.
    seq:
      - id: version_and_flags
        type: u4
        if: first_type != "hdlr"
      - id: boxes
        type: box
        repeat: eos
    instances:
      first_type:
        pos: 4
        type: str
        size: 4
        encoding: ISO-8859-1
  movie_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: creation_time
        type: 'time(version)'
      - id: modification_time
        type: 'time(version)'
      - id: timescale
        type: u4
        doc: Units of time in a second.
      - id: duration
        type: 'time(version)'
      - id: rate
        type: s4
        doc: In units of 1/65536, as every number of a matrix but the last three.
      - id: volume
        type: s2
        doc: In units of 1/256.
      - id: reserved
        size: 10
      - id: matrix
        type: s4
        repeat: expr
        repeat-expr: 9
      - id: pre_defined
        size: 24
      - id: next_track_id
        type: u4
  time:
    doc: In seconds since 1904, or a duration in the units that a timescale says.
    params:
      - id: version
        type: u1
    seq:
      - id: value
        type:
          switch-on: version
          cases:
            0: u4
            _: u8
  track_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
        doc: 1 for an enabled track, 2 when in the movie, 4 when in its preview.
      - id: creation_time
        type: 'time(version)'
      - id: modification_time
        type: 'time(version)'
      - id: track_id
        type: u4
      - id: reserved
        type: u4
      - id: duration
        type: 'time(version)'
        doc: In units of the movie.
      - id: reserved_too
        type: u8
      - id: layer
        type: s2
      - id: alternate_group
        type: s2
      - id: volume
        type: s2
      - id: reserved_last
        type: u2
      - id: matrix
        type: s4
        repeat: expr
        repeat-expr: 9
      - id: width
        type: u4
        doc: In units of 1/65536, as the height.
      - id: height
        type: u4
  track_references:
    seq:
      - id: references
        type: track_reference
        repeat: eos
  track_reference:
    seq:
      - id: len
        type: u4
      - id: type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: track_ids
        size: len - 8
        type: numbers
  numbers:
    seq:
      - id: numbers
        type: u4
        repeat: eos
  edit_list:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_entries
        type: u4
      - id: entries
        type: edit
        repeat: expr
        repeat-expr: num_entries
  edit:
    seq:
      - id: segment_duration
        type: 'time(_parent.version)'
      - id: media_time
        type:
          switch-on: _parent.version
          cases:
            0: s4
            _: s8
        doc: -1 for an empty edit.
      - id: media_rate
        type: s4
        doc: In units of 1/65536.
  media_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: creation_time
        type: 'time(version)'
      - id: modification_time
        type: 'time(version)'
      - id: timescale
        type: u4
      - id: duration
        type: 'time(version)'
      - id: pad
        type: b1
      - id: language
        type: b5
        repeat: expr
        repeat-expr: 3
        doc: Three letters of ISO 639-2, 1 for a.
      - id: pre_defined
        type: u2
  handler:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: pre_defined
        type: u4
      - id: handler_type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: reserved
        size: 12
      - id: name
        type: str
        size-eos: true
        terminator: 0
        encoding: UTF-8
  video_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: graphics_mode
        type: u2
      - id: op_color
        type: u2
        repeat: expr
        repeat-expr: 3
  sound_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: balance
        type: s2
      - id: reserved
        type: u2
  data_references:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_entries
        type: u4
      - id: entries
        type: box
        repeat: expr
        repeat-expr: num_entries
  data_location:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
        doc: 1 when the media is in this file.
      - id: location
        type: strz
        encoding: UTF-8
        if: not _io.eof
  sample_descriptions:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_entries
        type: u4
      - id: entries
        type: sample_description
        repeat: expr
        repeat-expr: num_entries
  sample_description:
    seq:
      - id: len
        type: u4
      - id: format
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: reserved
        contents: [0, 0, 0, 0, 0, 0]
      - id: data_reference_index
        type: u2
      - id: body
        size: len - 16
        type:
          switch-on: format
          cases:
            '"avc1"': visual_sample
            '"avc3"': visual_sample
            '"hvc1"': visual_sample
            '"hev1"': visual_sample
            '"av01"': visual_sample
            '"vp08"': visual_sample
            '"vp09"': visual_sample
            '"mp4v"': visual_sample
            '"apcn"': visual_sample
            '"apch"': visual_sample
            '"jpeg"': visual_sample
            '"encv"': visual_sample
            '"mp4a"': 'audio_sample(_parent.version)'
            '"alac"': 'audio_sample(_parent.version)'
            '"ac-3"': 'audio_sample(_parent.version)'
            '"ec-3"': 'audio_sample(_parent.version)'
            '"Opus"': 'audio_sample(_parent.version)'
            '"fLaC"': 'audio_sample(_parent.version)'
            '"sowt"': 'audio_sample(_parent.version)'
            '"twos"': 'audio_sample(_parent.version)'
            '"lpcm"': 'audio_sample(_parent.version)'
            '"enca"': 'audio_sample(_parent.version)'
  visual_sample:
    seq:
      - id: version
        type: u2
      - id: revision
        type: u2
      - id: vendor
        size: 4
      - id: temporal_quality
        type: u4
      - id: spatial_quality
        type: u4
      - id: width
        type: u2
      - id: height
        type: u2
      - id: horizontal_resolution
        type: u4
        doc: Pixels in an inch, in units of 1/65536, as the vertical one.
      - id: vertical_resolution
        type: u4
      - id: reserved
        type: u4
      - id: frame_count
        type: u2
      - id: len_compressor_name
        type: u1
        valid:
          max: 31
      - id: compressor_name
        type: str
        size: len_compressor_name
        encoding: UTF-8
      - id: padding
        size: 31 - len_compressor_name
      - id: depth
        type: u2
      - id: color_table_id
        type: s2
      - id: boxes
        type: box
        repeat: eos
  audio_sample:
    params:
      - id: version_of_list
        type: u1
    seq:
      - id: version
        type: u2
        doc: Below 3. 1 and 2 are of QuickTime, or 1 of a list of version 1.
      - id: revision
        type: u2
      - id: vendor
        size: 4
      - id: num_channels
        type: u2
      - id: sample_size
        type: u2
      - id: compression_id
        type: s2
      - id: packet_size
        type: u2
      - id: sample_rate
        type: u4
        doc: In units of 1/65536.
      - id: packets
        type: audio_packets
        if: version == 1 and version_of_list == 0
      - id: more
        type: audio_sample_more
        if: version == 2
      - id: boxes
        type: box
        repeat: eos
  audio_packets:
    seq:
      - id: samples_per_packet
        type: u4
      - id: bytes_per_packet
        type: u4
      - id: bytes_per_frame
        type: u4
      - id: bytes_per_sample
        type: u4
  audio_sample_more:
    seq:
      - id: len_struct
        type: u4
      - id: sample_rate
        type: f8
      - id: num_channels
        type: u4
      - id: always_7f000000
        type: u4
      - id: bits_per_channel
        type: u4
      - id: flags
        type: u4
      - id: bytes_per_packet
        type: u4
      - id: frames_per_packet
        type: u4
  time_to_sample:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_entries
        type: u4
      - id: entries
        type: sample_time
        repeat: expr
        repeat-expr: num_entries
  sample_time:
    seq:
      - id: num_samples
        type: u4
      - id: duration
        type: u4
  composition_offsets:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_entries
        type: u4
      - id: entries
        type: composition_offset
        repeat: expr
        repeat-expr: num_entries
  composition_offset:
    seq:
      - id: num_samples
        type: u4
      - id: offset
        type: s4
        doc: Of version 0, a number that has no sign.
  sync_samples:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_samples
        type: u4
      - id: samples
        type: u4
        repeat: expr
        repeat-expr: num_samples
  sample_to_chunk:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_entries
        type: u4
      - id: entries
        type: chunk_run
        repeat: expr
        repeat-expr: num_entries
  chunk_run:
    seq:
      - id: first_chunk
        type: u4
      - id: samples_per_chunk
        type: u4
      - id: sample_description_index
        type: u4
  sample_sizes:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: sample_size
        type: u4
        doc: 0 when each sample has its own.
      - id: num_samples
        type: u4
      - id: sizes
        type: u4
        repeat: expr
        repeat-expr: num_samples
        if: sample_size == 0
  chunk_offsets:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_chunks
        type: u4
      - id: chunks
        type: chunk_offset
        repeat: expr
        repeat-expr: num_chunks
  chunk_offset:
    seq:
      - id: ofs
        type: u4
    instances:
      start:
        io: _root._io
        pos: ofs
        size: 0
  chunk_offsets_long:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_chunks
        type: u4
      - id: chunks
        type: chunk_offset_long
        repeat: expr
        repeat-expr: num_chunks
  chunk_offset_long:
    seq:
      - id: ofs
        type: u8
    instances:
      start:
        io: _root._io
        pos: ofs
        size: 0
  sample_dependencies:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: samples
        type: sample_dependency
        repeat: eos
  sample_dependency:
    seq:
      - id: is_leading
        type: b2
      - id: depends_on
        type: b2
      - id: is_depended_on
        type: b2
      - id: has_redundancy
        type: b2
  sample_to_group:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: grouping_type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: grouping_type_parameter
        type: u4
        if: version == 1
      - id: num_entries
        type: u4
      - id: entries
        type: sample_group
        repeat: expr
        repeat-expr: num_entries
  sample_group:
    seq:
      - id: num_samples
        type: u4
      - id: group_description_index
        type: u4
  group_descriptions:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: grouping_type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: default_len
        type: u4
        if: version == 1
        doc: 0 when each entry has its own.
      - id: default_sample_description_index
        type: u4
        if: version >= 2
      - id: num_entries
        type: u4
      - id: entries
        size-eos: true
  fragments_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: fragment_duration
        type: 'time(version)'
  track_extends:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: track_id
        type: u4
      - id: default_sample_description_index
        type: u4
      - id: default_sample_duration
        type: u4
      - id: default_sample_size
        type: u4
      - id: default_sample_flags
        type: u4
  fragment_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: sequence_number
        type: u4
  track_fragment_header:
    seq:
      - id: version
        type: u1
      - id: reserved
        type: b6
      - id: default_base_is_moof
        type: b1
      - id: duration_is_empty
        type: b1
      - id: reserved_too
        type: b10
      - id: has_default_sample_flags
        type: b1
      - id: has_default_sample_size
        type: b1
      - id: has_default_sample_duration
        type: b1
      - id: reserved_last
        type: b1
      - id: has_sample_description_index
        type: b1
      - id: has_base_data_offset
        type: b1
      - id: track_id
        type: u4
      - id: base_data_offset
        type: u8
        if: has_base_data_offset
      - id: sample_description_index
        type: u4
        if: has_sample_description_index
      - id: default_sample_duration
        type: u4
        if: has_default_sample_duration
      - id: default_sample_size
        type: u4
        if: has_default_sample_size
      - id: default_sample_flags
        type: u4
        if: has_default_sample_flags
  track_fragment_time:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: base_media_decode_time
        type: 'time(version)'
  track_run:
    seq:
      - id: version
        type: u1
      - id: reserved
        type: b12
      - id: has_composition_offsets
        type: b1
      - id: has_flags
        type: b1
      - id: has_sizes
        type: b1
      - id: has_durations
        type: b1
      - id: reserved_too
        type: b5
      - id: has_first_sample_flags
        type: b1
      - id: reserved_last
        type: b1
      - id: has_data_offset
        type: b1
      - id: num_samples
        type: u4
      - id: data_offset
        type: s4
        if: has_data_offset
        doc: |
          From the start of the moof, or from the offset that the header of
          the track fragment gives.
      - id: first_sample_flags
        type: u4
        if: has_first_sample_flags
      - id: samples
        type: run_sample
        repeat: expr
        repeat-expr: num_samples
  run_sample:
    seq:
      - id: duration
        type: u4
        if: _parent.has_durations
      - id: size
        type: u4
        if: _parent.has_sizes
      - id: flags
        type: u4
        if: _parent.has_flags
      - id: composition_offset
        type: s4
        if: _parent.has_composition_offsets
  track_fragments:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: track_id
        type: u4
      - id: reserved
        type: b26
      - id: len_traf_number_minus_1
        type: b2
      - id: len_trun_number_minus_1
        type: b2
      - id: len_sample_number_minus_1
        type: b2
      - id: num_entries
        type: u4
      - id: entries
        type: track_fragment
        repeat: expr
        repeat-expr: num_entries
  track_fragment:
    seq:
      - id: time
        type: 'time(_parent.version)'
      - id: ofs_moof
        type: 'time(_parent.version)'
      - id: traf_number
        size: _parent.len_traf_number_minus_1 + 1
      - id: trun_number
        size: _parent.len_trun_number_minus_1 + 1
      - id: sample_number
        size: _parent.len_sample_number_minus_1 + 1
    instances:
      moof:
        io: _root._io
        pos: ofs_moof.value
        size: 0
  fragments_offset:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: len_mfra
        type: u4
        doc: Of the box that holds this one, which ends the file.
        -relation: {value: '_parent._parent.as<iso_boxes>._parent.as<box>.len'}
  segment_index:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: reference_id
        type: u4
      - id: timescale
        type: u4
      - id: earliest_presentation_time
        type: 'time(version)'
      - id: first_offset
        type: 'time(version)'
        doc: From the end of this box.
      - id: reserved
        type: u2
      - id: num_references
        type: u2
      - id: references
        type: segment_reference
        repeat: expr
        repeat-expr: num_references
  segment_reference:
    seq:
      - id: is_index
        type: b1
      - id: referenced_size
        type: b31
      - id: subsegment_duration
        type: u4
      - id: starts_with_sap
        type: b1
      - id: sap_type
        type: b3
      - id: sap_delta_time
        type: b28
  event_message:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: timing
        type: event_timing
        if: version == 1
      - id: scheme_id_uri
        type: strz
        encoding: UTF-8
      - id: value
        type: strz
        encoding: UTF-8
      - id: timing_after
        type: event_timing
        if: version == 0
      - id: message_data
        size-eos: true
  event_timing:
    seq:
      - id: timescale
        type: u4
      - id: presentation_time
        type: 'time(_parent.version)'
        doc: Of version 0, from the earliest time of the segment.
      - id: event_duration
        type: u4
      - id: id
        type: u4
  protection_header:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: system_id
        size: 16
      - id: num_key_ids
        type: u4
        if: version > 0
      - id: key_ids
        size: 16
        repeat: expr
        repeat-expr: num_key_ids
        if: version > 0
      - id: len_data
        type: u4
      - id: data
        size: len_data
  scheme_type:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: scheme_type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: scheme_version
        type: u4
      - id: scheme_uri
        type: strz
        encoding: UTF-8
        if: flags & 1 != 0
  track_encryption:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: reserved
        type: u1
      - id: num_crypt_blocks
        type: b4
      - id: num_skip_blocks
        type: b4
      - id: is_protected
        type: u1
      - id: len_iv
        type: u1
      - id: key_id
        size: 16
      - id: len_constant_iv
        type: u1
        if: is_protected == 1 and len_iv == 0
      - id: constant_iv
        size: len_constant_iv
        if: is_protected == 1 and len_iv == 0
  four_letters:
    seq:
      - id: value
        type: str
        size: 4
        encoding: ISO-8859-1
  elementary_stream:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: descriptors
        type: descriptor
        repeat: eos
  descriptor:
    seq:
      - id: tag
        type: u1
        enum: descriptor_tag
      - id: len
        type: descriptor_len
      - id: body
        size: len.value
        type:
          switch-on: tag
          cases:
            descriptor_tag::elementary_stream: stream_descriptor
            descriptor_tag::decoder_config: decoder_descriptor
  descriptor_len:
    doc: A number in groups of seven bits, the highest first.
    seq:
      - id: groups
        type: 'group(_index != 0 ? groups[_index - 1].so_far : 0)'
        repeat: until
        repeat-until: not _.goes_on
    instances:
      value:
        value: groups.last.so_far
  group:
    params:
      - id: before
        type: u4
    seq:
      - id: goes_on
        type: b1
      - id: bits
        type: b7
    instances:
      so_far:
        value: before << 7 | bits
  stream_descriptor:
    seq:
      - id: stream_id
        type: u2
      - id: depends_on_stream
        type: b1
      - id: has_url
        type: b1
      - id: has_clock_stream
        type: b1
      - id: priority
        type: b5
      - id: depended_on_stream_id
        type: u2
        if: depends_on_stream
      - id: len_url
        type: u1
        if: has_url
      - id: url
        type: str
        size: len_url
        encoding: UTF-8
        if: has_url
      - id: clock_stream_id
        type: u2
        if: has_clock_stream
      - id: descriptors
        type: descriptor
        repeat: eos
  decoder_descriptor:
    seq:
      - id: object_type
        type: u1
      - id: stream_type
        type: b6
      - id: is_upstream
        type: b1
      - id: reserved
        type: b1
      - id: buffer_size
        type: b24
      - id: max_bit_rate
        type: u4
      - id: average_bit_rate
        type: u4
      - id: descriptors
        type: descriptor
        repeat: eos
  avc_config:
    seq:
      - id: version
        type: u1
      - id: profile
        type: u1
      - id: profile_compatibility
        type: u1
      - id: level
        type: u1
      - id: reserved
        type: b6
      - id: len_nal_unit_len_minus_1
        type: b2
      - id: reserved_too
        type: b3
      - id: num_sequence_parameter_sets
        type: b5
      - id: sequence_parameter_sets
        type: nal_unit
        repeat: expr
        repeat-expr: num_sequence_parameter_sets
      - id: num_picture_parameter_sets
        type: u1
      - id: picture_parameter_sets
        type: nal_unit
        repeat: expr
        repeat-expr: num_picture_parameter_sets
      - id: high_profile
        size-eos: true
        doc: The format of the colours and more parameter sets, of the profiles that have it.
  nal_unit:
    seq:
      - id: len
        type: u2
      - id: data
        size: len
  hevc_config:
    seq:
      - id: version
        type: u1
      - id: profile_space
        type: b2
      - id: is_high_tier
        type: b1
      - id: profile
        type: b5
      - id: profile_compatibility
        type: u4
      - id: constraint_flags
        type: b48
      - id: level
        type: u1
      - id: reserved
        type: b4
      - id: min_spatial_segmentation
        type: b12
      - id: reserved_2
        type: b6
      - id: parallelism_type
        type: b2
      - id: reserved_3
        type: b6
      - id: chroma_format
        type: b2
      - id: reserved_4
        type: b5
      - id: bit_depth_luma_minus_8
        type: b3
      - id: reserved_5
        type: b5
      - id: bit_depth_chroma_minus_8
        type: b3
      - id: average_frame_rate
        type: u2
        doc: Frames in 256 seconds, 0 when it is not said.
      - id: constant_frame_rate
        type: b2
      - id: num_temporal_layers
        type: b3
      - id: is_temporal_id_nested
        type: b1
      - id: len_nal_unit_len_minus_1
        type: b2
      - id: num_arrays
        type: u1
      - id: arrays
        type: nal_unit_array
        repeat: expr
        repeat-expr: num_arrays
  nal_unit_array:
    seq:
      - id: is_complete
        type: b1
      - id: reserved
        type: b1
      - id: nal_unit_type
        type: b6
      - id: num_nal_units
        type: u2
      - id: nal_units
        type: nal_unit
        repeat: expr
        repeat-expr: num_nal_units
  av1_config:
    doc-ref: https://aomediacodec.github.io/av1-isobmff/#av1codecconfigurationbox-syntax
    seq:
      - id: marker
        type: b1
      - id: version
        type: b7
      - id: profile
        type: b3
      - id: level
        type: b5
      - id: tier
        type: b1
      - id: has_high_bit_depth
        type: b1
      - id: has_twelve_bits
        type: b1
      - id: is_monochrome
        type: b1
      - id: chroma_subsampling_x
        type: b1
      - id: chroma_subsampling_y
        type: b1
      - id: chroma_sample_position
        type: b2
      - id: reserved
        type: b3
      - id: has_initial_presentation_delay
        type: b1
      - id: initial_presentation_delay_minus_1
        type: b4
      - id: config_obus
        size-eos: true
  bit_rates:
    seq:
      - id: buffer_size
        type: u4
      - id: max_bit_rate
        type: u4
      - id: average_bit_rate
        type: u4
  pixel_aspect:
    seq:
      - id: horizontal_spacing
        type: u4
      - id: vertical_spacing
        type: u4
  clean_aperture:
    seq:
      - id: width
        type: fraction
      - id: height
        type: fraction
      - id: horizontal_offset
        type: fraction
      - id: vertical_offset
        type: fraction
  fraction:
    seq:
      - id: numerator
        type: s4
      - id: denominator
        type: u4
  colour:
    seq:
      - id: kind
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: body
        size-eos: true
        type:
          switch-on: kind
          cases:
            '"nclx"': colour_codes
            '"nclc"': colour_codes
        doc: A profile of ICC for the other kinds, prof and rICC.
  colour_codes:
    doc: The numbers of ITU-T H.273.
    seq:
      - id: primaries
        type: u2
      - id: transfer_characteristics
        type: u2
      - id: matrix_coefficients
        type: u2
      - id: is_full_range
        type: b1
        if: _parent.kind == "nclx"
      - id: reserved
        type: b7
        if: _parent.kind == "nclx"
  item_id:
    params:
      - id: is_long
        type: bool
    seq:
      - id: value
        type:
          switch-on: is_long
          cases:
            false: u2
            true: u4
  primary_item:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: item_id
        type: item_id(version != 0)
  item_infos:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_entries
        type: item_id(version != 0)
      - id: entries
        type: box
        repeat: expr
        repeat-expr: num_entries.value
  item_info:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
        doc: 1 for an item that is not to be shown.
      - id: item_id
        type: item_id(version == 3)
      - id: item_protection_index
        type: u2
      - id: item_type
        type: str
        size: 4
        encoding: ISO-8859-1
        if: version >= 2
      - id: item_name
        type: strz
        encoding: UTF-8
      - id: content_type
        type: strz
        encoding: UTF-8
        if: not _io.eof
        doc: Of an item of type uri, the URI that says what it is.
      - id: content_encoding
        type: strz
        encoding: UTF-8
        if: not _io.eof
  item_references:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: references
        type: item_reference
        repeat: eos
  item_reference:
    seq:
      - id: len
        type: u4
      - id: type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: from
        type: item_id(_parent.version != 0)
      - id: num_references
        type: u2
      - id: to
        type: item_id(_parent.version != 0)
        repeat: expr
        repeat-expr: num_references
  item_locations:
    seq:
      - id: version
        type: u1
        valid:
          max: 2
      - id: flags
        type: b24
      - id: len_offset
        type: b4
      - id: len_length
        type: b4
      - id: len_base_offset
        type: b4
      - id: len_index
        type: b4
      - id: num_items
        type: item_id(version == 2)
      - id: items
        type: item_location
        repeat: expr
        repeat-expr: num_items.value
  item_location:
    seq:
      - id: item_id
        type: item_id(_parent.version == 2)
      - id: reserved
        type: b12
        if: _parent.version != 0
      - id: construction_method
        type: b4
        if: _parent.version != 0
        doc: 0 for bytes of the file, 1 for those of the idat box, 2 for those of another item.
      - id: data_reference_index
        type: u2
      - id: base_offset
        type: number(_parent.len_base_offset)
      - id: num_extents
        type: u2
      - id: extents
        type: item_extent
        repeat: expr
        repeat-expr: num_extents
  item_extent:
    seq:
      - id: index
        type: number(_parent._parent.len_index)
        if: _parent._parent.version != 0
      - id: offset
        type: number(_parent._parent.len_offset)
      - id: length
        type: number(_parent._parent.len_length)
    instances:
      start:
        io: _root._io
        pos: _parent.base_offset.value + offset.value
        size: 0
        if: '_parent._parent.version == 0 or _parent.construction_method == 0'
  number:
    doc: Of no byte, of four or of eight.
    params:
      - id: len
        type: u1
    seq:
      - id: given
        type:
          switch-on: len
          cases:
            4: u4
            8: u8
    instances:
      value:
        value: 'len != 0 ? given : 0'
  item_properties:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
        doc: 1 for indices of fifteen bits.
      - id: num_entries
        type: u4
      - id: entries
        type: item_property_list
        repeat: expr
        repeat-expr: num_entries
  item_property_list:
    seq:
      - id: item_id
        type: item_id(_parent.version != 0)
      - id: num_associations
        type: u1
      - id: associations
        type: item_property(_parent.flags & 1 != 0)
        repeat: expr
        repeat-expr: num_associations
  item_property:
    params:
      - id: is_long
        type: bool
    seq:
      - id: is_essential
        type: b1
      - id: high
        type: b7
      - id: low
        type: u1
        if: is_long
    instances:
      index:
        value: 'is_long ? high << 8 | low : high'
        doc: Of a box of ipco, from 1. 0 for none.
  image_size:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: width
        type: u4
      - id: height
        type: u4
  pixel_info:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_channels
        type: u1
      - id: bits_per_channel
        type: u1
        repeat: expr
        repeat-expr: num_channels
  rotation:
    seq:
      - id: reserved
        type: b6
      - id: angle
        type: b2
        doc: In quarters of a turn, anticlockwise.
  mirror:
    seq:
      - id: reserved
        type: b7
      - id: axis
        type: b1
  auxiliary_type:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: type
        type: strz
        encoding: UTF-8
      - id: subtype
        size-eos: true
  metadata_keys:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: num_keys
        type: u4
      - id: keys
        type: metadata_key
        repeat: expr
        repeat-expr: num_keys
  metadata_key:
    seq:
      - id: len
        type: u4
      - id: namespace
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: value
        type: str
        size: len - 8
        encoding: UTF-8
  metadata_items:
    doc-ref: https://developer.apple.com/documentation/quicktime-file-format/metadata_item_list_atom
    seq:
      - id: items
        type: metadata_item
        repeat: eos
  metadata_item:
    seq:
      - id: len
        type: u4
      - id: type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: boxes
        size: len - 8
        type: metadata_boxes
  metadata_boxes:
    seq:
      - id: boxes
        type: metadata_box
        repeat: eos
  metadata_box:
    seq:
      - id: len
        type: u4
      - id: type
        type: str
        size: 4
        encoding: ISO-8859-1
      - id: body
        size: len - 8
        type:
          switch-on: type
          cases:
            '"data"': metadata_value
            '"mean"': metadata_name
            '"name"': metadata_name
  metadata_name:
    seq:
      - id: version
        type: u1
      - id: flags
        type: b24
      - id: value
        type: str
        size-eos: true
        encoding: UTF-8
  metadata_value:
    seq:
      - id: type
        type: u4
        doc: 1 for UTF-8, 13 for JPEG, 14 for PNG, 21 for a whole number.
      - id: locale
        type: u4
      - id: value
        size-eos: true
        type:
          switch-on: type
          cases:
            1: text
  text:
    seq:
      - id: text
        type: str
        size-eos: true
        encoding: UTF-8
enums:
  descriptor_tag:
    3: elementary_stream
    4: decoder_config
    5: decoder_specific_info
    6: sync_layer_config
