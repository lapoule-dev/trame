meta:
  id: ebml
  title: EBML (Matroska, WebM)
  license: MIT
  endian: be
doc: |
  Every element, one within the other, with the names of Matroska. An element
  of unknown size, as a program that streams writes, is only its head here:
  what it holds comes after it, in the same list. The frames of a block are
  left as bytes, with the sizes of the frames where several share a block.
doc-ref: https://www.rfc-editor.org/rfc/rfc8794
seq:
  - id: magic
    contents: [26, 69, 223, 163]
  - id: len_header
    type: vint
  - id: header
    type: elements
    size: len_header.value
  - id: body
    type: element
    repeat: eos
types:
  vint:
    doc: As many bits as it takes bytes, the last one set, then the number.
    seq:
      - id: width
        type: b1
        repeat: until
        repeat-until: _
      - id: value
        type:
          switch-on: width.size
          cases:
            1: b7
            2: b14
            3: b21
            4: b28
            5: b35
            6: b42
            7: b49
            8: b56
  elements:
    seq:
      - id: crc32
        type: crc32
        if: first_byte == 0xbf
      - id: elements
        type: element
        repeat: eos
    instances:
      first_byte:
        pos: 0
        type: u1
        if: _io.size != 0
  crc32:
    seq:
      - id: id
        contents: [0xbf]
      - id: len
        type: vint
      - id: value
        type: u4le
        -relation: {checksum: crc32, field: _parent.elements}
  element:
    doc-ref: https://www.rfc-editor.org/rfc/rfc9559
    seq:
      - id: id
        type: vint
      - id: len
        type: vint
      - id: body
        size: len.value
        if: not is_len_unknown
        type:
          switch-on: kind
          cases:
            kind::ebml_version: unsigned
            kind::ebml_read_version: unsigned
            kind::ebml_max_id_length: unsigned
            kind::ebml_max_size_length: unsigned
            kind::doc_type: text
            kind::doc_type_version: unsigned
            kind::doc_type_read_version: unsigned
            kind::doc_type_extension: elements
            kind::doc_type_extension_name: text
            kind::doc_type_extension_version: unsigned
            kind::segment: elements
            kind::seek_head: elements
            kind::seek: elements
            kind::seek_id: vint
            kind::seek_position: position
            kind::info: elements
            kind::segment_filename: text
            kind::prev_filename: text
            kind::next_filename: text
            kind::chapter_translate: elements
            kind::chapter_translate_codec: unsigned
            kind::chapter_translate_edition_uid: unsigned
            kind::timestamp_scale: unsigned
            kind::duration: real
            kind::date_utc: date
            kind::title: text
            kind::muxing_app: text
            kind::writing_app: text
            kind::cluster: elements
            kind::timestamp: unsigned
            kind::position: unsigned
            kind::prev_size: unsigned
            kind::simple_block: simple_block
            kind::block_group: elements
            kind::block: block
            kind::block_additions: elements
            kind::block_more: elements
            kind::block_add_id: unsigned
            kind::block_duration: unsigned
            kind::reference_priority: unsigned
            kind::reference_block: signed
            kind::discard_padding: signed
            kind::tracks: elements
            kind::track_entry: elements
            kind::track_number: unsigned
            kind::track_uid: unsigned
            kind::track_type: unsigned
            kind::flag_enabled: unsigned
            kind::flag_default: unsigned
            kind::flag_forced: unsigned
            kind::flag_hearing_impaired: unsigned
            kind::flag_visual_impaired: unsigned
            kind::flag_text_descriptions: unsigned
            kind::flag_original: unsigned
            kind::flag_commentary: unsigned
            kind::flag_lacing: unsigned
            kind::default_duration: unsigned
            kind::default_decoded_field_duration: unsigned
            kind::track_timestamp_scale: real
            kind::max_block_addition_id: unsigned
            kind::block_addition_mapping: elements
            kind::block_add_id_value: unsigned
            kind::block_add_id_name: text
            kind::block_add_id_type: unsigned
            kind::name: text
            kind::language: text
            kind::language_bcp47: text
            kind::codec_id: text
            kind::codec_name: text
            kind::attachment_link: unsigned
            kind::codec_delay: unsigned
            kind::seek_pre_roll: unsigned
            kind::track_translate: elements
            kind::track_translate_codec: unsigned
            kind::track_translate_edition_uid: unsigned
            kind::video: elements
            kind::flag_interlaced: unsigned
            kind::field_order: unsigned
            kind::stereo_mode: unsigned
            kind::alpha_mode: unsigned
            kind::old_stereo_mode: unsigned
            kind::pixel_width: unsigned
            kind::pixel_height: unsigned
            kind::pixel_crop_bottom: unsigned
            kind::pixel_crop_top: unsigned
            kind::pixel_crop_left: unsigned
            kind::pixel_crop_right: unsigned
            kind::display_width: unsigned
            kind::display_height: unsigned
            kind::display_unit: unsigned
            kind::colour: elements
            kind::matrix_coefficients: unsigned
            kind::bits_per_channel: unsigned
            kind::chroma_subsampling_horz: unsigned
            kind::chroma_subsampling_vert: unsigned
            kind::cb_subsampling_horz: unsigned
            kind::cb_subsampling_vert: unsigned
            kind::chroma_siting_horz: unsigned
            kind::chroma_siting_vert: unsigned
            kind::transfer_characteristics: unsigned
            kind::primaries: unsigned
            kind::max_cll: unsigned
            kind::max_fall: unsigned
            kind::mastering_metadata: elements
            kind::primary_r_chromaticity_x: real
            kind::primary_r_chromaticity_y: real
            kind::primary_g_chromaticity_x: real
            kind::primary_g_chromaticity_y: real
            kind::primary_b_chromaticity_x: real
            kind::primary_b_chromaticity_y: real
            kind::white_point_chromaticity_x: real
            kind::white_point_chromaticity_y: real
            kind::luminance_max: real
            kind::luminance_min: real
            kind::projection: elements
            kind::projection_type: unsigned
            kind::projection_pose_yaw: real
            kind::projection_pose_pitch: real
            kind::projection_pose_roll: real
            kind::audio: elements
            kind::sampling_frequency: real
            kind::output_sampling_frequency: real
            kind::channels: unsigned
            kind::bit_depth: unsigned
            kind::track_operation: elements
            kind::track_combine_planes: elements
            kind::track_plane: elements
            kind::track_plane_uid: unsigned
            kind::track_plane_type: unsigned
            kind::track_join_blocks: elements
            kind::track_join_uid: unsigned
            kind::content_encodings: elements
            kind::content_encoding: elements
            kind::content_encoding_order: unsigned
            kind::content_encoding_scope: unsigned
            kind::content_encoding_type: unsigned
            kind::content_compression: elements
            kind::content_comp_algo: unsigned
            kind::content_encryption: elements
            kind::content_enc_algo: unsigned
            kind::content_enc_aes_settings: elements
            kind::aes_settings_cipher_mode: unsigned
            kind::cues: elements
            kind::cue_point: elements
            kind::cue_time: unsigned
            kind::cue_track_positions: elements
            kind::cue_track: unsigned
            kind::cue_cluster_position: position
            kind::cue_relative_position: unsigned
            kind::cue_duration: unsigned
            kind::cue_block_number: unsigned
            kind::cue_codec_state: unsigned
            kind::cue_reference: elements
            kind::cue_ref_time: unsigned
            kind::attachments: elements
            kind::attached_file: elements
            kind::file_description: text
            kind::file_name: text
            kind::file_media_type: text
            kind::file_uid: unsigned
            kind::chapters: elements
            kind::edition_entry: elements
            kind::edition_uid: unsigned
            kind::edition_flag_default: unsigned
            kind::edition_flag_ordered: unsigned
            kind::chapter_atom: elements
            kind::chapter_uid: unsigned
            kind::chapter_string_uid: text
            kind::chapter_time_start: unsigned
            kind::chapter_time_end: unsigned
            kind::chapter_flag_hidden: unsigned
            kind::chapter_segment_edition_uid: unsigned
            kind::chapter_physical_equiv: unsigned
            kind::chapter_display: elements
            kind::chap_string: text
            kind::chap_language: text
            kind::chap_language_bcp47: text
            kind::chap_country: text
            kind::chap_process: elements
            kind::chap_process_codec_id: unsigned
            kind::chap_process_command: elements
            kind::chap_process_time: unsigned
            kind::tags: elements
            kind::tag: elements
            kind::targets: elements
            kind::target_type_value: unsigned
            kind::target_type: text
            kind::tag_track_uid: unsigned
            kind::tag_edition_uid: unsigned
            kind::tag_chapter_uid: unsigned
            kind::tag_attachment_uid: unsigned
            kind::simple_tag: elements
            kind::tag_name: text
            kind::tag_language: text
            kind::tag_language_bcp47: text
            kind::tag_default: unsigned
            kind::tag_string: text
            kind::range: unsigned
    instances:
      kind:
        value: id.value + (1 << 7 * id.width.size)
        enum: kind
      is_len_unknown:
        value: len.value == (1 << 7 * len.width.size) - 1
  unsigned:
    seq:
      - id: value
        type:
          switch-on: _io.size
          cases:
            1: b8
            2: b16
            3: b24
            4: b32
            5: b40
            6: b48
            7: b56
            8: b64
        doc: 0 when it takes no byte.
  position:
    doc: |
      From the start of what the segment holds. It does not follow a change
      in a segment of unknown size.
    seq:
      - id: value
        type: unsigned
    instances:
      target:
        io: _root.body[0].body.as<elements>._io
        pos: value.value
        size: 0
        if: not _root.body[0].is_len_unknown
  signed:
    seq:
      - id: raw
        type:
          switch-on: _io.size
          cases:
            1: b8
            2: b16
            3: b24
            4: b32
            5: b40
            6: b48
            7: b56
            8: b64
        if: _io.size != 0
    instances:
      value:
        value: '_io.size == 0 ? 0 : raw - (raw >> 8 * _io.size - 1 << 8 * _io.size)'
  real:
    seq:
      - id: value
        type:
          switch-on: _io.size
          cases:
            4: f4
            8: f8
        doc: 0 when it takes no byte.
  date:
    seq:
      - id: value
        type: s8
        doc: In nanoseconds, from the start of 2001.
  text:
    seq:
      - id: value
        type: str
        size-eos: true
        encoding: UTF-8
  block:
    seq:
      - id: track
        type: vint
      - id: time
        type: s2
        doc: From that of the cluster.
      - id: reserved
        type: b4
      - id: is_invisible
        type: b1
      - id: lacing
        type: b2
        enum: lacing
      - id: unused
        type: b1
      - id: num_frames_less_1
        type: u1
        if: lacing != lacing::none
      - id: frames
        size-eos: true
  simple_block:
    seq:
      - id: track
        type: vint
      - id: time
        type: s2
        doc: From that of the cluster.
      - id: is_key
        type: b1
      - id: reserved
        type: b3
      - id: is_invisible
        type: b1
      - id: lacing
        type: b2
        enum: lacing
      - id: is_discardable
        type: b1
      - id: num_frames_less_1
        type: u1
        if: lacing != lacing::none
      - id: frames
        size-eos: true
