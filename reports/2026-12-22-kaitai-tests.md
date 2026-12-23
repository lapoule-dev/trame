# The definitions of Kaitai's test suite, read by trame

Date: 2026-12-22. Brief, section 11.1, step 2: every definition of Kaitai's
two public repositories is to be read and lowered. The gallery of formats
has had its reports since the start. This one measures the other
repository, Kaitai's own test suite: 339 small descriptions, each written
to exercise one construct. It is measured again as constructs are
added: the first measure is kept beside the last.

Both repositories are git submodules of this one, pinned at a revision:
nothing of them is copied here. Each has its own licence; the test suite
states MIT.

## Reproduce

```sh
git submodule update --init kaitai/tests
cargo run --release -p trame-ksy --bin ksy-import -- kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-import-output.md
git submodule update --init kaitai/formats
I="-I kaitai/tests/formats/ks_path -I kaitai/formats"
cargo run --release -p trame-ksy --bin ksy-store -- $I kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-stored-output.md
cargo run --release -p trame-ksy --bin ksy-deps -- $I kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-deps-output.md
cargo run --release -p trame-ksy --bin ksy-lower -- $I kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-lowering-output.md
```

`-I` gives a directory where an import that starts with `/` is looked
for: the suite keeps such descriptions in its `ks_path`, and one of its
descriptions imports from the gallery.

The four commands are deterministic and take no seed or budget. Every
figure below comes from their unedited outputs:
[import](2026-12-22-kaitai-tests-import-output.md),
[stored](2026-12-22-kaitai-tests-stored-output.md),
[dependencies](2026-12-22-kaitai-tests-deps-output.md),
[lowering](2026-12-22-kaitai-tests-lowering-output.md). The third ends
with 1: five names of types name nothing, in the four descriptions that
use a type no description defines.

## Result

| | Gallery | Test suite, first measure | Test suite |
|---|---:|---:|---:|
| Descriptions | 194 | 339 | 339 |
| Imported into the model | 194 | 337 | 339 |
| Read with what they import, stored and read back the same | 194 | 333 | 339 |
| Lowered to a plan | 191 | 257 | 328 |
| of which nothing is left unread | 189 | 255 | 325 |

The column of the gallery is that of its own reports
([import](2026-12-22-m0-gallery-import.md),
[stored](2026-12-22-model-stored.md),
[lowering](2026-12-22-m0-gallery-lowering.md)).

## What stands in the way

**Of the import, nothing.** At the first measure, two
descriptions were refused: the expression parser did not read a string
with values inside it (`f"..."`), nor some escapes of a string in double
quotes (`\a`, `\e`, a number in octal). And four were not read with
their imports: one that starts with `/` was looked for in one directory,
where the suite looks in its own `ks_path` and in the gallery
(`/common/vlq_base128_le`). All six are read, stored and lowered, with
nothing left unread.

**Of the lowering, 4 of the 339.** All the lines of the output:

| Construct | Descriptions | Alone in the way |
|---|---:|---:|
| A type that no description defines | 4 | 4 |

`xor` stood in the way of 16 descriptions, `rol` of 3, `ror` and `zlib`
of 2 each: twenty descriptions are lowered since bytes are decoded
before they are read (brief, section 14, point 57), and no `process`
that Kaitai defines is refused any more. The `parent` key stood in the
way of 3, and `min` or `max` on bytes, on a string and on a float of
one each: the six are lowered (brief, section 14, point 58). The
stream of an instance taken by a condition stood alone in the way of
`instance_io_user_earlier`, which is lowered (point 65). A constant
in IBM437 and one in Shift_JIS stood alone in the way of
`valid_eq_str_encodings`, which is lowered since a constant is written
in those code pages (point 71). A structure as a value stood in the
way of 5, an array as a value of 4, a list written out of 3, an
element or a member of a parameter and the stream of a structure of 2
each: thirteen descriptions are lowered since a structure, a stream
or an array is handed whole to a type (point 73), and no description
is refused for any of these any more. The length of bytes stood in
the way of 3, their size and one of their elements of one each:
three descriptions are lowered since what bytes and strings are
asked for is a number kept where the field is read (point 75),
`repeat_until_bytes`, `repeat_until_bytes_pad` and
`valid_fail_contents_inst`. Three more are lowered since bytes that are
read are compared with each other (point 78): `repeat_until_term_bytes`
and `repeat_until_term_struct`, which compare an element with the one
before it, and `switch_else_only`, a choice on bytes whose only case is
the one for everything else. A `process` written outside the description
stood alone in the way of 4: they are lowered since a plan names such a
function (point 84), which a parser is then given in Rust. Only the types
that no description defines are left.

Seven more descriptions are neither lowered nor refused: their first
type has parameters, and a report has no value to give them. Given values,
`params_def` and `params_def_enum_imported` are lowered, though the second
has no field to read; the five others take a structure or an array, which
nothing outside a file can give (brief, section 14, point 85).

Three of the 328 descriptions that are lowered leave instances unread,
and the output says what keeps them: decoded bytes read from outside
the structure that decodes them, five instances in
`process_repeat_usertype_dynarg_rotate`, two in
`process_repeat_usertype_dynarg_xor` and two in
`process_repeat_usertype_dynarg_custom`. The one of
`enum_to_i_class_border_1`, which hands a structure to a type, is
read (point 73). The one of `instance_io_user`,
which asks for a field read after the structure it is in, is read
(point 66).

Bit fields under a condition, repeated, or over more than eight bytes
stood in the way of 2 descriptions each: all six are lowered, and no bit
field is refused any more (brief, section 14, point 51). A structure
read up to a terminator stood in the way of 8 descriptions,
and one read in bytes that a terminator or padding cuts of 3: they are
lowered (brief, section 14, point 50). Eight more descriptions are
lowered for it; the three others wait for a `process` or for bytes as a
value.

A type that no description defines (`ks-opaque-types`) is not a construct
to lower like the others: it names code that Kaitai's users write in the
language they generate. What trame does with it is an open point (brief,
section 14, points 44 and 84).

## What this does not say

- That a description is lowered says a plan was written, not that it
  reads what Kaitai reads. The suite has 320 specifications that state
  the values a parser must find in given bytes: they are compared in
  [another report](2026-12-22-kaitai-suite.md), where 312 pass.
- The suite also holds 156 descriptions that a parser must refuse
  (`formats_err`). A first look: `ksy-import`, given
  `kaitai/tests/formats_err`, refuses 43 and accepts 113. By the
  worker's reading of their comments, 100 of the 113 state an error, most
  of a kind trame does not look for: the type of an expression (38), a
  name that names nothing (24), an identifier misspelt or given twice
  (18).
- 5 names name nothing in 4 descriptions: the types that no description
  defines, counted above.
