# What the types of the gallery depend on

Date: 2026-12-22. Step 1 of phase 1 (brief, section 11.1): "content hash of
every node; references resolved, and what each node depends on; trame's own
stored form, versioned". The hash and the stored form were reported on
this date already. This report covers the middle part: every name of a
type or of an enum that a type writes is resolved, and what each type
depends on is a list anyone can ask for, `trame_core::model::deps`.

It is not the M0 report, and it measures no file: only descriptions.

## Result

Gallery of Kaitai Struct formats, revision
`8654656f8d7e1248714618d9c174d7a2d7f4d1c9`, 194 descriptions.

| | |
|---|---:|
| Descriptions read | 194 |
| Types, each counted with the description that declares it | 1 700 |
| References to types | 2 236 |
| References to enums | 1 606 |
| **Names that name nothing** | **0** |
| Types that can be read alone | 663 |
| of which everything they depend on can be too | 322 |
| Groups of types that refer to each other in a cycle | 31 |
| Longest chain of such groups, each depending on the next | 12 |

With the types each description imports counted once for each importer,
2 155 types were looked at: the number of types hashed
([report](2026-12-22-model-stored.md)).

| A reference is made by | Count |
|---|---:|
| The type of a field of the sequence | 1 201 |
| The type of an instance | 167 |
| A case of a switch | 827 |
| The type of a parameter | 6 |
| `.as<...>` in an expression | 31 |
| `sizeof<...>` or `bitsizeof<...>` | 4 |
| The enum of a field, an instance or a parameter | 393 |
| `enum::label` in an expression | 1 213 |

## How to reproduce

```sh
git submodule update --init kaitai/formats
cargo run --release -p trame-ksy --bin ksy-deps -- \
  kaitai/formats https://github.com/kaitai-io/kaitai_struct_formats
```

The submodule is that repository at the revision above. The run is
deterministic and takes no seed or budget. Every count comes
from [`2026-12-22-model-deps-output.md`](2026-12-22-model-deps-output.md),
the unedited output, which also lists the 31 cycles. The command ends
with 0 only when every description is read and every name names
something. The descriptions are not copied into this repository.

## What is said of a type

- **Every reference it makes**, in the order of the model: to a type, by
  its place in the list of the library, or to an enum, by the type that
  declares it and its name; with what makes the reference and where in
  the type it is written. Names resolve as they do for the content hash
  and for the lowering.
- **The names that name nothing**, as a list and not as an error.
- **What it takes from outside itself**: `_parent` or `_root` in its
  expressions, parameters, and a byte order, a bit order or an encoding
  that it uses and that a type around it gives.
- **Its component**: types that refer to each other in a cycle are one
  component, and components come in an order where each follows all
  those it refers to. This is the order the hashes are worked out in, and
  the same code gives both.
- **All it depends on**: the types reached from it, directly or not.

Nothing recurses over the graph of the types or over their nesting: a
chain of 10 000 types, each referring to the next, is walked on a small
stack in a test.

## What the figures say

- **No name is left hanging** in 194 descriptions: every type and every
  enum that is written is found.
- **A third of the types stand alone**: 663 of 1 700 take nothing from
  outside, and 322 depend only on types that take nothing either. Those
  can be read, compiled and reused wherever they are put. The others
  need to be told something by what holds them: this is what a search
  that moves sub-structures will have to carry with them.
- **Cycles are few and small**: 31, the largest of 8 types (`mcap`).
  Trees, directories and expressions are what makes them.

## What it does not say

- "Read alone" is said of the text of a type only. That a type it refers
  to takes something from outside is counted apart (the 322), and that
  count is cautious: `_parent` in a child disqualifies the child even
  when its parent is in the same group.
- A reference made by a byte order chosen by value is listed for the type
  that declares the choice, not for those that inherit it, though the
  hash of each of those covers it.
- Fields named in expressions (`header.len`) are not references here:
  only types and enums are. Which field an expression names is resolved
  by the lowering.
- The enrichments of section 5.2 of the brief are not nodes yet: when
  they are, what they depend on is to be listed with the rest.
