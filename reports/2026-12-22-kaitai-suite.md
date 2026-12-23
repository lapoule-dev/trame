# The values Kaitai's test suite expects, found by trame

Date: 2026-12-22. Brief, section 11.1, step 2, the third level: a
description of Kaitai is not only imported and lowered, the values its
test suite states for it are found. The suite has 320 specifications, each
a description, a file of bytes, and asserts: an expression on what was
read, and the value it must have, or the error that must come.

## Reproduce

```sh
git submodule update --init kaitai/tests
git submodule update --init kaitai/formats
cargo run --release -p trame-bench --bin suite -- -I kaitai/formats \
  kaitai/tests https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-suite-output.md
```

The run is deterministic and takes no seed or budget: two runs give the
same bytes. It ends with 1, since not every specification passes. Every figure below
comes from [`2026-12-22-kaitai-suite-output.md`](2026-12-22-kaitai-suite-output.md),
the unedited output.

## How it judges

Both engines read the bytes. What is judged is the data trame writes, the
JSON a user gets, walked beside the model of the description, which says
what the JSON does not: text from bytes, the name of an enum, the type of
a structure. Both sides of an assert are expressions of Kaitai's language,
read by trame's own parser of expressions.

No engine finds a computed instance. The evaluator of expressions works
it out, for the data as for the judge, which also compares it with what
the data says. So that it does not only test itself, the engines are
asked too: a description put around the one that is judged reads its
first structure, then one more field, which matches only when the two
sides are equal. The description that is judged is left as it is, so
that `_root`, `_parent`, the size of a type and a cast mean there what
they mean without the question (brief, section 14, point 62). That can
be asked for 305 of the 333 asserts concerned; for the others the
output names the construct that stops the lowering.

Where an error is expected, the specification passes when both engines
say that the bytes do not match. The output prints trame's reason beside
the error expected: the 33 were read, and each reason fits.

Four descriptions decode bytes with a function that Kaitai's users write
beside the parser. The judge gives its own, in
`crates/trame-bench/src/suite/functions.rs`, written from what the
specifications expect.

## Result

| Outcome | Specifications |
|---|---:|
| passes | 312 |
| refused: the description is not lowered | 2 |
| not judged: what could be judged holds, an assert could not be | 4 |
| fails | 0 |
| values expected, and the bytes do not match | 1 |
| the engines give up | 1 |
| the engines disagree | 0 |
| an error expected, and none given | 0 |

Of the 1 405 asserts on bytes that were read, 1 393 hold. Of the 312 that
pass, 278 pass on values and 34 on an error expected.

The first measure gave 228: `repeat_n_term_bytes` did not match, a
repetition whose element takes no byte being refused as one that does
not move. Kaitai reads it, and so does trame since a run has a bound on
its work (brief, section 14, point 48). Two more pass since every
description of the suite is read (point 49): `imports_abs`, which
imports from the gallery, given to the command with `-I`; and
`expr_fstring_0`, whose seven strings with values inside are worked out
by the evaluator alone, no engine having them. Sixteen more pass since
terminators and padding are read as the suite says (point 50): eight
that failed, and eight that were refused, a structure being read up to
a terminator or in bytes that a terminator or padding cuts. Six more
pass since a bit field is lowered wherever it stands (point 51): under
a condition, repeated, and over nine bytes. Eighteen more pass since
bytes are decoded before they are read (point 57): the sixteen of
`process` that name `xor`, `rol`, `ror` or `zlib`, and two that a
`process` in their description alone stopped, `expr_if_int_ops` and
`type_ternary`. Two more of `process` are judged in part and all that
is judged holds, 9 asserts of 16: the rest read an instance in the
stream of another structure, which a plan does not do. Six more pass
since the `parent` key is read and `min` and `max` hold on bytes,
strings and floats (point 58): `nav_parent_false`, `nav_parent_false2`,
`nav_parent_override`, and the three `valid_fail_range` of bytes, of a
string and of a float, where trame says, as expected, that the bytes
do not match. Three more pass since the question is asked from around
the description (point 62), and they were faults of the judge, not of
what it judged: `nav_root_recursive`, which failed because the copy
the judge made was a root of its own, and `expr_sizeof_value_0` and
`expr_sizeof_value_sized`, not judged because the field the judge added
took its fixed size from the first type. No specification fails any
more. Two more pass since the stream of an instance may be taken by a
condition and a member is asked of one of two things (point 65):
`instance_io_user_earlier`, which was refused, 16 asserts of 16, and
`expr_io_ternary`, which was not judged, 3 of 3. The first says what
`_io` is inside an instance read in another stream: the stream of the
type that has the instance. One more passes since a structure is
handed what is read after it (point 66): `instance_io_user`, 4 asserts
of 4, where three were not judged for an instance left unread. Three
more pass since text in the code pages 437 and 932 is given as text
and compared with a constant (point 71): `str_encodings` and
`str_encodings_default`, each not judged for two asserts of four whose
text trame gave as bytes, and `valid_eq_str_encodings`, which was
refused. Of `expr_str_encodings`, 6 asserts of 7 hold where 2 did,
and the seventh is not judged. Fourteen more pass since a structure,
a stream or an array is handed whole to a type, and the stream of a
structure says where it stands (point 73). Thirteen were refused:
the eight `params_pass_` specifications that hand a structure, a user
type, a stream or an array; `imports_cast_to_imported` and
`imports_cast_to_imported2`; `imports_params_def_usertype_imported`
and `imports_params_def_array_usertype_imported`; and `io_local_var`.
The fourteenth is `enum_to_i_class_border_1`, 3 asserts of 3, where
one was not judged for an instance left unread. Three of the fourteen,
`params_pass_array_int`, `params_pass_array_str` and
`params_pass_array_struct`, passed on the evaluator alone until arrays
were asked as values (point 76): the engines confirm them since.

