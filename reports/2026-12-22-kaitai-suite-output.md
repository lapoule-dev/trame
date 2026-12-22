# The test suite of Kaitai Struct, read by trame

- Source: https://github.com/kaitai-io/kaitai_struct_tests
- Revision: `8c9dc3dca19b865ab2be69e26decebd7cb693be1`
- Specifications: 320
- Asserts judged on bytes that were read: 1141, of which 1093 hold
- Asserts that the data alone does not settle: 285, of which the engines confirm 120

`passes`: the two engines agree and every assert holds, or an error is
expected and trame says that the bytes do not match. `fails`: an assert does
not hold. `does not match`: values are expected and trame says that the
bytes are not what the description says. `refused`: the description is not
lowered. `not judged`: what could be judged holds, and an assert could not
be evaluated.

A value the data of trame does not hold, a computed one, is worked out by
the evaluator of expressions, and by the engines when a comparison of it can
be lowered.

| Outcome | Specifications |
|---|---:|
| the engines disagree | 0 |
| fails | 9 |
| does not match | 2 |
| error expected, none given | 0 |
| the engines give up | 1 |
| specification not read | 0 |
| refused | 69 |
| not judged | 11 |
| passes | 228 |

## What stands in the way

"Alone" counts the specifications that nothing else stops.

| Construct | Specifications | Alone |
|---|---:|---:|
| `process/xor` | 16 | 14 |
| `attr/structure up to a terminator` | 8 | 6 |
| `expr/a structure as a value` | 5 | 3 |
| `expr/an array as a value` | 4 | 1 |
| `process/custom` | 4 | 3 |
| `attr/parent` | 3 | 1 |
| `attr/terminator or padding around a structure` | 3 | 2 |
| `expr/array` | 3 | 1 |
| `expr/bytes: length` | 3 | 1 |
| `process/rol` | 3 | 1 |
| `bits/over more than eight bytes` | 2 | 2 |
| `bits/repeated` | 2 | 2 |
| `bits/under a condition` | 2 | 2 |
| `expr/bytes as a value` | 2 | 1 |
| `expr/element of a parameter` | 2 | 0 |
| `expr/member of a parameter` | 2 | 0 |
| `expr/name not found` | 2 | 0 |
| `expr/stream of a structure, other than its size` | 2 | 1 |
| `process/ror` | 2 | 0 |
| `process/zlib` | 2 | 2 |
| `type/not found` | 2 | 1 |
| `attr/value` | 1 | 1 |
| `encoding/IBM437` | 1 | 0 |
| `encoding/SJIS` | 1 | 0 |
| `expr/a stream as a value` | 1 | 0 |
| `expr/bytes compared with no constant` | 1 | 0 |
| `expr/bytes: size` | 1 | 1 |
| `expr/cast to an array` | 1 | 0 |
| `expr/element of bytes` | 1 | 1 |
| `expr/parameter that is not an integer` | 1 | 0 |
| `import/not found` | 1 | 1 |
| `instance/io that is not the stream of a structure` | 1 | 1 |
| `valid/min or max on a string` | 1 | 1 |
| `valid/min or max on bytes` | 1 | 1 |
| `valid/on a float` | 1 | 1 |

## The engines disagree

None.

## Failures

| Specification | Value | Found | Expected | Engines |
|---|---|---|---|---|
| `bytes_pad_term_equal` | `s4` | `bytes [0x73, 0x74, 0x72, 0x34, 0x62, 0x61, 0x7a, 0x40]` | `[0x73, 0x74, 0x72, 0x34, 0x62, 0x61, 0x7a, 0x40, 0x2e]` | - |
| `nav_root_recursive` | `next.root_value` | `the value expected by the evaluator, another by the engines` | `0xff` | another value |
| `str_eos_pad_term_equal` | `s4.value` | `"str4baz@"` | `"str4baz@."` | - |
| `str_pad_term_equal` | `s4` | `"str4baz@"` | `"str4baz@."` | - |
| `str_pad_term_utf16` | `str_term` | `bytes [0x61]` | `"aȀb"` | - |
| `str_pad_term_utf16` | `str_term_include` | `"c"` | `"cȀd\u0000"` | - |
| `str_pad_term_utf16` | `str_term_and_pad` | `bytes [0x65]` | `"eȀf"` | - |
| `term_strz_utf16_v1` | `s1` | `bytes [0x61]` | `"aȀb"` | - |
| `term_strz_utf16_v1` | `s2` | `""` | `"cȀd"` | - |
| `term_strz_utf16_v1` | `term` | `512` | `0` | - |
| `term_strz_utf16_v1` | `s3` | `"b"` | `"eȀf\u0000"` | - |
| `term_strz_utf16_v2` | `s1` | `bytes [0x61]` | `"aȀb"` | - |
| `term_strz_utf16_v2` | `s2` | `bytes [0x00]` | `"cȀd\u0000"` | - |
| `term_strz_utf16_v2` | `s3` | `"戂"` | `"eȀf"` | - |
| `term_strz_utf16_v3` | `s1` | `bytes [0x61]` | `"aȀb"` | - |
| `term_strz_utf16_v3` | `s2` | `"戂"` | `"cȀd"` | - |
| `term_strz_utf16_v4` | `s1.value` | `bytes [0x61]` | `"aȀb"` | - |
| `term_strz_utf16_v4` | `s2.value` | `bytes [0x63]` | `"cȀd"` | - |
| `term_strz_utf16_v4` | `s3.value` | `"e"` | `"eȀf"` | - |

