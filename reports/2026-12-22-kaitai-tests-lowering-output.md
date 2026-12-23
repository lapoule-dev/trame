# Descriptions lowered to plans

- Source: https://github.com/kaitai-io/kaitai_struct_tests
- Revision: `8c9dc3dca19b865ab2be69e26decebd7cb693be1`
- Descriptions read: 339
- Lowered: 257 (75.8 %)
- Lowered with nothing left unread: 255 (75.2 %)
- Refused: 76
- Not read: 6

## What stands in the way

"Alone" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `process/xor` | 16 | 22 | 14 |
| `attr/structure up to a terminator` | 8 | 22 | 6 |
| `type/parameters on the first type` | 7 | 7 | 7 |
| `expr/a structure as a value` | 5 | 5 | 3 |
| `expr/an array as a value` | 4 | 4 | 1 |
| `process/custom` | 4 | 8 | 3 |
| `type/not found` | 4 | 5 | 3 |
| `attr/parent` | 3 | 3 | 1 |
| `attr/terminator or padding around a structure` | 3 | 12 | 2 |
| `expr/array` | 3 | 3 | 1 |
| `expr/bytes: length` | 3 | 3 | 1 |
| `process/rol` | 3 | 4 | 1 |
| `bits/over more than eight bytes` | 2 | 2 | 2 |
| `bits/repeated` | 2 | 2 | 2 |
| `bits/under a condition` | 2 | 6 | 2 |
| `expr/bytes as a value` | 2 | 2 | 1 |
| `expr/element of a parameter` | 2 | 3 | 0 |
| `expr/member of a parameter` | 2 | 2 | 0 |
| `expr/name not found` | 2 | 2 | 0 |
| `expr/stream of a structure, other than its size` | 2 | 2 | 1 |
| `process/ror` | 2 | 2 | 0 |
| `process/zlib` | 2 | 2 | 2 |
| `encoding/IBM437` | 1 | 1 | 0 |
| `encoding/SJIS` | 1 | 1 | 0 |
| `expr/a stream as a value` | 1 | 1 | 0 |
| `expr/bytes compared with no constant` | 1 | 1 | 0 |
| `expr/bytes: size` | 1 | 1 | 1 |
| `expr/cast to an array` | 1 | 1 | 0 |
| `expr/element of bytes` | 1 | 1 | 1 |
| `expr/parameter that is not an integer` | 1 | 1 | 0 |
| `instance/io that is not the stream of a structure` | 1 | 1 | 1 |
| `valid/min or max on a string` | 1 | 1 | 1 |
| `valid/min or max on bytes` | 1 | 1 | 1 |
| `valid/on a float` | 1 | 1 | 1 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `bcd_user_type_be.ksy` | 4 | 15 | 0 | |
| `bcd_user_type_le.ksy` | 4 | 15 | 0 | |
| `bits_byte_aligned.ksy` | 2 | 13 | 0 | |
| `bits_byte_aligned_eof_be.ksy` | 1 | 2 | 0 | |
| `bits_byte_aligned_eof_le.ksy` | 1 | 2 | 0 | |
| `bits_enum.ksy` | 1 | 3 | 0 | |
| `bits_seq_endian_combo.ksy` | 1 | 8 | 0 | |
| `bits_shift_by_b32_le.ksy` | 1 | 2 | 0 | |
| `bits_shift_by_b64_le.ksy` | 1 | 2 | 0 | |
| `bits_signed_res_b32_be.ksy` | 1 | 1 | 0 | |
| `bits_signed_res_b32_le.ksy` | 1 | 1 | 0 | |
| `bits_signed_shift_b32_le.ksy` | 1 | 2 | 0 | |
| `bits_signed_shift_b64_le.ksy` | 1 | 2 | 0 | |
| `bits_simple.ksy` | 1 | 13 | 0 | |
| `bits_simple_le.ksy` | 1 | 13 | 0 | |
| `bits_unaligned_b32_be.ksy` | 1 | 3 | 0 | |
| `bits_unaligned_b32_le.ksy` | 1 | 3 | 0 | |
| `bits_unaligned_b64_be.ksy` | | | | `bits/over more than eight bytes` |
| `bits_unaligned_b64_le.ksy` | | | | `bits/over more than eight bytes` |
| `buffered_struct.ksy` | 2 | 7 | 0 | |
| `bytes_eos_pad_term.ksy` | 5 | 8 | 0 | |
| `bytes_pad_term.ksy` | 1 | 4 | 0 | |
| `bytes_pad_term_empty.ksy` | 1 | 4 | 0 | |
| `bytes_pad_term_equal.ksy` | 1 | 4 | 0 | |
| `bytes_pad_term_roundtrip.ksy` | 1 | 4 | 0 | |
| `bytes_pad_term_zero_size.ksy` | 1 | 4 | 0 | |
| `cast_nested.ksy` | 4 | 6 | 0 | |
| `cast_to_imported.ksy` | | | | `type/parameters on the first type` |
| `cast_to_imported2.ksy` | | | | `type/parameters on the first type` |
| `cast_to_top.ksy` | 2 | 2 | 0 | |
| `combine_bool.ksy` | 1 | 1 | 0 | |
| `combine_bytes.ksy` | 1 | 3 | 0 | |
| `combine_enum.ksy` | 1 | 2 | 0 | |
| `combine_str.ksy` | 1 | 3 | 0 | |
| `debug_0.ksy` | 1 | 4 | 0 | |
| `debug_array_user.ksy` | 2 | 4 | 0 | |
| `debug_array_user_current_excluded.ksy` | 2 | 3 | 0 | |
| `debug_array_user_eof_exception.ksy` | 2 | 5 | 0 | |
| `debug_enum_name.ksy` | 2 | 6 | 0 | |
| `debug_switch_user.ksy` | 3 | 4 | 0 | |
| `default_big_endian.ksy` | 1 | 1 | 0 | |
| `default_bit_endian_mod.ksy` | 4 | 7 | 0 | |
| `default_endian_expr_exception.ksy` | 3 | 8 | 0 | |
| `default_endian_expr_inherited.ksy` | 8 | 14 | 0 | |
| `default_endian_expr_is_be.ksy` | 6 | 13 | 0 | |
| `default_endian_expr_is_le.ksy` | 3 | 8 | 0 | |
| `default_endian_mod.ksy` | 4 | 6 | 0 | |
| `docstrings.ksy` | 2 | 2 | 0 | |
| `docstrings_docref.ksy` | 2 | 4 | 0 | |
| `docstrings_docref_multi.ksy` | 1 | 0 | 0 | |
| `enum_0.ksy` | 1 | 2 | 0 | |
| `enum_1.ksy` | 3 | 4 | 0 | |
| `enum_deep.ksy` | 1 | 2 | 0 | |
| `enum_deep_literals.ksy` | 1 | 2 | 0 | |
| `enum_fancy.ksy` | 1 | 2 | 0 | |
| `enum_if.ksy` | 4 | 10 | 0 | |
| `enum_import_literals.ksy` | 1 | 0 | 0 | |
| `enum_import_seq.ksy` | 1 | 2 | 0 | |
| `enum_int_range_s.ksy` | 1 | 3 | 0 | |
| `enum_int_range_u.ksy` | 1 | 2 | 0 | |
| `enum_invalid.ksy` | 1 | 2 | 0 | |
| `enum_long_range_s.ksy` | 1 | 7 | 0 | |
| `enum_long_range_u.ksy` | 1 | 4 | 0 | |
| `enum_negative.ksy` | 1 | 2 | 0 | |
| `enum_of_value_inst.ksy` | 1 | 2 | 0 | |
| `enum_to_i.ksy` | 1 | 2 | 0 | |
| `enum_to_i_class_border_1.ksy` | 1 | 2 | 1 | |
| `enum_to_i_class_border_2.ksy` | | | | `type/parameters on the first type` |
| `enum_to_i_invalid.ksy` | 1 | 2 | 0 | |
| `eof_exception_bits_be.ksy` | 1 | 2 | 0 | |
| `eof_exception_bits_be2.ksy` | 1 | 2 | 0 | |
| `eof_exception_bits_le.ksy` | 1 | 2 | 0 | |
| `eof_exception_bits_le2.ksy` | 1 | 2 | 0 | |
| `eof_exception_bytes.ksy` | 1 | 1 | 0 | |
| `eof_exception_sized.ksy` | 2 | 1 | 0 | |
| `eof_exception_switch_user.ksy` | 3 | 4 | 0 | |
| `eof_exception_u4.ksy` | 1 | 2 | 0 | |
| `eos_exception_bytes.ksy` | 2 | 2 | 0 | |
| `eos_exception_sized.ksy` | 3 | 2 | 0 | |
| `eos_exception_u4.ksy` | 2 | 3 | 0 | |
| `expr_0.ksy` | 1 | 1 | 0 | |
| `expr_1.ksy` | 1 | 2 | 0 | |
| `expr_2.ksy` | 4 | 10 | 0 | |
| `expr_3.ksy` | 1 | 2 | 0 | |
| `expr_array.ksy` | 1 | 6 | 0 | |
| `expr_bits.ksy` | 3 | 10 | 0 | |
| `expr_bytes_cmp.ksy` | 1 | 2 | 0 | |
| `expr_bytes_non_literal.ksy` | 1 | 2 | 0 | |
| `expr_bytes_ops.ksy` | 1 | 1 | 0 | |
| `expr_calc_array_ops.ksy` | 1 | 0 | 0 | |
| `expr_enum.ksy` | 1 | 1 | 0 | |
| `expr_fstring_0.ksy` | | | | not read: attr/value: `f""`: unexpected token at offset 1 |
| `expr_if_int_eq.ksy` | 1 | 3 | 0 | |
| `expr_if_int_ops.ksy` | | | | `process/xor` |
| `expr_int_div.ksy` | 1 | 2 | 0 | |
| `expr_io_eof.ksy` | 2 | 4 | 0 | |
| `expr_io_eof_bits.ksy` | | | | `bits/under a condition` |
| `expr_io_pos.ksy` | 2 | 5 | 0 | |
| `expr_io_pos_bits.ksy` | | | | `bits/under a condition` |
| `expr_io_ternary.ksy` | 3 | 5 | 0 | |
| `expr_mod.ksy` | 1 | 2 | 0 | |
| `expr_ops_parens.ksy` | 1 | 0 | 0 | |
| `expr_sizeof_type_0.ksy` | 1 | 0 | 0 | |
| `expr_sizeof_type_1.ksy` | 1 | 0 | 0 | |
| `expr_sizeof_value_0.ksy` | 2 | 5 | 0 | |
| `expr_sizeof_value_sized.ksy` | 2 | 5 | 0 | |
| `expr_str_encodings.ksy` | 1 | 8 | 0 | |
| `expr_str_ops.ksy` | 1 | 1 | 0 | |
| `expr_to_i_trailing.ksy` | 1 | 0 | 0 | |
| `fixed_contents.ksy` | 1 | 2 | 0 | |
| `fixed_struct.ksy` | 3 | 28 | 0 | |
| `float_to_i.ksy` | 1 | 4 | 0 | |
| `floating_points.ksy` | 1 | 5 | 0 | |
| `for_rel_imports/imported_1.ksy` | 2 | 3 | 0 | |
| `for_rel_imports/imported_2.ksy` | 1 | 1 | 0 | |
| `hello_world.ksy` | 1 | 1 | 0 | |
| `if_instances.ksy` | 2 | 1 | 0 | |
| `if_struct.ksy` | 4 | 10 | 0 | |
| `if_values.ksy` | 2 | 3 | 0 | |
| `imports0.ksy` | 2 | 3 | 0 | |
| `imports_abs.ksy` | | | | not read: import/not found: /common/vlq_base128_le |
| `imports_abs_abs.ksy` | | | | not read: import/not found: /for_abs_imports/imported_and_abs |
| `imports_abs_rel.ksy` | | | | not read: import/not found: /for_abs_imports/imported_and_rel |
| `imports_cast_to_imported.ksy` | | | | `expr/a structure as a value` |
| `imports_cast_to_imported2.ksy` | | | | `expr/a structure as a value` |
| `imports_circular_a.ksy` | 2 | 4 | 0 | |
| `imports_circular_b.ksy` | 2 | 4 | 0 | |
| `imports_params_def_array_usertype_imported.ksy` | | | | `expr/an array as a value` |
| `imports_params_def_enum_imported.ksy` | 3 | 4 | 0 | |
| `imports_params_def_usertype_imported.ksy` | | | | `expr/a structure as a value` |
| `imports_rel_1.ksy` | 3 | 5 | 0 | |
| `index_sizes.ksy` | 1 | 5 | 0 | |
| `index_to_param_eos.ksy` | 2 | 6 | 0 | |
| `index_to_param_expr.ksy` | 2 | 6 | 0 | |
| `index_to_param_until.ksy` | 2 | 6 | 0 | |
| `instance_in_repeat_expr.ksy` | 3 | 5 | 0 | |
| `instance_in_repeat_until.ksy` | 2 | 3 | 0 | |
| `instance_in_sized.ksy` | 5 | 12 | 0 | |
| `instance_io_user.ksy` | 3 | 8 | 1 | |
| `instance_io_user_earlier.ksy` | | | | `instance/io that is not the stream of a structure` |
| `instance_std.ksy` | 2 | 1 | 0 | |
| `instance_std_array.ksy` | 2 | 5 | 0 | |
| `instance_user_array.ksy` | 3 | 7 | 0 | |
| `integers.ksy` | 1 | 27 | 0 | |
| `integers_double_overflow.ksy` | 2 | 12 | 0 | |
| `integers_min_max.ksy` | 3 | 18 | 0 | |
| `io_local_var.ksy` | | | | `expr/stream of a structure, other than its size` |
| `js_signed_right_shift.ksy` | 1 | 0 | 0 | |
| `ks_path/for_abs_imports/imported_and_abs.ksy` | | | | not read: import/not found: /imported_root |
| `ks_path/for_abs_imports/imported_and_rel.ksy` | 2 | 3 | 0 | |
| `ks_path/imported_root.ksy` | 1 | 1 | 0 | |
| `meta_tags.ksy` | 1 | 0 | 0 | |
| `meta_xref.ksy` | 1 | 0 | 0 | |
| `multiple_use.ksy` | 5 | 5 | 0 | |
| `name_clash_import_vs_inst.ksy` | 3 | 28 | 0 | |
| `nav_parent.ksy` | 4 | 8 | 0 | |
| `nav_parent2.ksy` | 4 | 9 | 0 | |
| `nav_parent3.ksy` | 4 | 9 | 0 | |
| `nav_parent_false.ksy` | | | | `attr/parent`, `expr/name not found` |
| `nav_parent_false2.ksy` | | | | `attr/parent` |
| `nav_parent_override.ksy` | | | | `attr/parent`, `expr/name not found` |
| `nav_parent_recursive.ksy` | 1 | 2 | 0 | |
| `nav_parent_switch.ksy` | 3 | 5 | 0 | |
| `nav_parent_switch_cast.ksy` | 5 | 7 | 0 | |
| `nav_parent_vs_value_inst.ksy` | 2 | 2 | 0 | |
| `nav_root.ksy` | 4 | 8 | 0 | |
| `nav_root_recursive.ksy` | 1 | 2 | 0 | |
| `nested_same_name.ksy` | 4 | 5 | 0 | |
| `nested_same_name2.ksy` | 5 | 9 | 0 | |
| `nested_type_param.ksy` | 2 | 2 | 0 | |
| `nested_types.ksy` | 4 | 6 | 0 | |
| `nested_types2.ksy` | 6 | 12 | 0 | |
| `nested_types3.ksy` | 4 | 8 | 0 | |
| `nested_types_import.ksy` | 4 | 8 | 0 | |
| `non_standard.ksy` | 2 | 4 | 0 | |
| `opaque_external_type.ksy` | | | | `type/not found` |
| `opaque_external_type_02_child.ksy` | 2 | 4 | 0 | |
| `opaque_external_type_02_parent.ksy` | | | | `type/not found` |
| `opaque_with_param.ksy` | | | | `type/not found` |
| `optional_id.ksy` | 1 | 3 | 0 | |
| `params_call.ksy` | 3 | 5 | 0 | |
| `params_call_extra_parens.ksy` | 2 | 2 | 0 | |
| `params_def.ksy` | | | | `type/parameters on the first type` |
| `params_def_array_usertype_imported.ksy` | | | | `type/parameters on the first type` |
| `params_def_enum_imported.ksy` | | | | `type/parameters on the first type` |
| `params_def_usertype_imported.ksy` | | | | `type/parameters on the first type` |
| `params_enum.ksy` | 2 | 2 | 0 | |
| `params_pass_array_int.ksy` | | | | `expr/an array as a value`, `expr/cast to an array` |
| `params_pass_array_io.ksy` | | | | `expr/array`, `expr/element of a parameter` |
| `params_pass_array_str.ksy` | | | | `expr/an array as a value`, `expr/array` |
| `params_pass_array_struct.ksy` | | | | `expr/array` |
| `params_pass_array_usertype.ksy` | | | | `expr/an array as a value`, `expr/element of a parameter` |
| `params_pass_bool.ksy` | 3 | 10 | 0 | |
| `params_pass_io.ksy` | | | | `expr/a stream as a value`, `expr/member of a parameter`, `expr/stream of a structure, other than its size` |
| `params_pass_struct.ksy` | | | | `expr/a structure as a value`, `expr/parameter that is not an integer` |
| `params_pass_usertype.ksy` | | | | `expr/a structure as a value`, `expr/member of a parameter` |
| `position_abs.ksy` | 3 | 3 | 0 | |
| `position_in_seq.ksy` | 3 | 4 | 0 | |
| `position_to_end.ksy` | 3 | 3 | 0 | |
| `process_bytes_pad_term.ksy` | | | | `process/xor` |
| `process_coerce_bytes.ksy` | | | | `process/xor` |
| `process_coerce_switch.ksy` | | | | `process/xor` |
| `process_coerce_usertype1.ksy` | | | | `process/xor` |
| `process_coerce_usertype2.ksy` | | | | `process/xor` |
| `process_custom.ksy` | | | | `process/custom` |
| `process_custom_no_args.ksy` | | | | `process/custom` |
| `process_repeat_bytes.ksy` | | | | `process/xor` |
| `process_repeat_usertype.ksy` | | | | `process/xor` |
| `process_repeat_usertype_dynarg_custom.ksy` | | | | `process/custom` |
| `process_repeat_usertype_dynarg_rotate.ksy` | | | | `process/rol`, `process/ror` |
| `process_repeat_usertype_dynarg_xor.ksy` | | | | `process/xor` |
| `process_rotate.ksy` | | | | `process/rol`, `process/ror` |
| `process_struct_pad_term.ksy` | | | | `attr/terminator or padding around a structure`, `process/xor` |
| `process_term_struct.ksy` | | | | `attr/structure up to a terminator`, `process/custom` |
| `process_to_user.ksy` | | | | `process/rol` |
| `process_xor4_const.ksy` | | | | `process/xor` |
| `process_xor4_value.ksy` | | | | `process/xor` |
| `process_xor_const.ksy` | | | | `process/xor` |
| `process_xor_value.ksy` | | | | `process/xor` |
| `recursive_one.ksy` | 2 | 3 | 0 | |
| `repeat_eos_bits_b1.ksy` | | | | `bits/repeated` |
| `repeat_eos_bits_b4.ksy` | | | | `bits/repeated` |
| `repeat_eos_bytes.ksy` | 1 | 2 | 0 | |
| `repeat_eos_bytes_pad.ksy` | 1 | 2 | 0 | |
| `repeat_eos_bytes_pad_term.ksy` | 1 | 2 | 0 | |
| `repeat_eos_struct.ksy` | 2 | 4 | 0 | |
| `repeat_eos_term_bytes.ksy` | 1 | 2 | 0 | |
| `repeat_eos_term_struct.ksy` | | | | `attr/structure up to a terminator` |
| `repeat_eos_u4.ksy` | 1 | 2 | 0 | |
| `repeat_n_bytes.ksy` | 1 | 2 | 0 | |
| `repeat_n_bytes_pad.ksy` | 1 | 2 | 0 | |
| `repeat_n_bytes_pad_term.ksy` | 1 | 2 | 0 | |
| `repeat_n_struct.ksy` | 2 | 5 | 0 | |
| `repeat_n_strz.ksy` | 1 | 3 | 0 | |
| `repeat_n_strz_double.ksy` | 1 | 5 | 0 | |
| `repeat_n_term_bytes.ksy` | 1 | 6 | 0 | |
| `repeat_n_term_struct.ksy` | | | | `attr/structure up to a terminator` |
| `repeat_until_bytes.ksy` | | | | `expr/element of bytes` |
| `repeat_until_bytes_pad.ksy` | | | | `expr/bytes: length` |
| `repeat_until_bytes_pad_term.ksy` | 1 | 2 | 0 | |
| `repeat_until_calc_array_type.ksy` | 2 | 4 | 0 | |
| `repeat_until_complex.ksy` | 3 | 12 | 0 | |
| `repeat_until_s4.ksy` | 1 | 3 | 0 | |
| `repeat_until_sized.ksy` | 2 | 4 | 0 | |
| `repeat_until_term_bytes.ksy` | | | | `expr/bytes compared with no constant`, `expr/bytes: length` |
| `repeat_until_term_struct.ksy` | | | | `attr/structure up to a terminator`, `expr/bytes as a value`, `expr/bytes: length` |
| `str_encodings.ksy` | 1 | 8 | 0 | |
| `str_encodings_default.ksy` | 2 | 9 | 0 | |
| `str_encodings_escaping_enc.ksy` | 5 | 12 | 0 | |
| `str_encodings_escaping_to_s.ksy` | 1 | 8 | 0 | |
| `str_encodings_utf16.ksy` | 3 | 8 | 0 | |
| `str_eos.ksy` | 1 | 1 | 0 | |
| `str_eos_pad_term.ksy` | 5 | 8 | 0 | |
| `str_eos_pad_term_empty.ksy` | 5 | 8 | 0 | |
| `str_eos_pad_term_equal.ksy` | 5 | 8 | 0 | |
| `str_literals.ksy` | | | | not read: attr/value: `"\0\1\2\a\b\n\r\t\v\f\e\75\7\u000a\u0024\u263b"`: unknown escape at offset 3 |
| `str_literals2.ksy` | 1 | 0 | 0 | |
| `str_literals_latin1.ksy` | 1 | 2 | 0 | |
| `str_pad_term.ksy` | 1 | 4 | 0 | |
| `str_pad_term_empty.ksy` | 1 | 4 | 0 | |
| `str_pad_term_equal.ksy` | 1 | 4 | 0 | |
| `str_pad_term_roundtrip.ksy` | 1 | 4 | 0 | |
| `str_pad_term_utf16.ksy` | 1 | 3 | 0 | |
| `str_pad_term_zero_size.ksy` | 1 | 4 | 0 | |
| `struct_pad_term.ksy` | | | | `attr/terminator or padding around a structure` |
| `struct_pad_term_equal.ksy` | | | | `attr/terminator or padding around a structure` |
| `switch_bytearray.ksy` | 4 | 6 | 0 | |
| `switch_cast.ksy` | 4 | 6 | 0 | |
| `switch_else_only.ksy` | | | | `expr/bytes as a value` |
| `switch_integers.ksy` | 2 | 7 | 0 | |
| `switch_integers2.ksy` | 1 | 7 | 0 | |
| `switch_manual_enum.ksy` | 4 | 6 | 0 | |
| `switch_manual_enum_invalid.ksy` | 4 | 6 | 0 | |
| `switch_manual_enum_invalid_else.ksy` | 5 | 6 | 0 | |
| `switch_manual_int.ksy` | 4 | 6 | 0 | |
| `switch_manual_int_else.ksy` | 5 | 7 | 0 | |
| `switch_manual_int_size.ksy` | 4 | 10 | 0 | |
| `switch_manual_int_size_else.ksy` | 5 | 10 | 0 | |
| `switch_manual_int_size_eos.ksy` | 5 | 11 | 0 | |
| `switch_manual_str.ksy` | 4 | 6 | 0 | |
| `switch_manual_str_else.ksy` | 5 | 7 | 0 | |
| `switch_multi_bool_ops.ksy` | 2 | 7 | 0 | |
| `switch_repeat_expr.ksy` | 3 | 7 | 0 | |
| `switch_repeat_expr_invalid.ksy` | 3 | 7 | 0 | |
| `term_bytes.ksy` | 1 | 3 | 0 | |
| `term_bytes2.ksy` | 1 | 3 | 0 | |
| `term_bytes3.ksy` | 1 | 3 | 0 | |
| `term_bytes4.ksy` | 4 | 8 | 0 | |
| `term_struct.ksy` | | | | `attr/structure up to a terminator` |
| `term_struct2.ksy` | | | | `attr/structure up to a terminator` |
| `term_struct3.ksy` | | | | `attr/structure up to a terminator` |
| `term_struct4.ksy` | | | | `attr/structure up to a terminator` |
| `term_strz.ksy` | 1 | 3 | 0 | |
| `term_strz2.ksy` | 1 | 3 | 0 | |
| `term_strz3.ksy` | 1 | 3 | 0 | |
| `term_strz4.ksy` | 4 | 8 | 0 | |
| `term_strz_utf16_v1.ksy` | 1 | 4 | 0 | |
| `term_strz_utf16_v2.ksy` | 1 | 3 | 0 | |
| `term_strz_utf16_v3.ksy` | 1 | 4 | 0 | |
| `term_strz_utf16_v4.ksy` | 4 | 8 | 0 | |
| `term_u1_val.ksy` | 1 | 2 | 0 | |
| `to_string_custom.ksy` | 1 | 2 | 0 | |
| `ts_packet_header.ksy` | 1 | 9 | 0 | |
| `type_int_unary_op.ksy` | 1 | 2 | 0 | |
| `type_ternary.ksy` | | | | `process/xor` |
| `type_ternary_2nd_falsy.ksy` | 2 | 7 | 0 | |
| `type_ternary_opaque.ksy` | | | | `process/xor`, `type/not found` |
| `user_type.ksy` | 2 | 3 | 0 | |
| `valid_eq_str_encodings.ksy` | | | | `encoding/IBM437`, `encoding/SJIS` |
| `valid_fail_anyof_int.ksy` | 1 | 1 | 0 | |
| `valid_fail_contents.ksy` | 1 | 1 | 0 | |
| `valid_fail_contents_inst.ksy` | | | | `expr/bytes: size` |
| `valid_fail_eq_bytes.ksy` | 1 | 1 | 0 | |
| `valid_fail_eq_int.ksy` | 1 | 1 | 0 | |
| `valid_fail_eq_str.ksy` | 1 | 1 | 0 | |
| `valid_fail_expr.ksy` | 1 | 2 | 0 | |
| `valid_fail_in_enum.ksy` | 1 | 1 | 0 | |
| `valid_fail_inst.ksy` | 2 | 2 | 0 | |
| `valid_fail_max_int.ksy` | 1 | 1 | 0 | |
| `valid_fail_min_int.ksy` | 1 | 1 | 0 | |
| `valid_fail_range_bytes.ksy` | | | | `valid/min or max on bytes` |
| `valid_fail_range_float.ksy` | | | | `valid/on a float` |
| `valid_fail_range_int.ksy` | 1 | 1 | 0 | |
| `valid_fail_range_str.ksy` | | | | `valid/min or max on a string` |
| `valid_fail_repeat_anyof_int.ksy` | 1 | 2 | 0 | |
| `valid_fail_repeat_contents.ksy` | 1 | 2 | 0 | |
| `valid_fail_repeat_eq_int.ksy` | 1 | 2 | 0 | |
| `valid_fail_repeat_expr.ksy` | 1 | 2 | 0 | |
| `valid_fail_repeat_inst.ksy` | 2 | 3 | 0 | |
| `valid_fail_repeat_max_int.ksy` | 1 | 2 | 0 | |
| `valid_fail_repeat_min_int.ksy` | 1 | 2 | 0 | |
| `valid_long.ksy` | 1 | 11 | 0 | |
| `valid_not_parsed_if.ksy` | 1 | 2 | 0 | |
| `valid_optional_id.ksy` | 1 | 3 | 0 | |
| `valid_short.ksy` | 1 | 11 | 0 | |
| `valid_switch.ksy` | 1 | 3 | 0 | |
| `yaml_ints.ksy` | 1 | 0 | 0 | |
| `zlib_surrounded.ksy` | | | | `process/zlib` |
| `zlib_with_header_78.ksy` | | | | `process/zlib` |
