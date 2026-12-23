# M0: the gallery lowered to plans

Date: 2026-12-22. Brief, section 5.4, step 1: an execution engine that takes
a description at run time. The engine runs plans (section 5.8), so a
description has to become one. This report says how many descriptions of the
public gallery of Kaitai Struct do, and what stands in the way of the
others.

This is not the M0 report. A plan that exists is not a file that was read:
what the plans read of real files is in the
[report on the corpus](2026-12-22-corpus-read.md).

## Reproduce

```sh
git submodule update --init kaitai/formats
cargo run -p trame-ksy --bin ksy-lower -- kaitai/formats \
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
| **Lowered to a plan** | **191** | **98.5 %** |
| of which nothing is left unread | 189 | 97.4 % |
| Refused | 0 | 0.0 % |
| Needing values for the parameters of their first type | 3 | 1.5 % |

Twenty measures were taken, each with the command above:

| Lowering | Lowered | Nothing left unread |
|---|---:|---:|
| First | 71 (36.6 %) | 30 |
| With bit fields | 90 (46.4 %) | 41 |
| With the fields of a structure (`header.len`) | 128 (66.0 %) | 66 |
| With sizes (`header._sizeof`) | 134 (69.1 %) | 68 |
| With divisions | 138 (71.1 %) | 70 |
| With bytes and strings compared with constants | 152 (78.4 %) | 79 |
| With instances read at a position | 162 (83.5 %) | 133 |
| With elements of arrays and their number | 168 (86.6 %) | 141 |
| With casts (`.as<type>`) | 173 (89.2 %) | 145 |
| With bit fields wherever they stand | 178 (91.8 %) | 149 |
| With bytes decoded first (`process`) | 180 (92.8 %) | 152 |
| With a structure named through its holder, and more of `valid` | 181 (93.3 %) | 154 |
| With instances that have no position, and more of their streams | 181 (93.3 %) | 160 |
| With values handed between structures | 181 (93.3 %) | 169 |
| With more numbers kept by a rule, and deeper nesting | 183 (94.3 %) | 175 |
| With a structure, a stream or an array handed to a type | 184 (94.8 %) | 178 |
| With what bytes and strings are asked for | 189 (97.4 %) | 186 |
| With what an array is asked for as a whole | 189 (97.4 %) | 187 |
| With bytes and strings compared with each other | 190 (97.9 %) | 188 |
| With floats as values | 191 (98.5 %) | 189 |

Bit fields stood in the way of 62 descriptions, and alone in the way of 15.
A field of a structure named in an expression stood in the way of 77, and
alone in the way of 46. A size stood in the way of 14, and alone in the way
of 6. A division or a remainder by other than a power of two stood in the
way of 6, and alone in the way of 4. Bytes and strings as values, checked
or chosen on, were the third to the fifth lines of what stood in the way
at the fifth measure; 14 more descriptions are lowered with them. An
instance read at a position, named in an expression, stood in the way of
15, and alone in the way of 10; and 54 plans that left instances unread
now read them all. An element of an array stood in the way of 16, its
last element of 4 and its number of 3; 6 more descriptions are lowered
with them. A cast stood in the way of 7, and alone in the way of 5, which
are lowered with it. A bit field whose place in a byte depends on a
value, under a condition, repeated or in a choice of types, stood in
the way of 7, and alone in the way of 5, which are lowered with it:
`some_ip`, `some_ip_container`, `openpgp_message`, `pif` and
`mifare_classic`. `zlib` stood in the way of 3, and alone in the way of
2, `xar` and `swf`, which are lowered since bytes are decoded before
they are read; `png` waited for bytes and strings as values until the
seventeenth measure, and the one instance that `fallout2_dat` left
unread is read. A structure named
through the field that holds it, while it is read, stood alone in the
way of `id3v2_4`, which is lowered (brief, section 14, point 58). A
check on a structure stood in the way of 3 with other things, and kept
six instances of `ubifs` unread: five of them are read, and the one of
`heaps_pak` too. At the thirteenth measure no description more is
lowered, and six more leave nothing unread: an instance with no
position kept instances of 6 descriptions unread, the stream of an
instance those of 3, and an instance that only looked defined by
itself one of `resource_fork` (brief, section 14, point 65). At the
fourteenth nine more leave nothing unread: a division handed to
another structure, a field that is read later, the size of what an
instance reads and an element read again inside itself kept instances
of 11 descriptions unread (point 66). At the fifteenth two more are
lowered, `rpm` and `gguf`, and six more leave nothing unread: a rule
keeps 32 numbers where it kept 16, and nests 256 deep where it nested
32 (point 70). At the sixteenth one more is lowered,
`fasttracker_xm_module`, and three leave nothing unread that were
refused or left some: it, `sqlite3` and `mifare_classic`. A structure
is handed to a type as a parameter, and what the type asks of it is
worked out by whoever hands it (point 73). At the seventeenth five
more are lowered, `zchunk`, `uf2`, `nitf`, `png` and
`php_serialized_value`, and three more leave nothing unread,
`phar_without_stub`, `riff` and `icc_4`: what an expression asks of
bytes or of a string, its length, one of its bytes, the number it
writes, a part of it, is a number kept where the field is read
(point 75). At the eighteenth `ttf` leaves nothing unread, the greatest
of an array being kept as the array is read: its plan has 35 rules and
318 fields where it had 4 and 14 (point 76). At the nineteenth `nix_nar`
is lowered, which puts the names of two entries in order (point 78), and
at the twentieth `avantes_roh60`, which turns a float into an integer
(point 80).

A description is lowered when everything its sequences say is in the plan
and the plan passes the check both engines apply. It is refused when one
construct, anywhere it reaches, has no plan yet: every such construct is
named, with its type and field.

## What "lowered" covers

What the plan reads is the sequence of each type, from the root down,
then its instances read at a position. Kaitai reads such an instance only
when it is asked for; a parser that must say which field covers every
byte has to read them all, and since the seventh measure the plan does.
An instance that cannot be written as a plan yet is left out when no
expression needs it, and the plan says which: 2 of the 191 plans leave
some unread, 7 instances in all. What keeps each of them out is told
by the lowering since, and counted below.

## What stands in the way

Nothing is left in the output but three descriptions that need values:
`bcd`, `dcmp_2` and `protocol_body` are written to be used by another
description, which hands their first type its parameters. A report has
none to give, and counts them apart. Whoever makes a parser can give them
(brief, section 14, point 85): `bcd` and `protocol_body` are lowered with
values, and a test reads bytes with each. `dcmp_2` takes a structure,
which nothing outside a file can give, and no description of the gallery
hands it one. A float
as a value stood in the way of `avantes_roh60` until the twentieth
measure, and an order between bytes in that of `nix_nar` until the
nineteenth. An
element of bytes, a string turned into a number and a part of a string
stood in the way of 2 descriptions each, until the seventeenth
measure. A member of a parameter stood in the way of 2 and a
structure as a value of 1, until the sixteenth measure. No bit field
is refused any more. A rule had 16 slots for the numbers it keeps, and that stood in
the way of three descriptions until the fifteenth measure: `rpm`, which
needs 18, and `gguf` are lowered, and `zchunk` is left with an element
of bytes alone.

## What keeps instances unread

For each instance it leaves unread, the lowering keeps what was refused
when the plan was written with that instance added, alone, to those that
are read. The second table of the output counts it, for the 2
descriptions and their 7 instances, `elf` and `rpm`:

| Construct | Descriptions | Instances | Alone |
|---|---:|---:|---:|
| More than 32 numbers kept by a rule | 2 | 6 | 1 |
| A field that is not read yet | 1 | 1 | 0 |

"Alone" counts the descriptions in which every unread instance is kept by
that construct and no other: 1 of the 2. The greatest of an array kept
one instance of `ttf` until the eighteenth measure. An element of an
array, the length of a string and a string turned into a number kept
one instance each, of `riff`, `icc_4` and `phar_without_stub`, until
the seventeenth measure. A structure as a
value kept 3 instances of 2 descriptions, and a member of a parameter
1, until the sixteenth measure. At the twelfth
measure there were 27 descriptions and 46 instances, and the first
line was an instance with no position, 10 instances in 6 descriptions;
at the thirteenth, 21 descriptions and 31 instances; at the
fourteenth, 12 descriptions and 20 instances, of which 13 instances of
7 descriptions waited for a limit of a plan and for no construct of
the grammar: 16 numbers kept by a rule, 32 levels. With 32 numbers and
256 levels, 6 instances of 2 descriptions still wait for the first,
`elf` and `rpm`, and none for the second.

A refusal is found where its construct is, and that is often not in the
instance. `elf::endian_elf/section_names` was kept, until the twelfth
measure, by a field of the header that is not read yet; until the
fifteenth, the one instance of `dex` by a rule that would keep a
seventeenth number, and an instance of `mach_o` by a number of
variable length nested too deep. An instance that needs another one that
cannot be written is counted under what keeps that other: in `exif`,
until the thirteenth measure, the sub-directory of a field under the
stream of its data. One of the lines is a limit of the lowering and not
a construct of the grammar, 32 numbers kept by a rule: which instance
meets it depends on the order in which they are tried.

The six instances of `ubifs` waited for a check on a structure alone:
five are read since the twelfth measure, and the last, which asks for
the stream of its type while it is read in another, since the
thirteenth. `elf` reads one instance more at the twelfth, and four
more at the thirteenth.

## Instances and their streams

Since the thirteenth measure (brief, section 14, point 65):

- an instance with no position is read where it stands when it takes
  no byte: a size of 0, a type with no sequence, a choice of such
  types, once or a number of times. One that would take bytes stays
  refused, and none is left in the gallery;
- the stream of an instance may be one of two, by a condition, or that
  of an element of an array;
- inside an instance read in another stream, `_io` is the stream of
  the type that has the instance, as Kaitai's suite has it;
- a structure is named through the instance that reads it, as through
  a field.

| Description | Instances unread, before | After | What is left in the way |
|---|---:|---:|---|
| `archive/zisofs` | 1 | 0 | |
| `network/rtcp_payload` | 2 | 0 | |
| `image/exif` | 2 | 0 | |
| `image/jpeg` | 2 | 0 | |
| `filesystem/ubifs` | 1 | 0 | |
| `macos/resource_fork` | 1 | 0 | |
| `executable/elf` | 6 | 2 | the sixteenth number of a rule, a field not read yet, a size that is not fixed, an instance asked for by what is read in it |
| `executable/mach_o`, `mach_o_fat` | 2 each | 1 each | a plan nested more than 32 deep |
| `macos/ds_store` | 1 | 1 | the sixteenth number of a rule, where it was an instance with no position |
| `executable/microsoft_pe` | 1 | 1 | a field that is not read yet, where it looked defined by itself |

Three rows of the table above grew by what these descriptions now meet
first: the sixteenth number of a rule (`ds_store`), a field not read
yet (`microsoft_pe`), and 32 levels, alone in the way of `mach_o` and
`mach_o_fat`. An instance of `elf` asks for the names of the sections
from inside a section that the instance holding those names reads:
Kaitai reads an instance when it is asked for and so reads the outer
one whole first; a plan reads the instances of a structure with the
structure, and refused it by a name of its own until the fourteenth
measure.

## Values handed between structures

Since the fourteenth measure (brief, section 14, point 66):

- a division is handed to another structure: the divisor is made safe
  where the value is handed, and whoever uses the value fails when it
  was zero;
- an instance that nothing names where sequences are read is handed
  what it asks of the structures above it once they are read to their
  end: a field that comes later, the whole of an array of which a part
  was read. The rule that hands it reads itself ahead first;
- an instance read at a position has the size its description says, as
  a field has, and a field of no byte under a condition leaves its type
  a size;
- an element of an array that is read again for another is read for
  what it gives back alone.

| Description | Instances unread, before | After | What is left in the way |
|---|---:|---:|---|
| `font/pcf_font` | 3 | 0 | |
| `log/mcap` | 4 | 0 | |
| `filesystem/vdi`, `vfat`, `ext2` | 1 each | 0 | |
| `serialization/chrome_pak`, `firmware/broadcom_trx`, `game/dune_2_pak` | 1 each | 0 | |
| `executable/microsoft_pe` | 1 | 0 | |
| `hardware/mifare/mifare_classic` | 4 | 3 | the sixteenth number of a rule, a structure as a value |
| `executable/elf` | 2 | 6 | the sixteenth number of a rule |
| `filesystem/tplink_minifs` | 2 | 2 | the sixteenth number of a rule, where it was a field not read yet |

`elf` leaves more unread because more of it is read: its plan has 53
rules and 237 fields where it had 23 and 137, and the six instances it
leaves each need a seventeenth number in their rule. `gguf`, which
stays refused, is now refused for that limit alone.

## What a type is handed whole

Since the sixteenth measure (brief, section 14, point 73), a parameter
that is a structure, a stream or an array is handed whole: the rule of
the type keeps no number for it, and takes one number for each thing
it asks of it, which whoever reads the type works out with the argument
in place of the name of the parameter.

| Description | Before | After |
|---|---|---|
| `media/tracker_modules/fasttracker_xm_module` | refused: a structure as a value, a member of a parameter | lowered, 15 rules, 84 fields, nothing unread |
| `database/sqlite3` | 3 rules, 33 fields, 1 instance unread | 14 rules, 64 fields, nothing unread |
| `hardware/mifare/mifare_classic` | 13 rules, 36 fields, 2 instances unread | 15 rules, 39 fields, nothing unread |
| `macos/resource_compression/dcmp_2` | refused: a member of a parameter, parameters on the first type | refused: parameters on the first type, alone |

The command takes as long as it did: by the worker, three runs of each
binary, one after the other, a release build, 0.44, 0.43 and 0.40 s
before and 0.42, 0.41 and 0.44 s after.

## The limits of a plan

Since the fifteenth measure (brief, section 14, point 70):

- a rule of a plan may keep 256 numbers where it kept 16, and its
  operations and numbers may nest 256 deep where they nested 32. Both
  engines give a rule the slots it says, and count a rule as deeper
  for the slots and the nesting it has past the old limits, so that
  the deepest run needs the stack it needed;
- the lowering writes rules that keep 32 numbers at most, a bound of
  its own.

| Description | Before | After | What is left in the way |
|---|---|---|---|
| `archive/rpm` | refused | lowered, 1 instance unread | a field that is not read yet, the thirty-third number of a rule |
| `ml/gguf` | refused | lowered, nothing unread | |
| `executable/dex`, `macos/ds_store` | 1 instance unread each | 0 | |
| `executable/mach_o`, `mach_o_fat` | 1 each | 0 | |
| `filesystem/tplink_minifs` | 2 | 0 | |
| `hardware/mifare/mifare_classic` | 3 | 2 | a structure as a value |
| `executable/elf` | 6 | 5 | the thirty-third number of a rule |
| `archive/zchunk` | refused | refused | an element of bytes, alone |

The lowering does not go to the 256 numbers of a plan. An instance
that is left out for the numbers it needs is worked on until the bound
is met, and that work grows fast with the bound. With the lowering at
256, the output has the same counts and other names for what keeps
the instances of `rpm` and `elf` unread, and the command took 378 s,
measured once, `elf` alone 277 s; with 64, 2.0 s, measured once. With
32 it takes 0.53 to 0.76 s over five runs, where it took 0.40 to 0.43 s
over three before this measure, on a machine that was doing other
work each time. That work had no bound of its own (point 70).

It has one since (point 74): a lowering takes 4 194 304 steps at
most, and a try an eighth of that. The output of this report is the
same bytes with it. The whole gallery takes 672 934 steps, `elf`
363 797 of them, and lowers in 0.322, 0.323 and 0.322 s, a release
build, the machine doing other work:

```sh
cargo test --release -p trame-ksy --test lower_work_steps -- --ignored --nocapture
```

The bound of 32 numbers was tried again under it, by the worker:
with 64 the gallery takes 0.70 s and nothing more is read; with 256,
2.6 s where it took 378 s, and less of `elf` is read, its tries
meeting the bound on work.

## Casts

A cast (`x.as<type>`) is lowered since the ninth measure, wherever a
description has an expression.

To an integer (`u1` to `s8`, with or without a byte order), a number
keeps its value. When the type cannot hold it there is no match, only
where Kaitai looks for the value; it is not cut to the size of the type.
Eight bytes hold every number of a plan, so `.as<u8>` and `.as<s8>`
change nothing: a negative number seen as `u8` is the number of the same
64 bits, which `vlq_base128_le` relies on.

To a type of the description, the structure is asked what a structure of
that type is asked: its numbers, its instances, its bytes and strings
compared with constants, its arrays, the size of its stream, and the
stream itself for an instance read there. The structure may be a field,
an instance, an element of an array, `_` in `repeat-until`, `_parent`,
`_root`, an argument. A field with a choice of types keeps one more
number, which says which of them was read. Asking a member of another
type than the one read, or of a field that was not read or was left as
bytes, is no match, only where Kaitai looks for the member.

Refused by name: a cast to `bool`, to bits, to a float, to a string, to
bytes, to `struct`, `io` or `any`, to an array (`.as<type[]>`), to a type
that is not found, to a type that the field never reads, and a cast in a
computed instance that depends on where the stream is.

Five descriptions are lowered with it: `vlq_base128_le`, `java_class`,
`standard_midi_file` and `google_protobuf` with nothing left unread, and
`tplink_minifs` with two instances unread. `dex`, which imports
`vlq_base128_le`, leaves 1 instance unread where it left 4.

## Arrays as values

An element of an array (`entries[i]`, `entries.first`, `entries.last`)
and the number of its elements (`entries.size`) are lowered since the
eighth measure, for numbers and for the members of structures, under the
three kinds of repetition, and for arrays inside elements
(`rows[i].cells[j]`).

A plan has no memory for the elements of an array. It keeps where the
array starts and how many elements it has, and an element that an
expression names is read again from its bytes, without its fields. When
every element has one size known before anything is read, its place is
computed; otherwise the elements before it are read again first, so
naming each element of such an array in turn costs the square of its
length. Two elements need no reading: the last one read, and the one
before the element being read (`entries[_index - 1]`), whose numbers are
still where the repetition put them.

An array may be named from elsewhere: of a structure read before
(`header.entries[i].len`), of the one above (`_parent.entries[i]`), of
the first (`_root.entries[i]`), through a computed instance, and an array
that is an instance read at a position.

An element that is not there is no match only where Kaitai looks for it:
not in the side of `?:`, `and` or `or` that is left alone, nor in an
instance whose `if` does not hold. A value that one structure works out
for another carries a second number that says whether its element was
there, and only what uses the value fails.

Refused by name: the least and the greatest element; an element that is a
string or a float; an element of bytes, of a string, of a parameter or of
a list written out; an element of the array being read other than the
one before; an element read again by a structure inside that element,
which would cost without end; an element whose reading takes what cannot
be named from where it is asked; and an element in a computed instance
that depends on where the stream is.

## Instances read at a position

An instance with a `pos` is read since the seventh measure, with the
operation that reads somewhere else and comes back. It is read once each
time its type is read: after the sequence, in the order instances are
declared, or before the field whose expressions first name it. It is a
field like another, and in the data it comes after the fields of the
sequence, wherever its bytes are. Two fields may cover the same bytes.

Its position counts from the start of the stream its type is read in, up
to the end of that stream, or of the stream that `io` names: that of a
structure above (`_root._io`, `_parent._io`) or of one read before
(`header._io`). A negative position does not match.

Which instances can be written is found by trying: the plan is written
with those that expressions need, then with all the others, then by
halves where that fails. Refused by name when an expression needs one:
an instance with no position, an `io` that is not the stream of a
structure, and `_io` in the size or the arguments of an instance read in
another stream.

A computed instance that names the place in the stream (`_io.pos`) keeps
the value of its first use before a field: it was worked out again at
each use, and an instance read "where my type starts" was read where the
type ends. A real file showed it (`common/riff`).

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
bytes or strings (`<`), two strings that are read joined to each
other, any other encoding, and a string in UTF-16 that a terminator
ends, since the lowering ends it at the first zero byte where Kaitai
ends it at two (see the brief, section 14). `to_i`, `min` and `max`
were refused too, until the seventeenth measure.

## What bytes and strings are asked for

Since the seventeenth measure (brief, section 14, point 75), what an
expression asks of bytes or of a string is lowered: how long they are
(`size`, `length`), one of their bytes at a place that is written
(`x[0]`, `first`, `last`), the least and the greatest (`min`, `max`),
and the number that a string writes (`to_i`, in a radix that is
written). Each is a number, worked out once where the field is read,
in the bytes that are the value, and kept in a slot of the rule: one
slot for each thing asked of a field.

A string that an expression makes is kept nowhere, and can only be
compared with constants: bytes read as text (`to_s`), a string
reversed, a string joined to a constant, and a part of a string
(`substring`) between two places that are written. A constant that an
instance names is that constant where it is compared.

| Description | Before | After |
|---|---|---|
| `image/png` | refused: an element of bytes, a part of a string, `to_s`, the length of a string | lowered, 169 rules, 514 fields, nothing unread |
| `image/nitf` | refused: a part of a string, a string turned into a number | lowered, 24 rules, 180 fields, nothing unread |
| `archive/zchunk` | refused: an element of bytes | lowered, 10 rules, 41 fields, nothing unread |
| `firmware/uf2` | refused: the first and the last of bytes | lowered, 6 rules, 27 fields, nothing unread |
| `serialization/php_serialized_value` | refused: a string turned into a number | lowered, 14 rules, 41 fields, nothing unread |
| `image/icc_4` | 10 rules, 49 fields, 1 instance unread | 96 rules, 326 fields, nothing unread |
| `archive/phar_without_stub` | 8 rules, 33 fields, 1 instance unread | 22 rules, 75 fields, nothing unread |
| `common/riff` | 8 rules, 22 fields, 1 instance unread | 8 rules, 23 fields, nothing unread |
| `archive/nix_nar` | refused: bytes as a value, the least, the greatest and the size of bytes, an element read again inside itself | refused: an order between bytes, alone |

What has no answer is a file that does not match, only where the value
is looked for: the first byte of no bytes, a string that writes no
number, a part that the string does not have. Refused by name: a place,
a radix or the places of a part that are worked out; `to_i` and a part
in UTF-16 or UTF-32; the length of a string in an encoding other than
ASCII, UTF-8, UTF-16, UTF-32 and those of one byte for each character;
a number written as text (`n.to_s`); two values that are both read,
compared, ordered or joined.

The command takes 0.353, 0.348 and 0.350 s, a release build, the
machine doing other work, where it took 0.322, 0.323 and 0.322 s: the
lowering of the gallery takes 744 672 steps where it took 672 934
(point 74), and `png`, which is lowered now, 66 636 of them. The
worker counted instructions with callgrind, which the load of a
machine does not move, before the lowering had a bound: 7.3 % more,
of which 0.3 % for the descriptions that did not move.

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

Seven descriptions had bit fields a plan did not say. In all of them,
where the bits are depends on a value: a bit field under a condition (3
descriptions), repeated (2), or one of the types a value chooses among
(2). Since the tenth measure they are lowered: the lowering follows, for
each field, how many bits of a byte may be taken where it starts, and a
slot of the rule says which when several can be. Five of the seven are
lowered with it; `bcd` and `dcmp_2` need values for the parameters of
their first type. What is still refused of bit fields, by name, is met by no
description of the gallery or of Kaitai's test suite (brief, section 14,
point 51).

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
- Kaitai reads an instance when it is asked for, and a plan reads them
  all: a file in which an instance that nobody asks for cannot be read
  does not match. One under an `if` that does not hold is not read.
- Structures that instances put inside one another without end, as a
  directory that holds itself, go as deep as an engine goes, which is an
  error and not an answer.
- An array that is not read because its `if` does not hold has no
  element and its number is 0; Kaitai stops with an error there.
- A repetition whose element reads no byte does not match: every round
  of a plan must move forward. Real files have such elements: a page of
  an Ogg file with a segment of length 0.
- A number cast to a type that cannot hold it is a file that does not
  match, where the user guide says nothing of numbers. A member asked
  through a cast of a field that was not read is no match, where a plain
  field that was not read is 0.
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
- Instances are tested on bytes for each thing a position and an `io` may
  be, read before the field that names them, under each byte order, in
  cycles of definitions, and in the data.
- Arrays are tested on bytes for each form, each kind of repetition, each
  place an array may be named from, both bounds of an index, and each
  refusal by name.
- Casts are tested on bytes for each integer type at both ends of what it
  holds, for each place an expression goes, for each thing a structure
  seen as a type may be named from and asked, and each refusal by name.
  The tests of the repository run the reference engine; the worker ran
  the same 26 through both engines from outside it, and they agree.
- 21 050 descriptions made from those of the gallery by changing
  expressions at random were handed to `trame check` with an empty file.
  More than 10 700 reached the lowering, and 4 637 of those became plans
  that were run. None made the command stop otherwise than with an answer
  or a refusal. The tool that makes them is not in the repository: this
  is a check that was made, not a measure that can be made again.
- The plans of 117 formats are run on real files by both engines, which
  agree on every one: see the
  [report on the corpus](2026-12-22-corpus-read.md). The other lowered
  descriptions have no file yet: for them "lowered" says that a plan was
  written, not that it is right.