enums:
  lacing:
    0: none
    1: xiph
    2: fixed_size
    3: ebml
  kind:
    0x4286: ebml_version
    0x42f7: ebml_read_version
    0x42f2: ebml_max_id_length
    0x42f3: ebml_max_size_length
    0x4282: doc_type
    0x4287: doc_type_version
    0x4285: doc_type_read_version
    0x4281: doc_type_extension
    0x4283: doc_type_extension_name
    0x4284: doc_type_extension_version
    0xec: void
    0x18538067: segment
    0x114d9b74: seek_head
    0x4dbb: seek
    0x53ab: seek_id
    0x53ac: seek_position
    0x1549a966: info
    0x73a4: segment_uuid
    0x7384: segment_filename
    0x3cb923: prev_uuid
    0x3c83ab: prev_filename
    0x3eb923: next_uuid
    0x3e83bb: next_filename
    0x4444: segment_family
    0x6924: chapter_translate
    0x69a5: chapter_translate_id
    0x69bf: chapter_translate_codec
    0x69fc: chapter_translate_edition_uid
    0x2ad7b1: timestamp_scale
    0x4489: duration
    0x4461: date_utc
    0x7ba9: title
    0x4d80: muxing_app
    0x5741: writing_app
    0x1f43b675: cluster
    0xe7: timestamp
    0xa7: position
    0xab: prev_size
    0xa3: simple_block
    0xa0: block_group
    0xa1: block
    0x75a1: block_additions
    0xa6: block_more
    0xa5: block_additional
    0xee: block_add_id
    0x9b: block_duration
    0xfa: reference_priority
    0xfb: reference_block
    0xa4: codec_state
    0x75a2: discard_padding
    0x1654ae6b: tracks
    0xae: track_entry
    0xd7: track_number
    0x73c5: track_uid
    0x83: track_type
    0xb9: flag_enabled
    0x88: flag_default
    0x55aa: flag_forced
    0x55ab: flag_hearing_impaired
    0x55ac: flag_visual_impaired
    0x55ad: flag_text_descriptions
    0x55ae: flag_original
    0x55af: flag_commentary
    0x9c: flag_lacing
    0x23e383: default_duration
    0x234e7a: default_decoded_field_duration
    0x23314f: track_timestamp_scale
    0x55ee: max_block_addition_id
    0x41e4: block_addition_mapping
    0x41f0: block_add_id_value
    0x41a4: block_add_id_name
    0x41e7: block_add_id_type
    0x41ed: block_add_id_extra_data
    0x536e: name
    0x22b59c: language
    0x22b59d: language_bcp47
    0x86: codec_id
    0x63a2: codec_private
    0x258688: codec_name
    0x7446: attachment_link
    0x56aa: codec_delay
    0x56bb: seek_pre_roll
    0x6624: track_translate
    0x66a5: track_translate_track_id
    0x66bf: track_translate_codec
    0x66fc: track_translate_edition_uid
    0xe0: video
    0x9a: flag_interlaced
    0x9d: field_order
    0x53b8: stereo_mode
    0x53c0: alpha_mode
    0x53b9: old_stereo_mode
    0xb0: pixel_width
    0xba: pixel_height
    0x54aa: pixel_crop_bottom
    0x54bb: pixel_crop_top
    0x54cc: pixel_crop_left
    0x54dd: pixel_crop_right
    0x54b0: display_width
    0x54ba: display_height
    0x54b2: display_unit
    0x2eb524: uncompressed_four_cc
    0x55b0: colour
    0x55b1: matrix_coefficients
    0x55b2: bits_per_channel
    0x55b3: chroma_subsampling_horz
    0x55b4: chroma_subsampling_vert
    0x55b5: cb_subsampling_horz
    0x55b6: cb_subsampling_vert
    0x55b7: chroma_siting_horz
    0x55b8: chroma_siting_vert
    0x55ba: transfer_characteristics
    0x55bb: primaries
    0x55bc: max_cll
    0x55bd: max_fall
    0x55d0: mastering_metadata
    0x55d1: primary_r_chromaticity_x
    0x55d2: primary_r_chromaticity_y
    0x55d3: primary_g_chromaticity_x
    0x55d4: primary_g_chromaticity_y
    0x55d5: primary_b_chromaticity_x
    0x55d6: primary_b_chromaticity_y
    0x55d7: white_point_chromaticity_x
    0x55d8: white_point_chromaticity_y
    0x55d9: luminance_max
    0x55da: luminance_min
    0x7670: projection
    0x7671: projection_type
    0x7672: projection_private
    0x7673: projection_pose_yaw
    0x7674: projection_pose_pitch
    0x7675: projection_pose_roll
    0xe1: audio
    0xb5: sampling_frequency
    0x78b5: output_sampling_frequency
    0x9f: channels
    0x6264: bit_depth
    0xe2: track_operation
    0xe3: track_combine_planes
    0xe4: track_plane
    0xe5: track_plane_uid
    0xe6: track_plane_type
    0xe9: track_join_blocks
    0xed: track_join_uid
    0x6d80: content_encodings
    0x6240: content_encoding
    0x5031: content_encoding_order
    0x5032: content_encoding_scope
    0x5033: content_encoding_type
    0x5034: content_compression
    0x4254: content_comp_algo
    0x4255: content_comp_settings
    0x5035: content_encryption
    0x47e1: content_enc_algo
    0x47e2: content_enc_key_id
    0x47e7: content_enc_aes_settings
    0x47e8: aes_settings_cipher_mode
    0x1c53bb6b: cues
    0xbb: cue_point
    0xb3: cue_time
    0xb7: cue_track_positions
    0xf7: cue_track
    0xf1: cue_cluster_position
    0xf0: cue_relative_position
    0xb2: cue_duration
    0x5378: cue_block_number
    0xea: cue_codec_state
    0xdb: cue_reference
    0x96: cue_ref_time
    0x1941a469: attachments
    0x61a7: attached_file
    0x467e: file_description
    0x466e: file_name
    0x4660: file_media_type
    0x465c: file_data
    0x46ae: file_uid
    0x1043a770: chapters
    0x45b9: edition_entry
    0x45bc: edition_uid
    0x45db: edition_flag_default
    0x45dd: edition_flag_ordered
    0xb6: chapter_atom
    0x73c4: chapter_uid
    0x5654: chapter_string_uid
    0x91: chapter_time_start
    0x92: chapter_time_end
    0x98: chapter_flag_hidden
    0x6e67: chapter_segment_uuid
    0x6ebc: chapter_segment_edition_uid
    0x63c3: chapter_physical_equiv
    0x80: chapter_display
    0x85: chap_string
    0x437c: chap_language
    0x437d: chap_language_bcp47
    0x437e: chap_country
    0x6944: chap_process
    0x6955: chap_process_codec_id
    0x450d: chap_process_private
    0x6911: chap_process_command
    0x6922: chap_process_time
    0x6933: chap_process_data
    0x1254c367: tags
    0x7373: tag
    0x63c0: targets
    0x68ca: target_type_value
    0x63ca: target_type
    0x63c5: tag_track_uid
    0x63c9: tag_edition_uid
    0x63c4: tag_chapter_uid
    0x63c6: tag_attachment_uid
    0x67c8: simple_tag
    0x45a3: tag_name
    0x447a: tag_language
    0x447b: tag_language_bcp47
    0x4484: tag_default
    0x4487: tag_string
    0x4485: tag_binary
    0x55b9: range