## Values expected, and none read

- `cast_to_top`: the engines give up: operations nested more than 1024 deep
- `debug_array_user_eof_exception`: does not match: at byte 7, in array_of_cats/2/chirp: the end comes too soon: 1 byte wanted, 0 left
- `repeat_n_term_bytes`: does not match: at byte 11, in records3, after records3/1: a repetition does not move: an element takes no byte

## Errors expected, none given

None.

## Errors expected and given

| Specification | Error | Why there is no match |
|---|---|---|
| `default_endian_expr_exception` | `UndecidedEndiannessError` | at byte 22, in docs/2/main: 0 is not one of the values allowed |
| `eof_exception_bits_be` | `EndOfStreamError: requested 3 bytes, but only 2 bytes available` | at byte 0, in fail_bits: the end comes too soon: 4 bytes wanted, 3 left |
| `eof_exception_bits_be2` | `EndOfStreamError: requested 3 bytes, but only 2 bytes available` | at byte 1, in fail_bits: the end comes too soon: 3 bytes wanted, 2 left |
| `eof_exception_bits_le` | `EndOfStreamError: requested 3 bytes, but only 2 bytes available` | at byte 0, in fail_bits: the end comes too soon: 4 bytes wanted, 3 left |
| `eof_exception_bits_le2` | `EndOfStreamError: requested 3 bytes, but only 2 bytes available` | at byte 1, in fail_bits: the end comes too soon: 3 bytes wanted, 2 left |
| `eof_exception_bytes` | `EndOfStreamError: requested 13 bytes, but only 12 bytes available` | at byte 0, in buf: the end comes too soon: 13 bytes wanted, 12 left |
| `eof_exception_sized` | `EndOfStreamError: requested 13 bytes, but only 12 bytes available` | at byte 0, in buf: the end comes too soon: 13 bytes wanted, 12 left |
| `eof_exception_switch_user` | `EndOfStreamError: requested 2 bytes, but only 0 bytes available` | at byte 2, in data/val: the end comes too soon: 2 bytes wanted, 0 left |
| `eof_exception_u4` | `EndOfStreamError: requested 4 bytes, but only 3 bytes available` | at byte 9, in fail_int: the end comes too soon: 4 bytes wanted, 3 left |
| `eos_exception_bytes` | `EndOfStreamError: requested 7 bytes, but only 6 bytes available` | at byte 0, in envelope/buf: the end comes too soon: 7 bytes wanted, 6 left |
| `eos_exception_sized` | `EndOfStreamError: requested 7 bytes, but only 6 bytes available` | at byte 0, in envelope/buf: the end comes too soon: 7 bytes wanted, 6 left |
| `eos_exception_u4` | `EndOfStreamError: requested 4 bytes, but only 3 bytes available` | at byte 3, in envelope/fail_int: the end comes too soon: 4 bytes wanted, 3 left |
| `valid_fail_anyof_int` | `ValidationNotAnyOfError<u1>` | at byte 1, after foo: a check does not hold |
| `valid_fail_contents` | `ValidationNotEqualError<bytes>` | at byte 0, in foo: expected the bytes 51 41 ("QA"), found 50 41 ("PA") |
| `valid_fail_eq_bytes` | `ValidationNotEqualError<bytes>` | at byte 0: expected the bytes 51 41 ("QA"), found 50 41 ("PA") |
| `valid_fail_eq_int` | `ValidationNotEqualError<u1>` | at byte 1, after foo: a check does not hold |
| `valid_fail_eq_str` | `ValidationNotEqualError<str>` | at byte 0: expected the bytes 42 41 43 4b ("BACK"), found 50 41 43 4b ("PACK") |
| `valid_fail_expr` | `ValidationExprError<s2>` | at byte 3, after bar: a check does not hold |
| `valid_fail_in_enum` | `ValidationNotInEnumError<s4>` | at byte 4, after foo: 7 is not one of the values allowed |
| `valid_fail_inst` | `ValidationNotEqualError<u1>` | at byte 6, after inst: a check does not hold |
| `valid_fail_max_int` | `ValidationGreaterThanError<u1>` | at byte 1, after foo: a check does not hold |
| `valid_fail_min_int` | `ValidationLessThanError<u1>` | at byte 1, after foo: a check does not hold |
| `valid_fail_range_int` | `ValidationGreaterThanError<u1>` | at byte 1, after foo: a check does not hold |
| `valid_fail_repeat_anyof_int` | `ValidationNotAnyOfError<u1>` | at byte 7, in foo, after foo/6: a check does not hold |
| `valid_fail_repeat_contents` | `ValidationNotEqualError<bytes>` | at byte 8, in foo/2: expected the bytes 12 34 56 78, found 00 12 34 56; or at byte 8, in foo, after foo/1: 4 bytes left where the end should be |
| `valid_fail_repeat_eq_int` | `ValidationNotEqualError<u4>` | at byte 12, in foo, after foo/2: a check does not hold |
| `valid_fail_repeat_expr` | `ValidationExprError<bytes>` | at byte 12, in foo, after foo/2: a check does not hold |
| `valid_fail_repeat_inst` | `ValidationNotEqualError<u4>` | at byte 12, in inst, after inst/2: a check does not hold |
| `valid_fail_repeat_max_int` | `ValidationGreaterThanError<u1>` | at byte 3, in foo, after foo/2: a check does not hold |
| `valid_fail_repeat_min_int` | `ValidationLessThanError<s1>` | at byte 7, in foo, after foo/6: a check does not hold |

