meta:
  id: wasm
  title: WebAssembly module
  license: MIT
  endian: le
doc: |
  Every section, with its types, imports, constants and names. The code of a
  function is left as bytes, and so is what a tool puts in a section of its
  own.
doc-ref: https://webassembly.github.io/spec/core/binary/modules.html
seq:
  - id: magic
    contents: [0, 97, 115, 109]
  - id: version
    contents: [1, 0, 0, 0]
  - id: sections
    type: section
    repeat: eos
types:
  section:
    seq:
      - id: id
        type: u1
        enum: section_id
      - id: len
        type: uint
      - id: body
        size: len.value
        type:
          switch-on: id
          cases:
            section_id::custom: custom
            section_id::type: type_section
            section_id::import: import_section
            section_id::function: indices
            section_id::table: table_section
            section_id::memory: memory_section
            section_id::global: global_section
            section_id::export: export_section
            section_id::start: uint
            section_id::element: element_section
            section_id::code: code_section
            section_id::data: data_section
            section_id::data_count: uint
            section_id::tag: tag_section
  custom:
    seq:
      - id: name
        type: name
      - id: body
        size-eos: true
        type:
          switch-on: name.value
          cases:
            '"name"': name_parts
  type_section:
    seq:
      - id: num_types
        type: uint
      - id: types
        type: defined_type
        repeat: expr
        repeat-expr: num_types.value
  defined_type:
    seq:
      - id: form
        type: u1
        enum: type_form
        valid:
          in-enum: true
      - id: body
        type:
          switch-on: form
          cases:
            type_form::rec: type_section
            type_form::sub_final: sub_type
            type_form::sub: sub_type
            type_form::array: field_type
            type_form::struct: struct_type
            type_form::func: func_type
  sub_type:
    seq:
      - id: supertypes
        type: indices
      - id: type
        type: defined_type
  field_type:
    seq:
      - id: type
        type: val_type
      - id: is_mutable
        type: u1
        valid:
          max: 1
  struct_type:
    seq:
      - id: num_fields
        type: uint
      - id: fields
        type: field_type
        repeat: expr
        repeat-expr: num_fields.value
  func_type:
    seq:
      - id: params
        type: val_types
      - id: results
        type: val_types
  val_types:
    seq:
      - id: num_types
        type: uint
      - id: types
        type: val_type
        repeat: expr
        repeat-expr: num_types.value
  val_type:
    seq:
      - id: kind
        type: u1
        enum: type_kind
        valid:
          in-enum: true
      - id: heap_type
        type: sint
        if: kind == type_kind::ref or kind == type_kind::ref_null
        doc: The index of a type, or a kind of type as a number below zero.
  import_section:
    seq:
      - id: num_imports
        type: uint
      - id: imports
        type: import
        repeat: expr
        repeat-expr: num_imports.value
  import:
    seq:
      - id: module
        type: name
      - id: name
        type: name
      - id: kind
        type: u1
        enum: extern_kind
        valid:
          in-enum: true
      - id: type
        type:
          switch-on: kind
          cases:
            extern_kind::func: uint
            extern_kind::table: table_type
            extern_kind::memory: limits
            extern_kind::global: field_type
            extern_kind::tag: tag
  indices:
    seq:
      - id: num_indices
        type: uint
      - id: indices
        type: uint
        repeat: expr
        repeat-expr: num_indices.value
  table_section:
    seq:
      - id: num_tables
        type: uint
      - id: tables
        type: table
        repeat: expr
        repeat-expr: num_tables.value
  table_type:
    seq:
      - id: element
        type: val_type
      - id: limits
        type: limits
  table:
    seq:
      - id: kind
        type: u1
        enum: type_kind
      - id: heap_type
        type: sint
        if: kind == type_kind::ref or kind == type_kind::ref_null
      - id: reserved
        contents: [0]
        if: kind == type_kind::with_init
      - id: element
        type: val_type
        if: kind == type_kind::with_init
      - id: limits
        type: limits
      - id: init
        type: constant
        if: kind == type_kind::with_init
  limits:
    seq:
      - id: reserved
        type: b5
        valid: 0
      - id: is_64
        type: b1
      - id: is_shared
        type: b1
      - id: has_max
        type: b1
      - id: min
        type: uint
      - id: max
        type: uint
        if: has_max
  memory_section:
    seq:
      - id: num_memories
        type: uint
      - id: memories
        type: limits
        repeat: expr
        repeat-expr: num_memories.value
  tag_section:
    seq:
      - id: num_tags
        type: uint
      - id: tags
        type: tag
        repeat: expr
        repeat-expr: num_tags.value
  tag:
    seq:
      - id: attribute
        contents: [0]
      - id: type_index
        type: uint
  global_section:
    seq:
      - id: num_globals
        type: uint
      - id: globals
        type: global
        repeat: expr
        repeat-expr: num_globals.value
  global:
    seq:
      - id: type
        type: field_type
      - id: init
        type: constant
  constant:
    doc: Instructions that give a constant, to the one that ends them.
    seq:
      - id: instructions
        type: instruction
        repeat: until
        repeat-until: _.opcode == opcode::end
  instruction:
    seq:
      - id: opcode
        type: u1
        enum: opcode
        valid:
          in-enum: true
      - id: operand
        type:
          switch-on: opcode
          cases:
            opcode::global_get: uint
            opcode::i32_const: sint
            opcode::i64_const: sint
            opcode::f32_const: f4
            opcode::f64_const: f8
            opcode::ref_null: sint
            opcode::ref_func: uint
            opcode::gc: gc_instruction
            opcode::vector: vector_instruction
  gc_instruction:
    seq:
      - id: code
        type: uint
        doc: |
          struct.new, struct.new_default, array.new, array.new_default,
          array.new_fixed, any.convert_extern, extern.convert_any, ref.i31
        valid:
          expr: '_.value <= 1 or (_.value >= 6 and _.value <= 8) or (_.value >= 26 and _.value <= 28)'
      - id: type_index
        type: uint
        if: code.value <= 8
      - id: num_elements
        type: uint
        if: code.value == 8
  vector_instruction:
    seq:
      - id: code
        type: uint
        valid:
          expr: _.value == 12
      - id: value
        size: 16
  export_section:
    seq:
      - id: num_exports
        type: uint
      - id: exports
        type: export
        repeat: expr
        repeat-expr: num_exports.value
  export:
    seq:
      - id: name
        type: name
      - id: kind
        type: u1
        enum: extern_kind
      - id: index
        type: uint
  element_section:
    seq:
      - id: num_segments
        type: uint
      - id: segments
        type: element_segment
        repeat: expr
        repeat-expr: num_segments.value
  element_segment:
    seq:
      - id: flags
        type: uint
        doc: |
          Bit 0 of a segment that is not put in a table at once, bit 1 of one
          that names its table, or else that is only declared, bit 2 of one
          whose elements are constants and not indices.
        valid:
          expr: _.value < 8
      - id: table_index
        type: uint
        if: flags.value & 3 == 2
      - id: offset
        type: constant
        if: flags.value & 1 == 0
      - id: kind
        contents: [0]
        if: flags.value & 3 != 0 and flags.value & 4 == 0
      - id: type
        type: val_type
        if: flags.value & 3 != 0 and flags.value & 4 != 0
      - id: num_elements
        type: uint
      - id: indices
        type: uint
        repeat: expr
        repeat-expr: num_elements.value
        if: flags.value & 4 == 0
      - id: constants
        type: constant
        repeat: expr
        repeat-expr: num_elements.value
        if: flags.value & 4 != 0
  code_section:
    seq:
      - id: num_functions
        type: uint
      - id: functions
        type: function
        repeat: expr
        repeat-expr: num_functions.value
  function:
    seq:
      - id: len
        type: uint
      - id: body
        type: function_body
        size: len.value
  function_body:
    seq:
      - id: num_locals
        type: uint
      - id: locals
        type: locals
        repeat: expr
        repeat-expr: num_locals.value
      - id: code
        size-eos: true
  locals:
    seq:
      - id: count
        type: uint
      - id: type
        type: val_type
  data_section:
    seq:
      - id: num_segments
        type: uint
      - id: segments
        type: data_segment
        repeat: expr
        repeat-expr: num_segments.value
  data_segment:
    seq:
      - id: flags
        type: uint
        doc: |
          1 for a segment that is not put in a memory at once, 2 for one that
          names its memory.
        valid:
          expr: _.value < 3
      - id: memory_index
        type: uint
        if: flags.value == 2
      - id: offset
        type: constant
        if: flags.value != 1
      - id: len
        type: uint
      - id: data
        size: len.value
  name_parts:
    doc-ref: https://webassembly.github.io/spec/core/appendix/custom.html#name-section
    seq:
      - id: parts
        type: name_part
        repeat: eos
  name_part:
    seq:
      - id: id
        type: u1
        enum: name_id
      - id: len
        type: uint
      - id: body
        size: len.value
        type:
          switch-on: id
          cases:
            name_id::module: name
            name_id::functions: name_map
            name_id::locals: indirect_name_map
            name_id::labels: indirect_name_map
            name_id::types: name_map
            name_id::tables: name_map
            name_id::memories: name_map
            name_id::globals: name_map
            name_id::elements: name_map
            name_id::data: name_map
            name_id::fields: indirect_name_map
            name_id::tags: name_map
  name_map:
    seq:
      - id: num_names
        type: uint
      - id: names
        type: indexed_name
        repeat: expr
        repeat-expr: num_names.value
  indexed_name:
    seq:
      - id: index
        type: uint
      - id: name
        type: name
  indirect_name_map:
    seq:
      - id: num_maps
        type: uint
      - id: maps
        type: indexed_name_map
        repeat: expr
        repeat-expr: num_maps.value
  indexed_name_map:
    seq:
      - id: index
        type: uint
      - id: map
        type: name_map
  name:
    seq:
      - id: len
        type: uint
      - id: value
        type: str
        size: len.value
        encoding: UTF-8
  uint:
    doc: A number in groups of seven bits, the lowest first (LEB128).
    doc-ref: https://webassembly.github.io/spec/core/binary/values.html#integers
    seq:
      - id: groups
        type: 'group(_index, _index != 0 ? groups[_index - 1].so_far : 0)'
        repeat: until
        repeat-until: not _.goes_on
    instances:
      value:
        value: groups.last.so_far
  sint:
    doc: As the numbers of uint, in two's complement.
    seq:
      - id: groups
        type: 'group(_index, _index != 0 ? groups[_index - 1].so_far : 0)'
        repeat: until
        repeat-until: not _.goes_on
    instances:
      value:
        value: 'groups.last.so_far - (groups.last.bits >> 6 << 7 * groups.size)'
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
enums:
  section_id:
    0: custom
    1: type
    2: import
    3: function
    4: table
    5: memory
    6: global
    7: export
    8: start
    9: element
    10: code
    11: data
    12: data_count
    13: tag
  type_form:
    0x4e: rec
    0x4f: sub_final
    0x50: sub
    0x5e: array
    0x5f: struct
    0x60: func
  type_kind:
    0x40: with_init
    0x63: ref_null
    0x64: ref
    0x69: exn_ref
    0x6a: array_ref
    0x6b: struct_ref
    0x6c: i31_ref
    0x6d: eq_ref
    0x6e: any_ref
    0x6f: extern_ref
    0x70: func_ref
    0x71: null_ref
    0x72: null_extern_ref
    0x73: null_func_ref
    0x74: null_exn_ref
    0x77: i16
    0x78: i8
    0x7b: v128
    0x7c: f64
    0x7d: f32
    0x7e: i64
    0x7f: i32
  extern_kind:
    0: func
    1: table
    2: memory
    3: global
    4: tag
  opcode:
    0x0b: end
    0x23: global_get
    0x41: i32_const
    0x42: i64_const
    0x43: f32_const
    0x44: f64_const
    0x6a: i32_add
    0x6b: i32_sub
    0x6c: i32_mul
    0x7c: i64_add
    0x7d: i64_sub
    0x7e: i64_mul
    0xd0: ref_null
    0xd2: ref_func
    0xfb: gc
    0xfd: vector
  name_id:
    0: module
    1: functions
    2: locals
    3: labels
    4: types
    5: tables
    6: memories
    7: globals
    8: elements
    9: data
    10: fields
    11: tags
