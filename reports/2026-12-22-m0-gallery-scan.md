# M0, step 4: what the Kaitai gallery uses

Date: 2026-12-22. Brief, section 5.4, step 4: count construct usage over the
whole gallery, to know what the model must cover first.

This is not the M0 report. It covers the static scan only: nothing is parsed
with these descriptions yet.

## Reproduce

```sh
git clone https://github.com/kaitai-io/kaitai_struct_formats gallery
git -C gallery checkout 8654656f8d7e1248714618d9c174d7a2d7f4d1c9
cargo run -p trame-ksy --bin ksy-scan -- gallery \
  https://github.com/kaitai-io/kaitai_struct_formats \
  > reports/2026-12-22-m0-gallery-census.md
```

The scan is deterministic and takes no seed or budget. Every figure below
comes from [`2026-12-22-m0-gallery-census.md`](2026-12-22-m0-gallery-census.md),
which is the unedited output of that command. The gallery is not copied into
this repository: each description carries its own licence.

## Result

194 descriptions, all read. Shares are of those 194.

### What the model must cover, by how many descriptions need it

| Need | Share | Construct |
|---|---:|---|
| Sequences and nested types | 100 %, 93.8 % | `seq`, `types` |
| Sizes taken from an expression | 84.5 % | `size`, computed |
| Instances | 76.3 % | `instances`: computed values in 63.4 %, positioned in 46.4 % |
| Substreams | 60.8 % | a user type or a switch given a size |
| Constants | 60.8 % | `contents` |
| Enumerations | 60.8 % | `enums` |
| Conditions | 58.8 % | `if` |
| Repetition | 53.6 %, 43.8 %, 18.0 % | `repeat`: `expr`, `eos`, `until` |
| Type chosen by a value | 47.9 % | `switch-on` |
| Strings | 43.3 %, 21.6 % | `str`, `strz` |
| Bit fields | 29.9 % | `b1`, `bN` |
| Reading another stream | 24.2 % | `io` on an instance |
| Parameters | 18.6 % | `params` |
| Imports | 17.0 % | `meta.imports` |
| Validation | 11.3 % at most per form | `valid` |
| Terminators and padding | 8.2 %, 5.7 % | `terminator`, `pad-right` |
| Byte order chosen at run time | 2.6 % | `meta.endian` with `switch-on` |
| Decompression | 2.1 % | `process: zlib` |

Never written in this revision: `consume`, `include`, `ks-opaque-types`, and
any `process` other than `zlib`.

Bit fields answer a question the brief left to M0: the representation needs
them, since 58 descriptions use one. Whether search may generate them is still
for the benchmark to say.

### Expressions

- 4946 expressions, and trame's parser reads all of them.
- The first run read 4933 of 4939. The six it refused had two causes: a comma
  after the last item of an array, and floats written like `24000.`. Both are
  fixed in `fix(core): read a trailing comma in a list and a float ending in
  a dot`. Seven more expressions are counted since: the scan then learned the
  keys `parent` and `to-string`, which it had reported as unknown.
- Reading is not evaluating. The evaluator leaves `_sizeof` (16
  descriptions), `sizeof<...>` (3) and `.as<...>` (12) to its environment,
  which does not exist yet. It decodes text as ASCII and UTF-8 only, while the
  gallery also names UTF-16LE and UTF-16BE (8 and 4 descriptions),
  ISO-8859-1, CP437, CP1251 and Windows-1252 (one each).
- Usage is narrow. Field names, integer literals and field access dominate.
  `_root` appears in 34.0 % of descriptions, `_io` in 23.2 %, `_` in 23.2 %,
  `_parent` in 21.6 %, `_index` in 11.9 %. No method reaches 9 %: `.size`
  8.8 %, `.to_i` 7.2 %, `.last` 4.1 %, `.length` 3.6 %.

### Where a relation is implied but not stated

The brief expects trame to state relations that Kaitai leaves implicit
(section 5.1). The scan shows where they hide:

- 510 sizes computed from an expression, in 164 descriptions;
- 335 repeat counts computed from an expression, in 94 descriptions;
- 293 positions computed from an expression, in 90 descriptions.

Each is a candidate for a derived field (`len_of`, `count_of`, `offset_of`).
A candidate only: the scan does not check which field is derived from which,
nor that the relation is exact.

### Licences of the descriptions

186 permissive (CC0-1.0 147, MIT 25, Unlicense 7, Apache-2.0 4,
BSD-2-Clause 2, WTFPL 1), 1 BSD-3-Clause-Attribution, 6 copyleft
(GPL-3.0-or-later 2, GPL-2.0-only 1, GPL-2.0-or-later 1, LGPL-2.1 1,
GFDL-1.3-or-later 1), 1 without a licence. The benchmark should record the
licence of each description it uses, and leave out the six copyleft ones and
the one without a licence unless decided otherwise.

## Limits

- Counts say how often a construct is written, not how hard it is to parse
  and write back.
- A type is classified by its name alone, and imports are not followed.
- Every scalar under a key that takes an expression is read as an expression.
- One revision of one gallery. It over-represents formats that people chose
  to describe by hand.

## Next

Model the constructs above in `trame-core`, in the order of the first table,
then the interpreter and the importer (5.4, step 1).
