# Structures

Navigation, parents, `valid`, and what one structure hands to another.

## Point 24. A number out of a rule

An expression that names a field of a
structure (`header.len`) is what stops most descriptions of the
gallery: 77 of 194 (report of 2026-12-22 on the lowering). Either the
type is written inside the rule that asks, or rules give numbers back.
Taken for now, to confirm: rules give numbers back. A rule says what it
gives, worked out where it ends, and a call says which slots take it.
Writing the type inside the rule that asks would make one piece of
code for each place a type is used, where section 5.8 wants a piece
compiled once and used again, and would spend the sixteen slots of the
asking rule on the numbers of the type it holds. What a rule gives is
part of its key: asking a type for one more number makes another unit.
The lowering uses it: a rule gives what any field that reads its type
is asked for, and each call keeps what its own field is asked for.

## Point 58. Navigation, the parent key, more of `valid`, and two refusals less (5.2, step 2 of 11.1)

As built, to confirm. Kaitai's guide says
little of these, and its suite less: each reading below is trame's
unless said, and Kaitai's code would settle several if it is read
for more than bit fields, which is an open question to the
maintainer. The first one to confirm is the fourth.
- **`_root` in a first type that reads itself.** The guide says
  `_root` is "the very top-level type". A first type that a field
  reads again, from its own description, has the outermost
  structure as its root, not itself: it is lowered twice, the
  second time as a rule named `t@again`. A first type read from
  another description is a root of its own, as before;
- **the `parent` key** is read: an expression names the structure
  that is the parent of what the field reads, and `parent: false`
  says there is none. A structure that has no parent is read as
  long as it asks nothing of it; what it would ask is refused by
  name. The array or the fields of a parent are named only when
  every parent is of one known type. In text and in a composite
  the key stays refused;
- **`valid` on a structure** holds its `expr` form only, with `_`
  as the structure: the field the check is on can be named in it.
  A structure compared as a whole (`eq`, `min`, `max`, `any-of`,
  `in-enum`) stays refused, `valid/on a structure`;
- **a structure named through the field that holds it, while it is
  read** (`_root.tag.header.size` inside what `tag` reads). The
  guide is silent, and a parser that sets a field once its
  structure is read whole has nothing there yet. trame gives what
  is read so far, and only when one field, of one sequence, reads
  the type, once. One description of the gallery asks for it,
  `id3v2_4`, which is lowered for it; in the one file of the corpus
  that has padding the size it works out is -10, by the
  description's own sum, and the file does not match. To confirm
  before anything is built on it;
- **`min` and `max` on bytes and strings.** The order is that of
  the first byte that differs, and what starts another is less
  than it: the suite agrees ("PA" is at least "P", and fails a
  `max` of "P1"). What is ordered is the value without its
  terminator and its padding. A string is ordered against
  constants written in ASCII, in an encoding that writes ASCII as
  itself (ASCII, UTF-8, and every encoding since point 89): any
  other is refused, `valid/min or max
  on a string that is not ASCII`. A bound holds 64 bytes at most,
  refused beyond, `valid/min or max of more than 64 bytes`;
- **`valid` on a float**, all its forms but `in-enum`: a float that
  is not a number is in no range and equal to nothing; the two
  zeros are equal; a float of 4 bytes is compared as the number it
  is, so a bound that no such float is stands between two of them;
  bounds are numbers written out, and a whole number beyond 2^53
  is refused by name;
- **an element of a list written out** (`[a, b, c][i]`): every
  element is worked out, so a division by zero in any of them is
  no match; a place below zero or past the end is no match where
  the element is used. A list of bytes written out stays
  `expr/element of bytes`;
- left refused, by name, until point 66: a division handed to
  another structure (`expr/division handed to another structure`),
  which needs the divisor checked where the structure is read;
- **the judge of the suite copies the first type as another
  description** to ask the engines for a computed value, which
  makes that copy a root of its own: the lowering gives the
  outermost root, its tests hold it, and `nav_root_recursive`
  still fails in the suite's table. With the copy nested in the
  first type instead, tried and not kept, it passes and
  `nav_parent_recursive` fails on a cast. The judge needs another
  way; it is not changed here.

Measured (reports of 2026-12-22 on the suite, the descriptions and
the corpus): 303 of the 339 descriptions of the suite are lowered,
where 297 were, and 277 specifications pass, where 271 did; 181 of
the 194 of the gallery, where 180 were, 154 with nothing left
unread, where 152 were; in the corpus the three files of
`id3v2_4` are read, two in part and one that does not match, and
both engines give the same data for the 223 files that match.

## Point 66. Values handed between structures (5.2, points 36, 58 and 65)

As built in the lowering, with no change to a plan or to an
engine. Kaitai's behaviour is taken from the guide and the suite;
where both are silent the worker chose, and each choice is a
reading to confirm. Four refusals are lifted or narrowed.

**A division handed to another structure**
(`expr/division handed to another structure`, gone). Where a value
is handed to a structure or given back by one, a divisor that may
be zero is made 1 where it is zero, and the value is told as not
there: what uses it does not match, and what does not use it reads
on. Chosen: a quotient by zero that nothing asks for is nothing,
as an instance that is never asked for.

