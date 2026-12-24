# Bits

Bit fields wherever they stand.

## Point 25. Bits and spans

A plan counts in bytes. The span of a bit field is
the bytes that hold its bits, so two bit fields of one byte have the
same span, and which bits are whose is not in the plan. To settle when
fields are printed and when a structure is priced: a table beside the
plan that gives the bits of each field, or spans that count in bits.
Bit fields whose place depends on a value (under a condition,
repeated, chosen by a value) were refused: they need a position in
bits at run time. They are lowered (point 51).

Decided (2026-12-22, section 5.2): how bit fields behave is read
from the code and the tests of Kaitai, and checked on definitions of
Kaitai for formats that are tested. Done that way (point 51).

Decided since (2026-12-23, section 5.2): Kaitai's code is read in the
same way for every construct on which its documentation and its test
suite are silent. The readings below that say so are to be settled by
it.

## Point 51. Bit fields wherever they stand (5.2, point 25)

As built, to
confirm. Read for it, as decided, and neither copied nor ported:
Kaitai's compiler (`kaitai_struct_compiler` at `469a5bcb`: its
release notes, the types of data, the attributes, what it writes to
read a field), its runtimes for Python (`54076c90`) and Java
(`24cb8f84`), the suite and the user guide of 0.11. No operation was
added to the plan and no engine changes.
- **The rule.** Kaitai keeps the bits left of a byte with the
  stream. The lowering follows, for each field of a sequence, how
  many bits of a byte may be taken where it starts; where several
  counts can be, one slot of the rule says which, and the bit field
  is written once for each under a choice. What reads whole bytes
  passes the byte begun first, and only when it is read: a field
  whose condition does not hold, or a choice with no case, drops
  nothing, and the next bit field goes on in the byte. That last
  part is in the code alone; the documentation is silent;
- `_io.pos` counts the byte begun, `_io.eof` does not hold while
  bits of the last byte are left, and a repetition to the end of the
  stream goes on while bits are left: code and suite. A bit field of
  64 bits that starts inside a byte is read from nine: suite and
  code. Repeated bit fields are packed with nothing between them;
- **Where trame differs, by choice.** A rule is entered at a whole
  byte and ends past its last byte, where Kaitai carries the bits
  into a structure that shares the stream and out of it. So a
  structure that may start with bits after a byte begun, or end
  inside a byte before more bits, is no match when that happens, and
  refused by name when it always would. Once a byte begun is
  passed, a structure or an element that asks `_io.eof` before it
  reads is told yes where Kaitai says no, when that byte was the
  last. No description of the gallery or of the suite meets either
  (point 100 replaces this: the bits are carried);
- **Still refused, by name**: two orders of bits in one byte (the
  documentation calls it undefined), a size on a bit field, bits in
  a choice inside another, an element of repeated bits read again from
  a place a value decides. Nothing in either repository needs them. Two
  more were refused, and are read now: they have a section each below;
- Noticed and left: a number that is one case of a choice with a
  size is read inside the size, and the rest passed; Kaitai's code
  ignores the size for a case that is a number or bits.

## A choice of bit fields that is repeated

As built in `lower/bits.rs`, to confirm. Each element makes its choice, from
wherever the one before it ended: one element to a round, and a slot says from
one round to the next how many bits of the byte are taken, as for a structure
that ends inside a byte (point 100). A bit field that is repeated alone is
still read several to a round.

- The array of a choice that starts inside a byte covers that byte, even when
  its first element passes it.
- **Corrected on the way**: in a choice that starts inside a byte, the types
  written after one that starts with a whole byte were read from the wrong
  place.

## The byte that a stream forgets for an instance

As built in `lower/forgets.rs`, to confirm. Kaitai keeps the bits left of a
byte with the stream. It goes to where an instance is when an expression first
names it, then back, and those bits are lost: what follows starts at the next
byte. A plan reads the instance before the field that names it, so a slot says
whether something asked for it, and the byte is passed where that happens for
the first time, and only where it is reached.

- Followed: what a field of a sequence asks of the instances of its own type,
  in its `if`, its count and what it chooses a type by, then in its `valid` and
  its `repeat-until`. The last two gave a wrong value before.
- Refused by name: an instance that another structure may have asked for, one
  that something before the byte may have, one in another stream, and one asked
  in what a type is handed, or beside `_io.eof`, while a byte is begun. The
  first of these gave a wrong value before; the name may cover more than it
  needs to.
