meta:
  id: woff2
  title: WOFF2 font
  license: MIT
  endian: be
doc: |
  The directory of the tables, that of the fonts of a collection, and the
  blocks. The tables are all in one block, compressed by Brotli, and are left
  as bytes.
doc-ref: https://www.w3.org/TR/WOFF2/
seq:
  - id: magic
    contents: [119, 79, 70, 50]
  - id: flavor
    size: 4
    doc: How the font starts, ttcf for a collection.
  - id: length
    type: u4
    -relation: {len: _io}
  - id: num_tables
    type: u2
  - id: reserved
    type: u2
  - id: total_sfnt_size
    type: u4
    doc: Of the font once it is decoded, for reference only.
  - id: total_compressed_size
    type: u4
  - id: major_version
    type: u2
  - id: minor_version
    type: u2
  - id: ofs_metadata
    type: u4
  - id: len_metadata
    type: u4
  - id: len_metadata_uncompressed
    type: u4
  - id: ofs_private_data
    type: u4
  - id: len_private_data
    type: u4
  - id: tables
    type: table
    repeat: expr
    repeat-expr: num_tables
  - id: collection
    type: collection
    if: flavor == [0x74, 0x74, 0x63, 0x66]
  - id: data
    size: total_compressed_size
  - id: padding
    size: -_io.pos % 4
    if: ofs_metadata != 0 or ofs_private_data != 0
  - id: metadata
    size: len_metadata
    doc: XML, compressed by Brotli.
  - id: padding_2
    size: -_io.pos % 4
    if: ofs_metadata != 0 and ofs_private_data != 0
  - id: private_data
    size: len_private_data
  - id: rest
    size-eos: true
instances:
  start_of_metadata:
    pos: ofs_metadata
    size: 0
    if: ofs_metadata != 0
  start_of_private_data:
    pos: ofs_private_data
    size: 0
    if: ofs_private_data != 0
types:
  table:
    seq:
      - id: transformation
        type: b2
        doc: 3 is for none in glyf and loca, 0 in the other tables.
      - id: known_tag
        type: b6
        enum: known_tag
      - id: tag
        type: str
        size: 4
        encoding: ASCII
        if: known_tag == known_tag::other
      - id: length
        type: base_128
        doc: Of the table of the font, before it is transformed.
      - id: len_transformed
        type: base_128
        if: is_transformed
    instances:
      is_transformed:
        value: 'known_tag == known_tag::glyf or known_tag == known_tag::loca ? transformation != 3 : transformation != 0'
  collection:
    seq:
      - id: version
        type: u4
      - id: num_fonts
        type: number
      - id: fonts
        type: font
        repeat: expr
        repeat-expr: num_fonts.value
  font:
    seq:
      - id: num_tables
        type: number
      - id: flavor
        size: 4
      - id: tables
        type: number
        repeat: expr
        repeat-expr: num_tables.value
        doc: Which tables of the directory, from 0.
  base_128:
    doc: A number in groups of seven bits, the highest first.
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
        type: u4
    seq:
      - id: goes_on
        type: b1
        valid:
          expr: not _ or index < 4
      - id: bits
        type: b7
    instances:
      so_far:
        value: before << 7 | bits
  number:
    doc: In one byte below 253, or in the one or two that come after it.
    seq:
      - id: code
        type: u1
      - id: more
        type:
          switch-on: code
          cases:
            253: u2
            254: u1
            255: u1
    instances:
      value:
        value: 'code == 253 ? more : code == 254 ? more + 506 : code == 255 ? more + 253 : code'
enums:
  known_tag:
    0: cmap
    1: head
    2: hhea
    3: hmtx
    4: maxp
    5: name
    6: os_2
    7: post
    8: cvt
    9: fpgm
    10: glyf
    11: loca
    12: prep
    13: cff
    14: vorg
    15: ebdt
    16: eblc
    17: gasp
    18: hdmx
    19: kern
    20: ltsh
    21: pclt
    22: vdmx
    23: vhea
    24: vmtx
    25: base
    26: gdef
    27: gpos
    28: gsub
    29: ebsc
    30: jstf
    31: math
    32: cbdt
    33: cblc
    34: colr
    35: cpal
    36: svg
    37: sbix
    38: acnt
    39: avar
    40: bdat
    41: bloc
    42: bsln
    43: cvar
    44: fdsc
    45: feat
    46: fmtx
    47: fvar
    48: gvar
    49: hsty
    50: just
    51: lcar
    52: mort
    53: morx
    54: opbd
    55: prop
    56: trak
    57: zapf
    58: silf
    59: glat
    60: gloc
    61: feat_of_graphite
    62: sill
    63: other