## Asserts that are not judged

| What is not evaluated | Specifications | Asserts |
|---|---:|---:|
| `text in IBM437, which trame gives as bytes` | 3 | 5 |
| `text in SJIS, which trame gives as bytes` | 3 | 4 |
| `instance that the parser leaves unread` | 2 | 4 |
| `size of a type` | 2 | 2 |
| `` evaluator: no `to_s` on array `` | 1 | 3 |
| `` stream (`_io`) `` | 1 | 3 |
| `cast to switch_manual_int_size_eos::chunk::chunk_body::chunk_meta` | 1 | 2 |
| `cast to switch_manual_int_size_eos::chunk::chunk_body::chunk_dir` | 1 | 1 |
| `` evaluator: `<=` does not apply to bytes and array `` | 1 | 1 |
| `` evaluator: `<` does not apply to bytes and array `` | 1 | 1 |
| `` evaluator: `>=` does not apply to bytes and array `` | 1 | 1 |
| `` evaluator: `>` does not apply to array and bytes `` | 1 | 1 |
| `` evaluator: `>` does not apply to bytes and array `` | 1 | 1 |

## Computed values that no engine works out

| Construct | Specifications | Asserts |
|---|---:|---:|
| `expr/a computed value compared with a string` | 8 | 27 |
| `expr/float` | 6 | 20 |
| `expr/method: to_i` | 4 | 7 |
| `expr/element of an array` | 3 | 7 |
| `expr/method: size` | 3 | 5 |
| `expr/method: length` | 3 | 4 |
| `encoding/IBM437` | 3 | 3 |
| `encoding/SJIS` | 3 | 3 |
| `expr/method: to_s` | 3 | 3 |
| `expr/string: length` | 3 | 3 |
| `expr/method: substring` | 2 | 8 |
| `expr/a float as a value` | 2 | 7 |
| `expr/order of a string` | 2 | 7 |
| `expr/method: max` | 2 | 5 |
| `expr/method: first` | 2 | 4 |
| `expr/method: last` | 2 | 4 |
| `expr/method: min` | 2 | 4 |
| `expr/_sizeof of what has no fixed size` | 2 | 2 |
| `expr/method: reverse` | 2 | 2 |
| `expr/a computed value compared with bytes` | 1 | 7 |
| `expr/order of bytes` | 1 | 6 |
| `expr/array: max` | 1 | 3 |
| `expr/array: min` | 1 | 3 |
| `expr/cast to a type that is not found` | 1 | 3 |
| `expr/field that is not read yet` | 1 | 3 |
| `expr/method: _io` | 1 | 3 |
| `enum/value not found` | 1 | 2 |
| `expr/bytes compared with no constant` | 1 | 2 |
| `expr/bytes: last` | 1 | 2 |
| `expr/bytes: max` | 1 | 2 |
| `expr/element that is a float` | 1 | 2 |
| `expr/element that is a string` | 1 | 2 |
| `expr/_parent of a root` | 1 | 1 |
| `expr/a string compared with no constant` | 1 | 1 |
| `expr/a structure as a value` | 1 | 1 |
| `expr/array` | 1 | 1 |
| `expr/bytes: first` | 1 | 1 |
| `expr/bytes: min` | 1 | 1 |
| `expr/bytes: size` | 1 | 1 |
| `expr/cast to bytes` | 1 | 1 |
| `expr/element of bytes` | 1 | 1 |
| `expr/member of a parameter` | 1 | 1 |
| `expr/string` | 1 | 1 |
| `expr/string: reverse` | 1 | 1 |
| `expr/string: to_i` | 1 | 1 |

## Specifications

"By the evaluator alone" counts the asserts that hold on a computed value
that the engines do not confirm, for the constructs named after.

