meta:
  id: git_index
  title: Git index
  license: MIT
  endian: be
doc: |
  Of a repository whose objects are named by SHA-1: nothing in the file says
  so. Bitmaps are left as bytes, and so is the cache of what is not tracked.
doc-ref: https://git-scm.com/docs/index-format
seq:
  - id: magic
    contents: [68, 73, 82, 67]
  - id: version
    type: u4
    valid:
      any-of: [2, 3, 4]
  - id: num_entries
    type: u4
  - id: entries
    type: entry
    repeat: expr
    repeat-expr: num_entries
  - id: extensions
    type: extensions
    size: _io.size - _io.pos - 20
  - id: checksum
    size: 20
    doc: Zeros when it is left out, which index.skipHash asks for.
    -relation: {checksum: sha1, first: magic, last: extensions, if: 'checksum != [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]'}
types:
  entry:
    seq:
      - id: changed
        type: time
        doc: What the system says of the file, down to its size.
      - id: modified
        type: time
      - id: device
        type: u4
      - id: inode
        type: u4
      - id: reserved
        type: b16
        valid: 0
      - id: type
        type: b4
        enum: object_type
      - id: reserved_2
        type: b3
        valid: 0
      - id: permissions
        type: b9
      - id: user
        type: u4
      - id: group
        type: u4
      - id: file_size
        type: u4
      - id: object
        size: 20
      - id: is_assumed_valid
        type: b1
      - id: is_extended
        type: b1
      - id: stage
        type: b2
      - id: len_name
        type: b12
        valid:
          max: 4094
        doc: Of the whole name. One of 4095 bytes or more is not read here.
      - id: more_flags
        type: more_flags
        if: is_extended
      - id: num_removed
        type: removed
        if: _root.version == 4
        doc: How many bytes of the name before go from its end.
      - id: name
        type: str
        size: len_name
        encoding: UTF-8
        if: _root.version != 4
      - id: padding
        size: '8 - ((is_extended ? 64 : 62) + len_name) % 8'
        if: _root.version != 4
      - id: end_of_name
        type: strz
        encoding: UTF-8
        if: _root.version == 4
        doc: What comes in their place.
  time:
    seq:
      - id: seconds
        type: u4
      - id: nanoseconds
        type: u4
  more_flags:
    seq:
      - id: reserved
        type: b1
      - id: skips_worktree
        type: b1
      - id: is_to_be_added
        type: b1
      - id: reserved_2
        type: b13
  removed:
    doc: |
      Groups of seven bits, the highest first. One is added to what comes
      before each group but the first.
    seq:
      - id: groups
        type: 'group(_index != 0 ? groups[_index - 1].so_far + 1 : 0)'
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
  extensions:
    seq:
      - id: extensions
        type: extension
        repeat: eos
  extension:
    seq:
      - id: signature
        type: str
        size: 4
        encoding: ASCII
        doc: One that starts with a capital may be passed over.
      - id: len_body
        type: u4
      - id: body
        size: len_body
        type:
          switch-on: signature
          cases:
            '"TREE"': cached_trees
            '"REUC"': resolved_conflicts
            '"link"': shared_index
            '"FSMN"': file_monitor
            '"EOIE"': end_of_entries
            '"IEOT"': entry_offsets
  cached_trees:
    seq:
      - id: trees
        type: cached_tree
        repeat: eos
  cached_tree:
    seq:
      - id: name
        type: strz
        encoding: UTF-8
        doc: In the tree above, whose name is empty for the first.
      - id: num_entries
        type: str
        terminator: 0x20
        encoding: ASCII
        doc: In decimal, of the index that the tree holds. Below zero for a tree that is no longer valid.
      - id: num_subtrees
        type: str
        terminator: 0x0a
        encoding: ASCII
      - id: object
        size: 20
        if: num_entries.to_i >= 0
  resolved_conflicts:
    seq:
      - id: conflicts
        type: resolved_conflict
        repeat: eos
  resolved_conflict:
    seq:
      - id: name
        type: strz
        encoding: UTF-8
      - id: modes
        type: strz
        encoding: ASCII
        repeat: expr
        repeat-expr: 3
        doc: In octal, 0 for a stage that is not there.
      - id: base_object
        size: 20
        if: modes[0] != "0"
      - id: our_object
        size: 20
        if: modes[1] != "0"
      - id: their_object
        size: 20
        if: modes[2] != "0"
  shared_index:
    seq:
      - id: checksum
        size: 20
        doc: Of the index that this one changes.
      - id: bitmaps
        size-eos: true
        doc: The entries of it that go, and those that are replaced.
  file_monitor:
    seq:
      - id: version
        type: u4
        valid:
          any-of: [1, 2]
      - id: time
        type: u8
        if: version == 1
      - id: token
        type: strz
        encoding: UTF-8
        if: version == 2
      - id: len_bitmap
        type: u4
      - id: bitmap
        size: len_bitmap
  end_of_entries:
    seq:
      - id: ofs_extensions
        type: u4
        -relation: {offset: _root.extensions}
      - id: checksum
        size: 20
        doc: The SHA-1 of the signatures and sizes of the extensions before.
  entry_offsets:
    seq:
      - id: version
        type: u4
        valid: 1
      - id: blocks
        type: entry_block
        repeat: eos
  entry_block:
    seq:
      - id: ofs_entries
        type: u4
      - id: num_entries
        type: u4
    instances:
      start:
        io: _root._io
        pos: ofs_entries
        size: 0
enums:
  object_type:
    4: directory
    8: file
    10: symbolic_link
    14: git_link
