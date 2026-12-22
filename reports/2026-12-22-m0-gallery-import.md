# M0, step 1: the gallery imported into the model

Date: 2026-12-22. Brief, section 5.4, step 1: model the grammar in Rust and
write a `.ksy` importer. This report says how much of the public gallery of
Kaitai Struct descriptions the importer turns into the model of
`trame-core`.

This is not the M0 report. Nothing is parsed with these descriptions yet:
importing says that the model can hold what a description writes, not that
the engine can run it.

## Reproduce

```sh
git clone https://github.com/kaitai-io/kaitai_struct_formats gallery
git -C gallery checkout 8654656f8d7e1248714618d9c174d7a2d7f4d1c9
cargo run -p trame-ksy --bin ksy-import -- gallery \
  https://github.com/kaitai-io/kaitai_struct_formats \
  > reports/2026-12-22-m0-gallery-import-output.md
```

The import is deterministic and takes no seed or budget. Every figure below
comes from
[`2026-12-22-m0-gallery-import-output.md`](2026-12-22-m0-gallery-import-output.md),
the unedited output of that command. The gallery is not copied into this
repository: each description carries its own licence.

## Result

**194 descriptions out of 194 are imported.**

| | Count |
|---|---:|
| Types | 1700 |
| Fields read in order | 6616 |
| Instances | 1125 |
| Parameters | 96 |
| Enums | 314 |
| Values of enums | 10267 |

These counts agree with the [census](2026-12-22-m0-gallery-census.md) of
the same revision, which reads the descriptions with other code: 194
descriptions and 1 506 nested types make 1 700 types; 314 enums; 96
parameters; 819 computed instances, 293 at a position (116 of them in
another stream) and 13 at the current position make 1 125.

## What importing means

The importer is strict. A key it does not know, a value of the wrong shape,
an expression the expression language does not read, or keys that do not go
together (a size on a number, an encoding on bytes, `repeat: expr` with no
`repeat-expr`) refuse the whole description, with the line and the name of
the construct. Nothing is skipped in silence, so 194 out of 194 means that
every key of every description found its place in the model.

Three kinds of keys are passed over because they carry no structure:
documentation (`doc`, `doc-ref`), the descriptive entries of `meta` (title,
licence, cross-references and the like), and keys that start with `-`,
which Kaitai's own tools ignore. `to-string`, used by one description, says
how a value is shown and is passed over too.

Two readings of the first run were corrected to reach 194. Both were the
importer's, not the model's:

- `contents` with a `size` next to it (two descriptions): the size says
  again what the bytes already say. It is accepted when it is the length of
  the bytes, and refused otherwise.
- `strz` as a case of a `switch-on` (two descriptions): a string that ends
  at a zero byte in that case only. The model now keeps `strz` as written,
  on the string, instead of turning it into a terminator of the field.

## What it does not say

- **Names are not resolved.** A type or an enum that is used is kept as the
  path that was written. Whether it exists, in the description or in one of
  its imports, is for the step that turns a model into a plan.
- **Expressions are not typed.** They are read, not checked against the
  fields they name.
- **Nothing runs.** Which of these 194 the engine can parse, and which
  construct stops each of the others, is the next step.
