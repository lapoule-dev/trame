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
| **Lowered to a plan** | **152** | **78.4 %** |
| of which nothing is left unread | 79 | 40.7 % |
| Refused | 42 | 21.6 % |

Six measures were taken, each with the command above:

| Lowering | Lowered | Nothing left unread |
|---|---:|---:|
| First | 71 (36.6 %) | 30 |
| With bit fields | 90 (46.4 %) | 41 |
| With the fields of a structure (`header.len`) | 128 (66.0 %) | 66 |
| With sizes (`header._sizeof`) | 134 (69.1 %) | 68 |
| With divisions | 138 (71.1 %) | 70 |
| With bytes and strings compared with constants | 152 (78.4 %) | 79 |

Bit fields stood in the way of 62 descriptions, and alone in the way of 15.
A field of a structure named in an expression stood in the way of 77, and
alone in the way of 46. A size stood in the way of 14, and alone in the way
of 6. A division or a remainder by other than a power of two stood in the
way of 6, and alone in the way of 4. Bytes and strings as values, checked
or chosen on, were the third to the fifth lines of what stood in the way
at the fifth measure; 14 more descriptions are lowered with them.

A description is lowered when everything its sequences say is in the plan
and the plan passes the check both engines apply. It is refused when one
construct, anywhere it reaches, has no plan yet: every such construct is
named, with its type and field.

## What "lowered" covers

What the plan reads is what Kaitai reads when it is handed a file: the
sequence of each type, from the root down. Kaitai reads an instance at a
position only when it is asked for. The plan does not read those at all,
and says which: 73 of the 152 plans leave some unread. A parser that must
say which field covers every byte has to read them. The operation that
does it, read somewhere else and come back, is in the plans and in both
engines; the lowering does not use it yet.

## What stands in the way

The first lines of the output decide the next steps:

| Construct | Descriptions | Alone in the way |
|---|---:|---:|
| An element of an array, in an expression (`entries[0]`) | 16 | 5 |
| An instance read at a position, in an expression | 15 | 10 |
| A cast (`.as<type>`) | 7 | 1 |
| The last element of an array | 4 | 1 |
| A bit field under a condition | 3 | 1 |

Then come the size of an array (3 descriptions), `zlib` (3), checks on a
structure (3). Three descriptions take parameters on their first type:
they are written to be used by another description, and nobody calls them
here. A string turned into a number (`to_i`) stands in the way of 2.

## Fields of a structure

An expression that names a field of a structure the type holds
(`header.len`, `header.flags.has_index`, `_.size` for the element a
repetition just read) is lowered since the third measure. The rule of the
structure works the number out where it ends and gives it back; the call
that reads the field keeps it in a slot. A rule gives what any of its
callers asks for, and each call keeps what its own field is asked for.

What is named may be anything the structure can name itself: a field, a
parameter, a computed instance, a field of a structure it holds in turn,
a value it takes from above, the size of its stream. Where its stream is
by the time the expression is worked out (`header._io.pos`) is refused: the
structure gave what it knew when it ended. No description of the gallery
asks for it.

Still refused: a field of a structure chosen among several types, which
needs a cast in Kaitai too; a field of an element of an array.

## Sizes

`header._sizeof`, `sizeof<header>` and `_sizeof` for the type an expression
stands in are lowered since the fourth measure. A size is a number the
lowering works out before anything is read, as Kaitai's compiler does: that
of a type every field of which is always there and always as long. A field
under a condition, repeated a number of times that is read, ended by a
terminator, or of a type that a value chooses has no size, and neither has
a structure that ends inside a byte. Asking for the size of one of those is
refused by name; no description of the gallery does.

A size is worked out through 64 types inside one another at most, and a
type inside itself has none.

## Bytes and strings

Bytes and strings are lowered since the sixth measure, where they are
compared with constants: `magic == "RIFF"`, a choice of types or of byte
order on a string, and what `valid` says bytes or a string must be (`eq`,
`any-of`, `contents`).

A plan keeps numbers, not bytes. Every constant of a description has a
number, from 1 on. Where a field that is compared is read, the plan looks
at its bytes ahead and keeps the number of the constant its value is, or
0, among those it is compared with anywhere. The comparison is then one
of numbers, and that number is handed to other structures and given back
as any other. What `valid` asks is looked for in the bytes ahead too, and
no number is kept for it.