**The size of what an instance reads** (`expr/_sizeof of what has
no fixed size`, kept for the rest). The guide says nothing of
`_sizeof`; the suite gives it for a number, for bytes of a
constant size, and for a structure as the sum of its fields.
Chosen: an instance read at a position, or a field of what it
reads, has the size its description says, as a field of a sequence
has; and a field under a condition leaves its type a size when it
takes no byte where it is there (a size of 0, a count of 0),
except where it would end a byte that bit fields began (every
field counts since, point 93). Still
refused under the same name: a field under a condition that takes
bytes, one read to the end of its stream or to a terminator, a
count that is not constant, a computed instance, a choice of
types, a type inside itself.

**A field that is read later** (`expr/field that is not read
yet`, kept for a sequence that asks). Kaitai reads an instance
when it is asked for. Chosen: an instance that nothing names where
sequences are read is asked for once the file is read. What it
asks of the structures above it is handed to its structure once
they are read to their end: a field that comes after the
structure, something of a structure or of an array read after it,
the size of an array of which a part was read, which is then the
size it has in the end, or an instance that itself waits. The rule
that hands such a value reads itself ahead first, for its values
alone, then reads for good: its bytes are read twice. What is not
known in the run ahead is not read there. How far the lowering
looks through instances that wait has a bound, 16, tested; beyond
it the value is refused as `instance/defined by itself`. A type
that holds itself and would read itself ahead was refused by a name
of its own; it is read now (last section).

This lifts what point 65 left: an instance of a structure read
inside the instance `x`, that asks for `x`, is read.
`instance/asked for by what is read in it` stays for a sequence
that asks, which Kaitai cannot read either.

**An element read again inside itself** (`expr/element read again
inside itself`, kept where the reading would not end). An element
of an array that is read again to find a value is read for the
values it gives back alone, and reads no further. So an element
may ask for the one after it, or for the last, once the array is
read.

Readings to confirm, besides those above:
- the moment an instance is asked for is decided by what names it:
  the data of a file is what a parser gives when every instance
  that no sequence needs is asked for after the file is read. An
  instance that a sequence names is read when that sequence is, as
  before;
- a value that is not there, a quotient by zero or a field under a
  condition that does not hold, stops what uses it and nothing
  else.

Five existing tests counted on refusals that are lifted and now
expect a plan or its data: three of the lowering, one of instances
asked for from inside (point 65), and the test of the judge's
second way (point 62), whose division is now asked from around.

Measured, by the commands of the reports, at the head of the
branch: of the gallery, 169 descriptions are lowered with nothing
left unread, where 160 were, and 12 leave 20 instances unread,
where 21 left 31; none more is lowered, 181, and `gguf` is refused
for one construct where it was for two. Of the descriptions of the
suite 304 are lowered, 301 with nothing left unread, where 300
were, and 283 specifications pass, where 282 did:
`instance_io_user`, 4 asserts of 4. Of the corpus, the same files
are read and the engines agree on all 268; 132 give every byte to
a field, where 129 did, the three of `chrome_pak`, and six files
give 3 265 bytes more. Three lines move the wrong way, each for
more being read: the plan of `elf` leaves 6 instances unread where
it left 2, and two files have instances left out that had none,
557 in `gcc-amd64-mingw-exec` and 1 in `fat12.raw`. The reports
say why for each; a parser that reads on demand fails on those 558
too when they are asked for.

Raised:
- **the limit of 16 numbers kept by a rule is now the first thing
  in the way**: it refuses 3 descriptions of the gallery and keeps
  11 instances unread in 5 others, `elf` among them (point 56).
  Point 70 answers it;
- **a computed instance is written out at each place that names
  it**, so the lowering grows as a power: a chain of values that
  each name the next five times takes about five times longer for
  each value added. Measured with `trame check`, built for
  release, on a file of one byte and a description of one field
  `a`, of n computed instances that are each the next added to
  itself five times, the last being `a` so added, and of one
  instance read at 0 whose size names the first: 0.5 s for 8
  values, 2.7 s for 9, 16.5 s for 10, on the machine of the
  reports while it was busy. The fault was there before this
  change: 2.5 s and 12.1 s for 9 and 10 at the branch below. No
  description of the gallery or of the suite is near, but one that
  a search writes could be, and a search has a limit (CLAUDE.md):
  the lowering needs a bound, or to keep what it wrote;
- a rule that hands a late value reads its bytes twice: the cost
  is not measured on long files;
- the importer accepts a field and an instance of one name (point
  36), which this change meets again.

Left, with what each would take: decoded bytes read from outside
the structure that decodes them (done since, point 92), an instance
with no position that takes bytes and a stream as a parameter, as in
point 65; a
sequence that asks for what is read later, which no reading order
gives.

## Point 73. A structure, a stream or an array handed to a type (5.2, points 38, 65, 66 and 70)

As built in `lower/params.rs`, to confirm.

