# Phase 1, step 1: the gallery stored and read back

Date: 2026-12-22. Brief, section 11.1, step 1: every type of the model has
a content hash, and the model has a stored form of its own, versioned. The
gate of the step is a measure: the 194 descriptions of the gallery, stored
and read back, give the same hashes.

## Reproduce

```sh
git clone https://github.com/kaitai-io/kaitai_struct_formats gallery
git -C gallery checkout 8654656f8d7e1248714618d9c174d7a2d7f4d1c9
cargo run --release -p trame-ksy --bin ksy-store -- gallery \
  https://github.com/kaitai-io/kaitai_struct_formats \
  > reports/2026-12-22-model-stored-output.md
```

Storing and reading are deterministic and take no seed or budget. Every
figure below comes from
[`2026-12-22-model-stored-output.md`](2026-12-22-model-stored-output.md),
the unedited output of that command, which fails unless every description
comes back the same. The gallery is not copied into this repository: each
description carries its own licence.

## Result

**194 descriptions out of 194 come back the same.**

For each description, read with those it imports:

- the model read back from the bytes is equal to the one that was stored,
  in all that the model holds;
- written in its turn, it gives the same bytes;
- every type has the hash it had.

| | Count |
|---|---:|
| Bytes stored | 1 337 146 |
| Types hashed | 2 155 |
| Distinct hashes | 1 593 |

A description is stored with those it imports, so the types of an imported
description are counted once for each description that imports it: the
1 700 types of the gallery ([import](2026-12-22-m0-gallery-import.md)) are
2 155 here. Among them 1 593 hashes are distinct: types that read the same
and name their fields the same are one node, whatever they are called and
wherever they stand (brief, section 14, point 32).

## What this does not say

- The stored form holds the grammar of Kaitai Struct as the model has it
  today. The enrichments of section 5.2 are not in the model yet; when
  they are, the writing changes and takes a new version line.
- The hash resolves every reference to a type or an enum on its own way.
  The model does not yet give, as a list, what each node depends on: that
  part of step 1 is still to do.
- Equal hashes after the round trip follow from an equal model. The hash is
  compared all the same, since the gate is stated in hashes; what the
  hashes do not cover, the names of types among other things, is covered
  by comparing the models.