The value is what Kaitai compares: the bytes without their padding, then
up to their terminator. A constant string is compared by its bytes in the
encoding of the field: ASCII, UTF-8, or UTF-16 where no terminator ends
the field.

Refused by name: two fields compared with each other, an order between
strings (`<`), strings joined, `to_i`, `min` and `max` on bytes or a
string, any other encoding, and a string in UTF-16 that a terminator
ends, since the lowering ends it at the first zero byte where Kaitai
ends it at two (see the brief, section 14).

## Divisions

A plan divides since the fifth measure: the quotient is rounded down and
the remainder has the sign of the divisor, as the expression language of
this repository works them out. A number of a plan never fails, so a
division by zero gives 0 there, and the lowering puts before it a check
that the divisor is not zero: a file that makes Kaitai divide by zero does
not match.

Kaitai does not work out the side of a `?:`, of an `and` or of an `or` that
it leaves alone, nor an instance whose `if` does not hold. A plan works out
both sides and drops one, so on the side that is dropped the divisor is
made other than zero and nothing fails there.

One case is refused by name, `expr/division handed to another structure`: a
division whose divisor may be zero, in a value that a structure gives back
or is handed from above. Kaitai works such a value out only if it is used,
and the check would refuse files that Kaitai reads. No description of the
gallery does it.

## Bit fields

The span of a bit field is the bytes that hold its bits: a plan counts in
bytes. Two bit fields of one byte have the same span, and which bits are
whose is not in the plan. The number of a bit field is exact: it is worked
out from those bytes.

Seven descriptions have bit fields a plan does not say, two of them with
nothing else in the way. In all of them, where the bits are depends on a
value: a bit field under a condition (3 descriptions), repeated (2), or one
of the types a value chooses among (2).

## Where a plan and Kaitai differ

These are stated in `trame_core::lower` and tested:

- Numbers are 64 bits wide and wrap. An unsigned number of eight bytes
  above `2^63` compares as negative.
- Every round of a repetition takes at least one byte, so a repeated
  element that is empty fails. The engine asks this of every loop to be
  sure it ends.
- A division or a remainder by zero is a file that does not match, where
  Kaitai stops with an error. The lowest number divided by -1 wraps to
  itself.
- A computed instance is a number whatever its `if` says.
- A field that was not read, under a condition that did not hold, is 0
  where an expression names it, and so is anything of a structure that was
  not read. Kaitai stops there. Bytes or a string that were not read are
  equal to no constant.
- A type whose sequence ends inside a byte is read only from a stream it
  has to itself (a field with a size). In a stream that goes on, Kaitai
  lets the next bit field start from the middle of that byte: this is
  refused. No description of the gallery does it.

## What was checked, and what was not

- Two descriptions written for the tests, of PNG and of RIFF, are lowered
  and run on the two real files of the repository. They find the same
  fields, at the same bytes, as the plans written by hand for those
  formats.
- Every construct that is lowered has a test on bytes written for it, and
  every construct that is refused a test of its name.
- Bit fields are compared with a reader written for the tests that takes
  one bit at a time: 20 layouts, both orders of bits, 8 inputs each, every
  value and every span. The masks that the user guide of Kaitai Struct
  gives as the meaning of bit fields (version 0.11, section 4.15) are a
  test too. They are not compared with what Kaitai's own code reads.
- Bytes and strings are compared with a model of the value written for
  the tests: 12 combinations of padding and terminator, 39 constants in
  both orders, 121 inputs.
- Divisions are compared with the evaluator of expressions on a table of
  edges (signs, zero, the lowest number), in the plan and in the code the
  compiled engine emits, and tested on bytes under each construct that
  leaves a side alone.
- A value given back by a structure is tested on bytes for each thing it
  may name, under a condition that does not hold, in a repetition, in a
  structure that holds one of its own type, and under a byte order that a
  value chooses. The engines are tested on what a rule gives back in
  `trame-core` and `trame-jit`.
- **Not checked:** that the plans read real files of their formats.
  There is no such file in the repository yet: the corpus is the next
  thing M0 needs (brief, section 9). Until then, "lowered" says that a plan
  was written, not that it is right.
- **Not checked:** the plans against the code `trame-jit` compiles from
  them. The lowering gives ordinary plans, and plans drawn at random are
  compared in `trame-jit`; the plans of the gallery will be when a command
  brings the two together.
