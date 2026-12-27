meta:
  id: flac
  title: FLAC
  license: MIT
  endian: be
doc: |
  Every block of metadata. The frames are left as bytes: they say no length,
  and only decoding one tells where the next starts.
doc-ref: https://www.rfc-editor.org/rfc/rfc9639
seq:
  - id: magic
    contents: [102, 76, 97, 67]
  - id: blocks
    type: block
    repeat: until
    repeat-until: _.is_last
  - id: frames
    size-eos: true
types:
  block:
    seq:
      - id: is_last
        type: b1
      - id: type
        type: b7
        enum: block_type
      - id: len
        type: b24
      - id: body
        size: len
        type:
          switch-on: type
          cases:
            block_type::stream_info: stream_info
            block_type::application: application
            block_type::seek_table: seek_table
            block_type::vorbis_comment: vorbis_comment
            block_type::cue_sheet: cue_sheet
            block_type::picture: picture
  stream_info:
    doc: Sizes of 0 for a frame, and a sum or a number of samples of 0, are not known.
    seq:
      - id: min_block_size
        type: u2
        valid:
          min: 16
      - id: max_block_size
        type: u2
        valid:
          min: min_block_size
      - id: min_frame_size
        type: b24
      - id: max_frame_size
        type: b24
      - id: sample_rate
        type: b20
      - id: num_channels_minus_1
        type: b3
      - id: bits_per_sample_minus_1
        type: b5
        valid:
          min: 3
      - id: num_samples
        type: b36
        doc: Of each channel.
      - id: md5
        size: 16
        doc: Of the samples, decoded.
        -relation: {checksum: unknown, field: _root.frames}
  application:
    seq:
      - id: id
        type: str
        size: 4
        encoding: ASCII
      - id: data
        size-eos: true
  seek_table:
    seq:
      - id: points
        type: seek_point
        repeat: eos
  seek_point:
    seq:
      - id: first_sample
        type: u8
        doc: The highest number there is, for a point that is not used yet.
      - id: ofs_frame
        type: u8
        doc: From the first frame.
      - id: num_samples
        type: u2
  vorbis_comment:
    meta:
      endian: le
    seq:
      - id: vendor
        type: comment
      - id: num_comments
        type: u4
      - id: comments
        type: comment
        repeat: expr
        repeat-expr: num_comments
  comment:
    meta:
      endian: le
    seq:
      - id: len
        type: u4
      - id: value
        type: str
        size: len
        encoding: UTF-8
  cue_sheet:
    seq:
      - id: catalog_number
        type: strz
        size: 128
        encoding: ASCII
      - id: num_lead_in_samples
        type: u8
      - id: is_compact_disc
        type: b1
      - id: reserved
        type: b7
      - id: reserved_too
        size: 258
      - id: num_tracks
        type: u1
      - id: tracks
        type: cue_track
        repeat: expr
        repeat-expr: num_tracks
  cue_track:
    seq:
      - id: first_sample
        type: u8
      - id: number
        type: u1
      - id: isrc
        type: strz
        size: 12
        encoding: ASCII
      - id: is_not_audio
        type: b1
      - id: has_pre_emphasis
        type: b1
      - id: reserved
        type: b6
      - id: reserved_too
        size: 13
      - id: num_indices
        type: u1
      - id: indices
        type: cue_index
        repeat: expr
        repeat-expr: num_indices
  cue_index:
    seq:
      - id: first_sample
        type: u8
        doc: From the first of the track.
      - id: number
        type: u1
      - id: reserved
        contents: [0, 0, 0]
  picture:
    seq:
      - id: kind
        type: u4
        enum: picture_kind
      - id: len_media_type
        type: u4
      - id: media_type
        type: str
        size: len_media_type
        encoding: ASCII
      - id: len_description
        type: u4
      - id: description
        type: str
        size: len_description
        encoding: UTF-8
      - id: width
        type: u4
      - id: height
        type: u4
      - id: color_depth
        type: u4
      - id: num_indexed_colors
        type: u4
      - id: len_data
        type: u4
      - id: data
        size: len_data
enums:
  block_type:
    0: stream_info
    1: padding
    2: application
    3: seek_table
    4: vorbis_comment
    5: cue_sheet
    6: picture
  picture_kind:
    0: other
    1: file_icon
    2: general_file_icon
    3: front_cover
    4: back_cover
    5: liner_notes_page
    6: media_label
    7: lead_artist
    8: artist
    9: conductor
    10: band
    11: composer
    12: lyricist
    13: recording_location
    14: during_recording
    15: during_performance
    16: screen_capture
    17: bright_colored_fish
    18: illustration
    19: band_logotype
    20: publisher_logotype
