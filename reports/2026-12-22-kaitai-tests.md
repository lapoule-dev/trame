# The definitions of Kaitai's test suite, read by trame

Date: 2026-12-22. Brief, section 11.1, step 2: every definition of Kaitai's
two public repositories is to be read and lowered. The gallery of formats
has had its reports since the start. This one is the first measure on the
other repository, Kaitai's own test suite: 339 small descriptions, each
written to exercise one construct.

Both repositories are git submodules of this one, pinned at a revision:
nothing of them is copied here. Each has its own licence; the test suite
states MIT.

## Reproduce

```sh
git submodule update --init kaitai/tests
cargo run --release -p trame-ksy --bin ksy-import -- kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-import-output.md
cargo run --release -p trame-ksy --bin ksy-store -- kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-stored-output.md
cargo run --release -p trame-ksy --bin ksy-deps -- kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-deps-output.md
cargo run --release -p trame-ksy --bin ksy-lower -- kaitai/tests/formats \
  https://github.com/kaitai-io/kaitai_struct_tests \
  > reports/2026-12-22-kaitai-tests-lowering-output.md
```

The four commands are deterministic and take no seed or budget. Every
figure below comes from their unedited outputs:
[import](2026-12-22-kaitai-tests-import-output.md),
[stored](2026-12-22-kaitai-tests-stored-output.md),
[dependencies](2026-12-22-kaitai-tests-deps-output.md),
[lowering](2026-12-22-kaitai-tests-lowering-output.md). The second and the
third end with 1, since some descriptions are not read.

## Result

| | Gallery | Test suite |
|---|---:|---:|
| Descriptions | 194 | 339 |
| Imported into the model | 194 | 337 |
| Read with what they import, stored and read back the same | 194 | 333 |
| Lowered to a plan | 173 | 257 |
| of which nothing is left unread | 145 | 255 |

The column of the gallery is that of its own reports
([import](2026-12-22-m0-gallery-import.md),
[stored](2026-12-22-model-stored.md),
[lowering](2026-12-22-m0-gallery-lowering.md)).

## What stands in the way

**Of the import, 2 descriptions.** The expression parser does not read a
string with values inside it (`f"..."`), nor some escapes of a string in
double quotes (`\a`, `\e`, a number in octal).

**Of reading with imports, 4 more.** An import that starts with `/` is
looked for in one directory. The suite looks for them in two others: its
own `ks_path`, and the gallery (`/common/vlq_base128_le`).

**Of the lowering, 76 of the 333 that are read.** The first lines of the
output:

| Construct | Descriptions | Alone in the way |
|---|---:|---:|
| `process: xor` | 16 | 14 |
| A structure read up to a terminator | 8 | 6 |
| Parameters on the first type | 7 | 7 |
| A structure as a value | 5 | 3 |
| An array as a value | 4 | 1 |
| A `process` written outside the description | 4 | 3 |
| A type that no description defines | 4 | 3 |
| `parent` set on a field | 3 | 1 |
| A terminator or padding around a structure | 3 | 2 |

Then `rol` (3 descriptions) and `ror` (2), bit fields under a condition,
repeated, or over more than eight bytes (2 each), `zlib` (2), and
constructs that stop one description each.

Two of these lines are not constructs to lower like the others. A
`process` written outside the description names code that Kaitai's users
write in the language they generate; a type that no description defines
is the same for a type (`ks-opaque-types`). What trame does with them is
an open point (brief, section 14, point 44).

## What this does not say

- That a description is lowered says a plan was written, not that it
  reads what Kaitai reads. The suite has 320 specifications that state
  the values a parser must find in given bytes: they are compared in
  [another report](2026-12-22-kaitai-suite.md), where 228 pass.
- The suite also holds 156 descriptions that a parser must refuse
  (`formats_err`). They are not measured here.
- 5 names name nothing in 4 descriptions: the types that no description
  defines, counted above.