Four more pass since what bytes and strings are asked for is a number
kept where the field is read (point 75): `repeat_until_bytes` and
`repeat_until_bytes_pad`, 4 asserts of 4 each, and
`valid_fail_contents_inst`, which gives the error expected, were
refused; `combine_str`, 15 asserts of 15, was not judged for three.
And the engines confirm 58 asserts more, 212 where 154: 17 of
`expr_str_ops`, 12 of `expr_bytes_ops`, 9 of `combine_str`, 4 each
of `combine_bytes`, `str_literals2` and `type_ternary_2nd_falsy`, 2
each of `expr_3` and `expr_bytes_cmp`, and one each of `expr_0`,
`expr_1`, `expr_2` and `expr_to_i_trailing`.

Five more pass since bytes and strings that are read are compared with
each other (point 78). Three were refused: `repeat_until_term_bytes`
and `repeat_until_term_struct`, 9 asserts of 9 each, and
`switch_else_only`, 3 of 3. Two were not judged for some of their
asserts: `expr_bytes_cmp`, 10 of 10, and `expr_str_encodings`, 7 of 7.
The engines confirm 93 asserts more, in three steps: 249 with arrays as
values (point 76), 287 with bytes and strings compared, 305 with floats
(point 80).

Three more pass since a `process` written outside the description is a
function in Rust (point 84): `process_custom`, 3 asserts of 3,
`process_custom_no_args`, 1 of 1, and `process_term_struct`, 3 of 3. A
fourth, `process_repeat_usertype_dynarg_custom`, is judged in part, 3
asserts of 5, as the two others that read an instance in the stream of
another structure.

## What fails, by cause

Two specifications contradict trame: one fault of trame, and one that
is not a fault. At the first measure there were eleven; the three
causes of the nine others are fixed, and kept in the table.

| Cause | Specifications | Whose |
|---|---|---|
| The padding was cut before the terminator was looked for. With the same byte as `terminator` and `pad-right`, and `include: true`, Kaitai keeps the terminator: it looks for it first. | `bytes_pad_term_equal`, `str_pad_term_equal`, `str_eos_pad_term_equal` | trame: fixed, all three pass |
| A string in UTF-16 with a terminator ended at one zero byte. It ends at two, at an even place: the low byte of U+0200 is zero. | `str_pad_term_utf16`, `term_strz_utf16_v1` to `_v4` | trame: fixed, all five pass |
| An instance of the first type's own type, read whether asked for or not, is read without end. Kaitai reads an instance when asked. | `cast_to_top` | trame (point 36: decided, to do) |
| `_root`, in a first type that reads itself, is the outermost structure. For trame each was its own root, and then the judge read a copy of the first type, which was a root of its own. | `nav_root_recursive` | trame: fixed, in the lowering (point 58) and in the judge (point 62); it passes |
| The data read before an error is expected (`ks-debug`). trame gives no data for a file that does not match. | `debug_array_user_eof_exception` | not a fault |

## What stands in the way

2 specifications are refused by the lowering, `opaque_external_type` and
`type_ternary_opaque`: each names a type that no description defines. No `process` is refused any more.

## What the suite says of readings taken without proof

- **Bit fields.** Everything agrees: both bit orders, enums, the
  alignment to the next byte, the end of the bytes (19 specifications
  at the first measure). A bit field is never signed. The six that were
  refused pass, and say what the lowering now does: in the middle of a
  byte `_io.pos` counts the byte begun; `_io.eof` does not hold while
  bits of the last byte are left; repeated bit fields are packed with no
  alignment between them; 64 bits that start inside a byte span nine.
- **Division.** The quotient is rounded down and the remainder has the
  sign of the divisor: -9837 / 13 is -757 and -9837 % 13 is 4. Both
  engines give that, by any divisor (brief, point 30).
- **What is not read.** A computed instance whose `if` does not hold is
  nothing, and stays nothing when another names it. So it is in the
  data (point 86). In a plan it is a number (point 22), which nothing
  shows.
- **Casts of a number to a type that cannot hold it.** The suite is
  silent: the reading of point 42 stays a reading.
- **Instances.** One whose `if` does not hold is not read, even at a
  place that does not exist; one that an expression asks for and that
  fails its `valid` is an error. trame agrees on both.
- **`process`.** Terminator and padding are looked for in the bytes as
  they stand, and what is left is decoded; each element of a repeated
  field is decoded; a key that depends on the position is worked out
  once the bytes are read. trame agrees on the three. The suite is
  silent on a key of more than eight bits given as a number, on a
  rotation by more than seven or below zero, and on bytes after a
  `zlib` stream: the readings of point 57 stay readings.

## What this does not say

- A specification that passes says that what trame reads is what Kaitai
  reads, for the asserts the suite makes, on the one file it gives.
- 6 of the 312 rest in part on the evaluator alone, for 16 asserts on a
  computed value that no engine can be asked for: the output lists them by
  construct.
- 12 asserts in 4 specifications are not judged: an instance left
  unread (9) and a cast to a type of a choice (3). Text in IBM437 and in Shift_JIS, which
  trame gave as bytes, is judged since point 71.
- The 156 descriptions that a parser must refuse (`formats_err`) are not
  run.
