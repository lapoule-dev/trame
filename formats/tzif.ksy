meta:
  id: tzif
  title: Time zone file (TZif)
  license: MIT
  endian: be
doc: |
  From version 2 on, the data comes twice: with times of 32 bits, for old
  programs, then with times of 64 bits.
doc-ref: https://www.rfc-editor.org/rfc/rfc9636
seq:
  - id: magic
    contents: [84, 90, 105, 102]
  - id: header
    type: header
  - id: data
    type: data(header, false)
  - id: second_magic
    contents: [84, 90, 105, 102]
    if: header.version != 0
  - id: second_header
    type: header
    if: header.version != 0
  - id: second_data
    type: data(second_header, true)
    if: header.version != 0
  - id: footer
    type: footer
    if: header.version != 0
types:
  header:
    seq:
      - id: version
        type: u1
        doc: 0 for version 1, and otherwise a digit in ASCII.
        valid:
          expr: _ == 0 or _ >= 0x32
      - id: reserved
        size: 15
      - id: num_ut_indicators
        type: u4
      - id: num_standard_indicators
        type: u4
      - id: num_leap_seconds
        type: u4
      - id: num_transitions
        type: u4
      - id: num_types
        type: u4
        valid:
          min: 1
      - id: len_designations
        type: u4
        valid:
          min: 1
  data:
    params:
      - id: header
        type: header
      - id: is_long
        type: bool
    seq:
      - id: transition_times
        type: time(is_long)
        repeat: expr
        repeat-expr: header.num_transitions
      - id: transition_types
        type: u1
        repeat: expr
        repeat-expr: header.num_transitions
        doc: The index of the type of local time that each transition starts.
      - id: types
        type: local_time_type
        repeat: expr
        repeat-expr: header.num_types
      - id: designations
        size: header.len_designations
        type: designations
      - id: leap_seconds
        type: leap_second(is_long)
        repeat: expr
        repeat-expr: header.num_leap_seconds
      - id: standard_indicators
        type: u1
        repeat: expr
        repeat-expr: header.num_standard_indicators
        doc: For each type, 1 when its transitions were given in standard time, 0 in wall time.
      - id: ut_indicators
        type: u1
        repeat: expr
        repeat-expr: header.num_ut_indicators
        doc: For each type, 1 when its transitions were given in UT, 0 in local time.
  time:
    doc: In seconds since 1970.
    params:
      - id: is_long
        type: bool
    seq:
      - id: value
        type:
          switch-on: is_long
          cases:
            false: s4
            true: s8
  local_time_type:
    seq:
      - id: ut_offset
        type: s4
        doc: In seconds, to add to UT.
      - id: is_daylight_saving
        type: u1
        valid:
          max: 1
      - id: ofs_designation
        type: u1
        doc: In designations.
  designations:
    seq:
      - id: names
        type: strz
        encoding: ASCII
        repeat: eos
  leap_second:
    params:
      - id: is_long
        type: bool
    seq:
      - id: time
        type: time(is_long)
      - id: correction
        type: s4
        doc: From that time on, all of them together.
  footer:
    seq:
      - id: start
        contents: "\n"
      - id: rule
        type: str
        terminator: 0x0a
        encoding: ASCII
        doc: What comes after the last transition, as the variable TZ says it.