**What is handed.** A rule takes numbers and keeps numbers:
nothing of it holds a structure. A parameter that is a user type,
`struct`, `io` or an array is handed whole: its slot holds
nothing, and the argument is worked out nowhere. What its type
asks of it (`header.len`, `stream.size`, `blocks[0].foo`) is a
number that the rule takes after its parameters, as it takes what
it asks of the structures above it (point 66), and whoever reads
the type works that number out with the argument in place of the
name of the parameter. So a parameter handed on to a third type,
a member that is a structure, an instance or a cast, and
`_io.size` are what they are of the argument. A stream that is
handed is where it starts and how many bytes it has, and an
instance may be read in it (`io: stream`). An array is its size
and those of its elements that are named by a place written out;
of a list written out, the element is the one written there.

**Where a stream stands** (`x._io.pos`, `x._io.eof`) is told in
two cases: of a structure read in bytes of its own, it is what
its rule gives back when its sequence ends; of a structure with
no bytes of its own, asked where the one that holds it is read,
it is the place there.

**What it costs.** One slot for the parameter, one for each
number asked of it, one more for a number that may fail to be
worked out. A member of a parameter is asked through 32 names at
most (`lower::MAX_NAMES`, which is `MAX_KEPT`): a type that hands
itself a member of its own parameter asks for one name more each
time everything is written. Beyond, it is refused by name, with
a test.

Chosen by the worker where the user guide and the suite are
silent, to confirm:
- the argument of a parameter handed whole is worked out nowhere:
  a fault in it is seen only if something is asked of it;
- what a parameter declares is not compared with what it is
  handed;
- a parameter of type `any` is not taken as a structure, and
  stays refused;
- where a stream stands that the structure which hands it, or
  one above, still reads, is refused to the type that is handed
  it, and not told as it stood at the call (`expr/place in a
  stream that is still read, asked from another structure`);
- a structure with no bytes of its own asked for `_io.pos` from
  another structure is refused too, even where its holder has
  bytes of its own and the answer would be exact;
- one type of a choice with no bytes of its own is refused
  (`expr/stream of one type of a choice, with no bytes of its
  own`): nothing it gives back says which type was read;
- a cast of a structure that is handed, to a type it never is,
  is `expr/cast to a type that is never read there`;
- the bound of 32 names.

**Not done.** `expr/a float as a value`, one description of the
gallery (`avantes_roh60`, `f4.to_i`): it wants the bits of a
float kept where the field is read, and a reading of what is no
number, of the infinities and of what does not fit. An element
of an array of streams as the `io` of an instance; an index that
is worked out on an array that is handed; a parameter of type
`any`.

**Measured** by the integrator at the head of the code: the
gallery, 184 lowered and 178 with nothing left unread, where 183
and 175; Kaitai's tests, 318 and 316, where 305 and 302; the
suite, 300 specifications pass where 286 did, 1 345 asserts of
1 364 hold, and no specification that passed stops passing; the
corpus, the engines agree on 276 files of 276, where 273. Three
of the fourteen specifications pass on the evaluator alone:
every assert of `params_pass_array_int`, `_str` and `_struct` is
on an element or on the size of an array, which no engine works
out yet. Two lines of the corpus move the wrong way and are
explained in its report: two files of `fasttracker_xm_module`
that were not run do not match, for a table the description
reads at a size the file does not have; two files of `sqlite3`
have instances left out, of an instance that was not read
before. Lowering the gallery takes what it took.

Tests that existed were changed where they counted on a refusal
that is lifted: three cases taken out of a list of refusals in
`lower.rs`, two in `instances_streams.rs`; in
`casts.rs` one refusal has its narrower name, and the test
that a cast of a parameter is refused now holds that it is read.

Raised by the worker in what was there, not changed:
- `_parent._io.pos` is told as the stream of the parent stood
  when the child was called (where it stands since, point 100);
- an argument such as `child(_io.pos)`, on a field that has a
  size, is worked out before the bytes of that size are taken;
  the sample of the guide suggests after, and the suite does not
  settle it (after since, point 99);
- a computed instance `value: _io.pos` of a structure with no
  bytes of its own, asked from another structure, is worked out
  where the rule of that structure ends: a probe gave 4 where
  Kaitai, which works it out when it is first asked, would give
  6. It is not in the list of where a plan and Kaitai differ;
- a parameter with no type is bytes in the guide, and an integer
  for the lowering.

## A structure handed from inside an element, or read ahead inside itself

As built in `lower/lists_handed.rs`, `lower/noted.rs` and `lower/later.rs`, to
confirm.
- A function is handed a structure as the run recorded it, and an element that
  is read again records nothing. So an array is written down as it is read when
  a function is handed a structure that is inside any of its elements, or when
  its elements hand structures themselves and something is asked of them: each
  gives its places and its values once.
- Still refused by name: a structure handed before it is read, and a value of a
  type that hands structures, where its rule would read itself ahead for it.
- A type that is read inside itself, and hands what it reads later to what it
  holds, is told when it is read ahead, and then reads nothing ahead itself. A
  structure at some level is so read once for each level around it and once
  more. The depth of a plan (`MAX_DEPTH`) and the steps of a run bound it: past
  either the run ends with an error, which a test holds.
