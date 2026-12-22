# M0: the gallery lowered to plans

Date: 2026-12-22. Brief, section 5.4, step 1: an execution engine that takes
a description at run time. The engine runs plans (section 5.8), so a
description has to become one. This report says how many descriptions of the
public gallery of Kaitai Struct do, and what stands in the way of the
others.

This is not the M0 report. A plan that exists is not a file that was read:
no file of these formats was parsed here.

## Reproduce

```sh
git clone https://github.com/kaitai-io/kaitai_struct_formats gallery
git -C gallery checkout 8654656f8d7e1248714618d9c174d7a2d7f4d1c9
cargo run -p trame-ksy --bin ksy-lower -- gallery \
  https://github.com/kaitai-io/kaitai_struct_formats \
  > reports/2026-12-22-m0-gallery-lowering-output.md
```

Lowering is deterministic and takes no seed or budget. Every figure below
comes from
[`2026-12-22-m0-gallery-lowering-output.md`](2026-12-22-m0-gallery-lowering-output.md),
the unedited output of that command. The gallery is not copied into this
repository: each description carries its own licence.

## Result

| | Descriptions | Share |
|---|---:|---:|
| Read, with what they import | 194 | 100.0 % |
| **Lowered to a plan** | **71** | **36.6 %** |
| of which nothing is left unread | 30 | 15.5 % |
| Refused | 123 | 63.4 % |

A description is lowered when everything its sequences say is in the plan
and the plan passes the check both engines apply. It is refused when one
construct, anywhere it reaches, has no plan yet: every such construct is
named, with its type and field.

## What "lowered" covers

What the plan reads is what Kaitai reads when it is handed a file: the
sequence of each type, from the root down. Kaitai reads an instance at a
position only when it is asked for. The plan does not read those at all,
and says which: 41 of the 71 plans leave some unread. A parser that must
say which field covers every byte has to read them, and that needs an
operation a plan does not have: read somewhere else, and come back.

## What stands in the way

The two first lines of the output decide the next steps:

| Construct | Descriptions | Alone in the way |
|---|---:|---:|
| A field of a structure, in an expression (`header.len`) | 77 | 26 |
| A bit field | 62 | 15 |

- **A field of a structure.** A rule gives nothing back to the rule that
  calls it: a number lives in the slots of one rule. The type that is asked
  for a field has to be written inside the rule that asks, or rules have to
  give numbers back.
- **Bit fields.** A plan reads bytes. Bit fields that fill whole bytes can
  be written with what a plan has: read the bytes, then shift and mask.

Then come elements of arrays (14 descriptions), instances read at a
position that an expression needs (12), switches on a string (11), strings
and bytes as values (comparisons, lengths), `_sizeof`, `zlib`.

## Where a plan and Kaitai differ

These are stated in `trame_core::lower` and tested:

- Numbers are 64 bits wide and wrap. An unsigned number of eight bytes
  above `2^63` compares as negative.
- Every round of a repetition takes at least one byte, so a repeated
  element that is empty fails. The engine asks this of every loop to be
  sure it ends.
- A division or a remainder is by a constant power of two, written as a
  shift or a mask. Anything else is refused: a plan has no division.
- A computed instance is a number whatever its `if` says.

## What was checked, and what was not

- Two descriptions written for the tests, of PNG and of RIFF, are lowered
  and run on the two real files of the repository. They find the same
  fields, at the same bytes, as the plans written by hand for those
  formats.
- Every construct that is lowered has a test on bytes written for it, and
  every construct that is refused a test of its name.
- **Not checked:** that the 71 plans read real files of their formats.
  There is no such file in the repository yet: the corpus is the next
  thing M0 needs (brief, section 9). Until then, "lowered" says that a plan
  was written, not that it is right.
- **Not checked:** the plans against the code `trame-jit` compiles from
  them. The lowering gives ordinary plans, and plans drawn at random are
  compared in `trame-jit`; the plans of the gallery will be when a command
  brings the two together.