| Specification | Outcome | Asserts that hold | By the evaluator alone | Why |
|---|---|---:|---:|---|
| `bcd_user_type_be` | passes | 6 of 6 | 3 | `expr/a computed value compared with a string` |
| `bcd_user_type_le` | passes | 6 of 6 | 3 | `expr/a computed value compared with a string` |
| `bits_byte_aligned` | passes | 12 of 12 | 0 |  |
| `bits_byte_aligned_eof_be` | passes | 2 of 2 | 0 |  |
| `bits_byte_aligned_eof_le` | passes | 2 of 2 | 0 |  |
| `bits_enum` | passes | 3 of 3 | 0 |  |
| `bits_seq_endian_combo` | passes | 8 of 8 | 0 |  |
| `bits_shift_by_b32_le` | passes | 2 of 2 | 0 |  |
| `bits_shift_by_b64_le` | passes | 2 of 2 | 0 |  |
| `bits_signed_res_b32_be` | passes | 1 of 1 | 0 |  |
| `bits_signed_res_b32_le` | passes | 1 of 1 | 0 |  |
| `bits_signed_shift_b32_le` | passes | 2 of 2 | 0 |  |
| `bits_signed_shift_b64_le` | passes | 2 of 2 | 0 |  |
| `bits_simple` | passes | 14 of 14 | 0 |  |
| `bits_simple_le` | passes | 14 of 14 | 0 |  |
| `bits_unaligned_b32_be` | passes | 3 of 3 | 0 |  |
| `bits_unaligned_b32_le` | passes | 3 of 3 | 0 |  |
| `bits_unaligned_b64_be` | refused | - | 0 | `bits/over more than eight bytes` |
| `bits_unaligned_b64_le` | refused | - | 0 | `bits/over more than eight bytes` |
| `buffered_struct` | passes | 7 of 7 | 0 |  |
| `bytes_eos_pad_term` | passes | 4 of 4 | 0 |  |
| `bytes_pad_term` | passes | 4 of 4 | 0 |  |
| `bytes_pad_term_empty` | passes | 4 of 4 | 0 |  |
| `bytes_pad_term_equal` | fails | 3 of 4 | 0 |  |
| `bytes_pad_term_roundtrip` | passes | 4 of 4 | 0 |  |
| `bytes_pad_term_zero_size` | passes | 4 of 4 | 0 |  |
| `cast_nested` | passes | 4 of 4 | 0 |  |
| `cast_to_top` | the engines give up | - | 0 |  |
| `combine_bool` | passes | 2 of 2 | 0 |  |
| `combine_bytes` | passes | 10 of 10 | 7 | `expr/a computed value compared with bytes` |
| `combine_enum` | passes | 3 of 3 | 0 |  |
| `combine_str` | not judged | 12 of 15 | 9 | `expr/a computed value compared with a string`, evaluator: no `to_s` on array |
| `debug_0` | passes | 5 of 5 | 0 |  |
| `debug_array_user` | passes | 5 of 5 | 0 |  |
| `debug_array_user_current_excluded` | passes | 3 of 3 | 0 |  |
| `debug_array_user_eof_exception` | does not match | - | 0 |  |
| `debug_enum_name` | passes | 4 of 4 | 0 |  |
| `debug_switch_user` | passes | 2 of 2 | 0 |  |
| `default_big_endian` | passes | 1 of 1 | 0 |  |
| `default_bit_endian_mod` | passes | 4 of 4 | 0 |  |
| `default_endian_expr_exception` | passes | - | 0 |  |
| `default_endian_expr_inherited` | passes | 15 of 15 | 0 |  |
| `default_endian_expr_is_be` | passes | 18 of 18 | 0 |  |
| `default_endian_expr_is_le` | passes | 12 of 12 | 0 |  |
| `default_endian_mod` | passes | 3 of 3 | 0 |  |
| `docstrings` | passes | - | 0 |  |
| `docstrings_docref` | passes | - | 0 |  |
| `docstrings_docref_multi` | passes | - | 0 |  |
| `enum_0` | passes | 2 of 2 | 0 |  |
| `enum_1` | passes | 2 of 2 | 0 |  |
| `enum_deep` | passes | 2 of 2 | 0 |  |
| `enum_deep_literals` | passes | 2 of 2 | 0 |  |
| `enum_fancy` | passes | 2 of 2 | 0 |  |
| `enum_if` | passes | 7 of 7 | 0 |  |
| `enum_import_literals` | passes | 3 of 3 | 0 |  |
| `enum_import_seq` | passes | 2 of 2 | 0 |  |
| `enum_int_range_s` | passes | 3 of 3 | 0 |  |
| `enum_int_range_u` | passes | 2 of 2 | 0 |  |
| `enum_invalid` | passes | 2 of 2 | 0 |  |
| `enum_long_range_s` | passes | 7 of 7 | 0 |  |
| `enum_long_range_u` | passes | 4 of 4 | 0 |  |
| `enum_negative` | passes | 2 of 2 | 0 |  |
| `enum_of_value_inst` | passes | 4 of 4 | 0 |  |
| `enum_to_i` | passes | 8 of 8 | 1 | `expr/method: to_i` |
| `enum_to_i_class_border_1` | not judged | 2 of 3 | 0 | instance that the parser leaves unread |
| `enum_to_i_invalid` | passes | 8 of 8 | 1 | `expr/method: to_i` |
| `eof_exception_bits_be` | passes | - | 0 |  |
| `eof_exception_bits_be2` | passes | - | 0 |  |
| `eof_exception_bits_le` | passes | - | 0 |  |
| `eof_exception_bits_le2` | passes | - | 0 |  |
| `eof_exception_bytes` | passes | - | 0 |  |
| `eof_exception_sized` | passes | - | 0 |  |
| `eof_exception_switch_user` | passes | - | 0 |  |
| `eof_exception_u4` | passes | - | 0 |  |
| `eos_exception_bytes` | passes | - | 0 |  |
| `eos_exception_sized` | passes | - | 0 |  |
| `eos_exception_u4` | passes | - | 0 |  |
| `expr_0` | passes | 2 of 2 | 1 | `expr/a computed value compared with a string` |
| `expr_1` | passes | 4 of 4 | 1 | `expr/string: length` |
| `expr_2` | passes | 17 of 17 | 1 | `expr/string: length` |
| `expr_3` | passes | 12 of 12 | 7 | `expr/a computed value compared with a string`, `expr/order of a string` |
| `expr_array` | passes | 15 of 15 | 10 | `expr/array: max`, `expr/array: min`, `expr/element that is a float`, `expr/element that is a string`, `expr/float` |
| `expr_bits` | passes | 10 of 10 | 0 |  |
| `expr_bytes_cmp` | not judged | 5 of 10 | 3 | `expr/bytes compared with no constant`, `expr/order of bytes`, evaluator: `<=` does not apply to bytes and array, evaluator: `<` does not apply to bytes and array, evaluator: `>=` does not apply to bytes and array, evaluator: `>` does not apply to array and bytes, evaluator: `>` does not apply to bytes and array |
| `expr_bytes_non_literal` | passes | 3 of 3 | 3 | `expr/cast to bytes`, `expr/element of an array` |
| `expr_bytes_ops` | passes | 16 of 16 | 16 | `expr/bytes: first`, `expr/bytes: last`, `expr/bytes: max`, `expr/bytes: min`, `expr/bytes: size`, `expr/element of an array`, `expr/element of bytes`, `expr/method: first`, `expr/method: last`, `expr/method: max`, `expr/method: min`, `expr/method: size` |
| `expr_calc_array_ops` | passes | 18 of 18 | 18 | `expr/element of an array`, `expr/float`, `expr/method: first`, `expr/method: last`, `expr/method: max`, `expr/method: min`, `expr/method: size` |
| `expr_enum` | passes | 3 of 3 | 0 |  |
| `expr_fstring_0` | refused | - | 0 | `attr/value` |
| `expr_if_int_eq` | passes | 10 of 10 | 0 |  |
| `expr_if_int_ops` | refused | - | 0 | `process/xor` |
| `expr_int_div` | passes | 6 of 6 | 0 |  |
| `expr_io_eof` | passes | 4 of 4 | 0 |  |
| `expr_io_eof_bits` | refused | - | 0 | `bits/under a condition` |
| `expr_io_pos` | passes | 6 of 6 | 0 |  |
| `expr_io_pos_bits` | refused | - | 0 | `bits/under a condition` |
| `expr_io_ternary` | not judged | 0 of 3 | 0 | stream (`_io`) |
| `expr_mod` | passes | 6 of 6 | 0 |  |
| `expr_ops_parens` | passes | 9 of 9 | 6 | `expr/float`, `expr/method: length`, `expr/method: reverse`, `expr/method: substring`, `expr/method: to_s`, `expr/string` |
| `expr_sizeof_type_0` | passes | 1 of 1 | 0 |  |
| `expr_sizeof_type_1` | passes | 2 of 2 | 0 |  |
| `expr_sizeof_value_0` | not judged | 4 of 5 | 0 | size of a type |
| `expr_sizeof_value_sized` | not judged | 4 of 5 | 0 | size of a type |
| `expr_str_encodings` | not judged | 2 of 7 | 0 | text in IBM437, which trame gives as bytes, text in SJIS, which trame gives as bytes |
| `expr_str_ops` | passes | 18 of 18 | 17 | `expr/a computed value compared with a string`, `expr/method: length`, `expr/method: reverse`, `expr/method: substring`, `expr/method: to_i`, `expr/string: length`, `expr/string: reverse`, `expr/string: to_i` |
| `expr_to_i_trailing` | passes | 3 of 3 | 1 | `expr/method: to_i` |
| `fixed_contents` | passes | - | 0 |  |
| `fixed_struct` | passes | 20 of 20 | 0 |  |
| `float_to_i` | passes | 13 of 13 | 9 | `expr/a float as a value`, `expr/float` |
| `floating_points` | passes | 8 of 8 | 3 | `expr/a float as a value`, `expr/float` |
| `hello_world` | passes | 1 of 1 | 0 |  |
| `if_instances` | passes | 1 of 1 | 0 |  |
| `if_struct` | passes | 10 of 10 | 0 |  |
| `if_values` | passes | 6 of 6 | 0 |  |
| `imports0` | passes | 3 of 3 | 0 |  |
| `imports_abs` | refused | - | 0 | `import/not found` |
| `imports_abs_abs` | passes | 3 of 3 | 0 |  |
| `imports_abs_rel` | passes | 3 of 3 | 0 |  |
| `imports_cast_to_imported` | refused | - | 0 | `expr/a structure as a value` |
| `imports_cast_to_imported2` | refused | - | 0 | `expr/a structure as a value` |
| `imports_circular_a` | passes | 5 of 5 | 0 |  |
| `imports_params_def_array_usertype_imported` | refused | - | 0 | `expr/an array as a value` |
| `imports_params_def_enum_imported` | passes | 4 of 4 | 2 | `enum/value not found` |
| `imports_params_def_usertype_imported` | refused | - | 0 | `expr/a structure as a value` |
| `imports_rel_1` | passes | 3 of 3 | 0 |  |
| `index_sizes` | passes | 7 of 7 | 0 |  |
| `index_to_param_eos` | passes | 7 of 7 | 0 |  |
| `index_to_param_expr` | passes | 7 of 7 | 0 |  |
| `index_to_param_until` | passes | 7 of 7 | 0 |  |
| `instance_in_repeat_expr` | passes | 5 of 5 | 0 |  |
| `instance_in_repeat_until` | passes | 6 of 6 | 0 |  |
| `instance_in_sized` | passes | 10 of 10 | 0 |  |
| `instance_io_user` | not judged | 1 of 4 | 0 | instance that the parser leaves unread |
| `instance_io_user_earlier` | refused | - | 0 | `instance/io that is not the stream of a structure` |
| `instance_std` | passes | 1 of 1 | 0 |  |
| `instance_std_array` | passes | 7 of 7 | 0 |  |
| `instance_user_array` | passes | 10 of 10 | 0 |  |
| `integers` | passes | 20 of 20 | 0 |  |
| `integers_double_overflow` | passes | 8 of 8 | 0 |  |
| `integers_min_max` | passes | 28 of 28 | 0 |  |
| `io_local_var` | refused | - | 0 | `expr/stream of a structure, other than its size` |
| `js_signed_right_shift` | passes | 2 of 2 | 0 |  |
| `meta_tags` | passes | - | 0 |  |
| `meta_xref` | passes | - | 0 |  |
| `multiple_use` | passes | 2 of 2 | 0 |  |
| `name_clash_import_vs_inst` | passes | 2 of 2 | 0 |  |
| `nav_parent` | passes | 5 of 5 | 0 |  |
| `nav_parent2` | passes | 10 of 10 | 0 |  |
| `nav_parent3` | passes | 10 of 10 | 0 |  |
| `nav_parent_false` | refused | - | 0 | `attr/parent`, `expr/name not found` |
| `nav_parent_false2` | refused | - | 0 | `attr/parent` |
| `nav_parent_override` | refused | - | 0 | `attr/parent`, `expr/name not found` |
| `nav_parent_recursive` | passes | 4 of 4 | 1 | `expr/_parent of a root` |
| `nav_parent_switch` | passes | 3 of 3 | 0 |  |
| `nav_parent_switch_cast` | passes | 3 of 3 | 0 |  |
| `nav_parent_vs_value_inst` | passes | 1 of 1 | 0 |  |
| `nav_root` | passes | 5 of 5 | 0 |  |
| `nav_root_recursive` | fails | 3 of 4 | 0 |  |
| `nested_same_name` | passes | 2 of 2 | 0 |  |
| `nested_same_name2` | passes | 5 of 5 | 0 |  |
| `nested_type_param` | passes | 2 of 2 | 0 |  |
| `nested_types` | passes | 3 of 3 | 0 |  |
| `nested_types2` | passes | 7 of 7 | 0 |  |
| `nested_types3` | passes | 5 of 5 | 0 |  |
| `nested_types_import` | passes | 11 of 11 | 0 |  |
| `non_standard` | passes | 1 of 1 | 0 |  |
| `opaque_external_type` | refused | - | 0 | `type/not found` |
| `optional_id` | passes | - | 0 |  |
| `params_call` | passes | 3 of 3 | 0 |  |
| `params_call_extra_parens` | passes | 1 of 1 | 0 |  |
| `params_enum` | passes | 2 of 2 | 0 |  |
| `params_pass_array_int` | refused | - | 0 | `expr/an array as a value`, `expr/cast to an array` |
| `params_pass_array_io` | refused | - | 0 | `expr/array`, `expr/element of a parameter` |
| `params_pass_array_str` | refused | - | 0 | `expr/an array as a value`, `expr/array` |
| `params_pass_array_struct` | refused | - | 0 | `expr/array` |
| `params_pass_array_usertype` | refused | - | 0 | `expr/an array as a value`, `expr/element of a parameter` |
| `params_pass_bool` | passes | 14 of 14 | 0 |  |
| `params_pass_io` | refused | - | 0 | `expr/a stream as a value`, `expr/member of a parameter`, `expr/stream of a structure, other than its size` |
| `params_pass_struct` | refused | - | 0 | `expr/a structure as a value`, `expr/parameter that is not an integer` |
| `params_pass_usertype` | refused | - | 0 | `expr/a structure as a value`, `expr/member of a parameter` |
| `position_abs` | passes | 2 of 2 | 0 |  |
| `position_in_seq` | passes | 1 of 1 | 0 |  |
| `position_to_end` | passes | 2 of 2 | 0 |  |
| `process_bytes_pad_term` | refused | - | 0 | `process/xor` |
| `process_coerce_bytes` | refused | - | 0 | `process/xor` |
| `process_coerce_switch` | refused | - | 0 | `process/xor` |
| `process_coerce_usertype1` | refused | - | 0 | `process/xor` |
| `process_coerce_usertype2` | refused | - | 0 | `process/xor` |
| `process_custom` | refused | - | 0 | `process/custom` |
| `process_custom_no_args` | refused | - | 0 | `process/custom` |
| `process_repeat_bytes` | refused | - | 0 | `process/xor` |
| `process_repeat_usertype` | refused | - | 0 | `process/xor` |
| `process_repeat_usertype_dynarg_custom` | refused | - | 0 | `process/custom` |
| `process_repeat_usertype_dynarg_rotate` | refused | - | 0 | `process/rol`, `process/ror` |
| `process_repeat_usertype_dynarg_xor` | refused | - | 0 | `process/xor` |
| `process_rotate` | refused | - | 0 | `process/rol`, `process/ror` |
| `process_struct_pad_term` | refused | - | 0 | `attr/terminator or padding around a structure`, `process/xor` |
| `process_term_struct` | refused | - | 0 | `attr/structure up to a terminator`, `process/custom` |
| `process_to_user` | refused | - | 0 | `process/rol` |
| `process_xor4_const` | refused | - | 0 | `process/xor` |
| `process_xor4_value` | refused | - | 0 | `process/xor` |
| `process_xor_const` | refused | - | 0 | `process/xor` |
| `process_xor_value` | refused | - | 0 | `process/xor` |
| `recursive_one` | passes | 4 of 4 | 0 |  |
| `repeat_eos_bits_b1` | refused | - | 0 | `bits/repeated` |
| `repeat_eos_bits_b4` | refused | - | 0 | `bits/repeated` |
| `repeat_eos_bytes` | passes | 4 of 4 | 0 |  |
| `repeat_eos_bytes_pad` | passes | 4 of 4 | 0 |  |
| `repeat_eos_bytes_pad_term` | passes | 4 of 4 | 0 |  |
| `repeat_eos_struct` | passes | 5 of 5 | 0 |  |
| `repeat_eos_term_bytes` | passes | 3 of 3 | 0 |  |
| `repeat_eos_term_struct` | refused | - | 0 | `attr/structure up to a terminator` |
| `repeat_eos_u4` | passes | 5 of 5 | 0 |  |
| `repeat_n_bytes` | passes | 4 of 4 | 0 |  |
| `repeat_n_bytes_pad` | passes | 4 of 4 | 0 |  |
| `repeat_n_bytes_pad_term` | passes | 4 of 4 | 0 |  |
| `repeat_n_struct` | passes | 5 of 5 | 0 |  |
| `repeat_n_strz` | passes | 2 of 2 | 0 |  |
| `repeat_n_strz_double` | passes | 3 of 3 | 0 |  |
| `repeat_n_term_bytes` | does not match | - | 0 |  |
| `repeat_n_term_struct` | refused | - | 0 | `attr/structure up to a terminator` |
| `repeat_until_bytes` | refused | - | 0 | `expr/element of bytes` |
| `repeat_until_bytes_pad` | refused | - | 0 | `expr/bytes: length` |
| `repeat_until_bytes_pad_term` | passes | 4 of 4 | 0 |  |
| `repeat_until_calc_array_type` | passes | 7 of 7 | 0 |  |
| `repeat_until_complex` | passes | 15 of 15 | 0 |  |
| `repeat_until_s4` | passes | 2 of 2 | 0 |  |
| `repeat_until_sized` | passes | 7 of 7 | 0 |  |
| `repeat_until_term_bytes` | refused | - | 0 | `expr/bytes compared with no constant`, `expr/bytes: length` |
| `repeat_until_term_struct` | refused | - | 0 | `attr/structure up to a terminator`, `expr/bytes as a value`, `expr/bytes: length` |
| `str_encodings` | not judged | 2 of 4 | 0 | text in IBM437, which trame gives as bytes, text in SJIS, which trame gives as bytes |
| `str_encodings_default` | not judged | 2 of 4 | 0 | text in IBM437, which trame gives as bytes, text in SJIS, which trame gives as bytes |
| `str_encodings_escaping_enc` | passes | - | 0 |  |
| `str_encodings_escaping_to_s` | passes | - | 0 |  |
| `str_encodings_utf16` | passes | 6 of 6 | 0 |  |
| `str_eos` | passes | 1 of 1 | 0 |  |
| `str_eos_pad_term` | passes | 4 of 4 | 0 |  |
| `str_eos_pad_term_empty` | passes | 4 of 4 | 0 |  |
| `str_eos_pad_term_equal` | fails | 3 of 4 | 0 |  |
| `str_literals2` | passes | 4 of 4 | 4 | `expr/a computed value compared with a string` |
| `str_literals_latin1` | passes | 1 of 1 | 0 |  |
| `str_pad_term` | passes | 4 of 4 | 0 |  |
| `str_pad_term_empty` | passes | 4 of 4 | 0 |  |
| `str_pad_term_equal` | fails | 3 of 4 | 0 |  |
| `str_pad_term_roundtrip` | passes | 4 of 4 | 0 |  |
| `str_pad_term_utf16` | fails | 0 of 3 | 0 |  |
| `str_pad_term_zero_size` | passes | 4 of 4 | 0 |  |
| `struct_pad_term` | refused | - | 0 | `attr/terminator or padding around a structure` |
| `struct_pad_term_equal` | refused | - | 0 | `attr/terminator or padding around a structure` |
| `switch_bytearray` | passes | 9 of 9 | 0 |  |
| `switch_else_only` | refused | - | 0 | `expr/bytes as a value` |
| `switch_integers` | passes | 9 of 9 | 0 |  |
| `switch_integers2` | passes | 5 of 5 | 1 | `expr/method: to_s` |
| `switch_manual_enum` | passes | 9 of 9 | 0 |  |
| `switch_manual_enum_invalid` | passes | 5 of 5 | 0 |  |
| `switch_manual_enum_invalid_else` | passes | 5 of 5 | 0 |  |
| `switch_manual_int` | passes | 9 of 9 | 0 |  |
| `switch_manual_int_else` | passes | 9 of 9 | 0 |  |
| `switch_manual_int_size` | passes | 10 of 10 | 0 |  |
| `switch_manual_int_size_else` | passes | 10 of 10 | 0 |  |
| `switch_manual_int_size_eos` | not judged | 7 of 10 | 0 | cast to switch_manual_int_size_eos::chunk::chunk_body::chunk_dir, cast to switch_manual_int_size_eos::chunk::chunk_body::chunk_meta |
| `switch_manual_str` | passes | 9 of 9 | 0 |  |
| `switch_manual_str_else` | passes | 9 of 9 | 0 |  |
| `switch_multi_bool_ops` | passes | 9 of 9 | 0 |  |
| `switch_repeat_expr` | passes | 7 of 7 | 0 |  |
| `switch_repeat_expr_invalid` | passes | 7 of 7 | 0 |  |
| `term_bytes` | passes | 3 of 3 | 0 |  |
| `term_bytes2` | passes | 3 of 3 | 0 |  |
| `term_bytes3` | passes | 3 of 3 | 0 |  |
| `term_bytes4` | passes | 3 of 3 | 0 |  |
| `term_struct` | refused | - | 0 | `attr/structure up to a terminator` |
| `term_struct2` | refused | - | 0 | `attr/structure up to a terminator` |
| `term_struct3` | refused | - | 0 | `attr/structure up to a terminator` |
| `term_struct4` | refused | - | 0 | `attr/structure up to a terminator` |
| `term_strz` | passes | 3 of 3 | 0 |  |
| `term_strz2` | passes | 3 of 3 | 0 |  |
| `term_strz3` | passes | 3 of 3 | 0 |  |
| `term_strz4` | passes | 3 of 3 | 0 |  |
| `term_strz_utf16_v1` | fails | 0 of 4 | 0 |  |
| `term_strz_utf16_v2` | fails | 0 of 3 | 0 |  |
| `term_strz_utf16_v3` | fails | 2 of 4 | 0 |  |
| `term_strz_utf16_v4` | fails | 0 of 3 | 0 |  |
| `term_u1_val` | passes | 2 of 2 | 0 |  |
| `ts_packet_header` | passes | 7 of 7 | 0 |  |
| `type_int_unary_op` | passes | 4 of 4 | 0 |  |
| `type_ternary` | refused | - | 0 | `process/xor` |
| `type_ternary_2nd_falsy` | passes | 13 of 13 | 7 | `expr/a computed value compared with a string`, `expr/float`, `expr/method: length`, `expr/method: size` |
| `type_ternary_opaque` | refused | - | 0 | `process/xor`, `type/not found` |
| `user_type` | passes | 2 of 2 | 0 |  |
| `valid_eq_str_encodings` | refused | - | 0 | `encoding/IBM437`, `encoding/SJIS` |
| `valid_fail_anyof_int` | passes | - | 0 |  |
| `valid_fail_contents` | passes | - | 0 |  |
| `valid_fail_contents_inst` | refused | - | 0 | `expr/bytes: size` |
| `valid_fail_eq_bytes` | passes | - | 0 |  |
| `valid_fail_eq_int` | passes | - | 0 |  |
| `valid_fail_eq_str` | passes | - | 0 |  |
| `valid_fail_expr` | passes | - | 0 |  |
| `valid_fail_in_enum` | passes | - | 0 |  |
| `valid_fail_inst` | passes | - | 0 |  |
| `valid_fail_max_int` | passes | - | 0 |  |
| `valid_fail_min_int` | passes | - | 0 |  |
| `valid_fail_range_bytes` | refused | - | 0 | `valid/min or max on bytes` |
| `valid_fail_range_float` | refused | - | 0 | `valid/on a float` |
| `valid_fail_range_int` | passes | - | 0 |  |
| `valid_fail_range_str` | refused | - | 0 | `valid/min or max on a string` |
| `valid_fail_repeat_anyof_int` | passes | - | 0 |  |
| `valid_fail_repeat_contents` | passes | - | 0 |  |
| `valid_fail_repeat_eq_int` | passes | - | 0 |  |
| `valid_fail_repeat_expr` | passes | - | 0 |  |
| `valid_fail_repeat_inst` | passes | - | 0 |  |
| `valid_fail_repeat_max_int` | passes | - | 0 |  |
| `valid_fail_repeat_min_int` | passes | - | 0 |  |
| `valid_long` | passes | - | 0 |  |
| `valid_not_parsed_if` | passes | - | 0 |  |
| `valid_optional_id` | passes | - | 0 |  |
| `valid_short` | passes | - | 0 |  |
| `valid_switch` | passes | - | 0 |  |
| `yaml_ints` | passes | 4 of 4 | 0 |  |
| `zlib_surrounded` | refused | - | 0 | `process/zlib` |
| `zlib_with_header_78` | refused | - | 0 | `process/zlib` |
