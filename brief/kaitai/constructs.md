# Every construct of Kaitai

What is read, what is left, what is refused, in the descriptions of the gallery and beyond.

## Point 81. What is left of Kaitai to read (11.1, step 2)

Looked for on
2026-12-23 with one small description for each construct of the user
guide, on top of what the two repositories say. Writing is not in
the list (point 82).

**The data is wrong**: a `u8` of 2^63 and more is compared, divided
and written as text as a negative number (point 22): `a > 5` is false
of 18446744073709551615, though the data shows the right number
(done since, point 87).

**Not in the data, or not whole:**
- a computed instance (`value:`), whatever its type. Expressions use
  it and the data does not have it: the gallery has 819 of them
  (done since, point 86);
- an instance read in the stream of bytes that were decoded, asked
  from outside (`io: a._io` where `a` has a `process`): left unread;
- a string in an encoding other than the nine that are known: its
  bytes are given, with the name of the encoding (point 89 reads all
  those of Kaitai);
- 7 instances of `elf` and `rpm`, 6 of them because a rule keeps 32
  values (read since, point 105).

**Refused:**
- `params` on the first type: nothing gives them a value (done since,
  point 85);
- a `process` that calls code outside the description (done since,
  point 84), and an opaque type (`ks-opaque-types`; done since, point
  95);
- a string or bytes handed to a type as a parameter;
- `valid` on a string or on bytes, with other than a constant;
- a question asked of a value that is made: `(a + b).length`,
  `n.to_s.length`; a float written as text; an array compared with a
  list; a string compared with bytes read as text.

**The run gives up**: an instance of the first type that is of the
first type (`cast_to_top`). Every instance is read, where Kaitai
reads one when it is asked for (point 36).

Order proposed, awaiting the maintainer: computed instances in the
data and the `u8`, which are about the data being right; then the
parameters of the first type, which the demonstration of 11.2 needs;
the functions of `process` (point 84); instances read when asked for;
then the strings.

## Point 88. Every construct of Kaitai, tried (5.2, point 81)

The grammar that
the compiler of Kaitai accepts was read on 2026-12-23 (revision
`469a5bcb` of `kaitai_struct_compiler`): the keys of a description,
its types, the operators and the methods of its expressions, its
special names, its 35 encodings. Each construct is a small
description of `crates/trame-cli/tests/constructs.rs`, over the same
bytes, with the value it gives. An expression is tried twice: in the
data, and where a plan decides with it.

Of 598 cases, 472 hold. The 126 others are the list `GAPS` of that
file, by name, and the test fails when the list says more or less than
what is missing. No case gives a wrong value: each gap is refused by
name, or told. They are few families:
- **a string or bytes as a value** in a plan: given to a type as a
  parameter, made and then asked something, chosen by a condition,
  the least and the greatest of strings, a case or a `valid` that is
  not a constant. A plan keeps numbers only;
- **encodings**: 26 of the 35 of Kaitai's list, and four outside it
  that its languages read (done since, point 89);
- **methods and syntax that the user guide does not have**: `to_b`,
  `index_of`, the remainder of a float (done since, point 90), two
  strings side by side, `.5`, `_on`, `ks-zero-copy-substream` (done
  since, point 93, but for `to_b` and `index_of` in a plan);
- **the stream of another structure**: an instance that reads bytes
  decoded for it (done since, point 92), `_io.pos` and `_io.eof` in
  the data (done since, point 93).

What these cases do not show, known from the test suite and the
gallery: an instance read when it is asked for (point 36), opaque
types (point 84, done since, point 95), a rule that keeps more than 32
values, and the descriptions that Kaitai refuses and trame accepts
(point 44, done since, point 94).

## Point 94. Descriptions that Kaitai refuses (5.2, points 44 and 88)

As built
in `trame_core::typing` and `trame_ksy::check`, to confirm. Of the 156
descriptions of the suite, 43 were refused. Now 144 are, each at the
place that its file states, in words of trame; 10 are read with a
warning, as Kaitai's compiler does (the usual name of an encoding,
`len_` and `num_` before the name of what they measure); 2 have nothing
wrong, and are only imported by some that have. None of the gallery nor
of the rest of the suite is refused.

**What is looked at**: the text of each file (keys, ids, bytes,
versions, a key written twice), then what the importer says, then what
each expression is and what its place wants, over all the files. All the
faults found are told at once, one line for each. A library that no file
holds is looked at in the same way when a parser is made of it. A type
that is not found is a fault, but in a description that sets
`ks-opaque-types`.

Chosen by the worker, to confirm:
- the command tells the warnings with `--warnings` only, and the library
  with `Parser::warnings`;
- some of what Kaitai refuses is taken: a whole number for a parameter
  that is a float (point 80), `contents` with `valid`, several keys of
  `valid` together, `valid: {}`, `zlib(...)`;
- a parameter with no type is bytes here, as the user guide says, and a
  whole number in the lowering (point 73);
- an expression, with the values it names, is followed through 256
  levels at once; a chain of instances has no bound;
- `ks-version` is taken from 0.6 to 0.12;
- what composites, type parameters and layers hold has no kind: nothing
  is told of it.

**Measured by the worker**: the reports on the gallery, the suite and
the corpus are the same but for one line, the description
`imports_params_def_enum_imported`, of which the refused expressions
are named otherwise. The check of the whole gallery takes 38 ms, beside
64 ms to read it.

## Point 98. A description says what the compiler of Kaitai reads in it (5.2, points 93 and 94)

As built, to confirm. The importer was read again
beside the compiler, key by key, and what differed is taken away:
- in a list of `contents`, a text that is a number and nothing else is
  that byte: `['65', '0x42']` is `AB`. Numbers are those of YAML 1.1;
- `off`, `no`, `yes` and `on` are booleans before a key asks for
  anything, so `0: off` names a value `false`; `.5` is a number; a key
  with nothing after it is refused, not an empty text;
- `xor`, `rol` and `ror` with no parentheses, and `zlib` with some, are
  functions of these names; `()` with nothing inside is refused; a comma
  may stand after the last argument of a type, not of a process;
- refused by name, as there: an encoding on what is no string; an enum
  on what is no integer; `valid` said in several ways, in none, or
  beside `contents`; `process` or `parent` where nothing takes them;
  `process` on a structure with no size; `doc` in a choice.

**Left**: an alias of YAML, `process` beside `contents` or `valid`, and
`process` on a string among the cases of a choice are refused, and
Kaitai reads them; `id: on` names a field `on`, and `true` in Kaitai;
what is imported is looked for among the descriptions that a file
imports itself, and Kaitai looks among all that are loaded.

## Point 99. Paths, terminators, sizes and arguments as in Kaitai (5.2, points 89 and 93)

As built, to confirm; no engine changed. Each of these gave
another value than Kaitai, or was refused:
- each name of a path of types is looked for outwards, from the type
  that the name before it found;
- `include: true` with `consume: false`: the value has its terminator,
  and what follows is read from the terminator on;
- a `terminator` that is written is one byte in any encoding; only a
  `strz` that says nothing ends at a zero as wide as its characters;
- `_sizeof` and `sizeof<>` add up bits with nothing between: `b4`, `u1`
  and `b4` are 2 bytes, though reading them takes 3;
- what a type is handed is worked out once its bytes are read, when they
  have a size or a terminator: `_io.pos` is past them. So it is for a
  type that a function reads (point 95).

Chosen by the worker, to confirm:
- padding with the byte that ends a string is not taken off, as there;
- a field that keeps its terminator and leaves it, repeated to the end
  of the stream, never ends in Kaitai, and is no match here;
- an instance that depends on where the stream is, and that these
  arguments may be the first to ask for, is refused by name where it is
  not known which of two moments comes first.

## Point 105. Every description of the gallery read whole (5.2, points 38, 56, 70, 74 and 75)

As built in `lower/{later,scope,arrays,paths}.rs`, to
confirm. Two descriptions still left instances unread, `elf` and `rpm`,
as a rule would have kept more than 32 numbers. The bound has not
moved: fewer numbers are kept.
- A slot is used again once its number is of no use: those handed to a
  structure once it is called, those that say where an element is once
  it is read.
- An element read again is handed only what the values asked of it
  need, and leaves unread the instances that need the rest. A structure
  that is read for good is not handed what only an element read again
  uses.
- An element of an array of one steady size, as the section headers of
  `elf`, is found by its place: those before it are not read again.
- A value of `_root` has one name however far it is asked from, where
  it had one for each way to it.

The 191 descriptions of the gallery that need no values for their
parameters are now read with no instance left unread
(`trame-ksy/tests/lower_gallery_whole.rs`, where the submodules are).
The most numbers kept by a rule are 30, in `gguf`.

Chosen by the worker, to confirm: a bound of its own on the elements
read again for one element, `MAX_AGAIN`, 32. The slots are used again,
so the bound on numbers no longer stops an array whose elements each
ask for two of another.

**Corrected on the way**, three wrong readings that were there before:
- a type of a choice could be asked for a value after it was written,
  and did not give it;
- a computed instance kept for several uses was handed 0 for what it
  needs, when the first use was one that could wait. What a kept
  instance needs is now needed as soon as anything that names it
  needs it;
- two values that are one number, one needed at once and one later,
  were taken for each other. A number that was handed is now used
  again only by what needs it no sooner.

**What it costs**, by the worker, medians of five runs built for
release on a machine that did other work, one description and one
file each time; the program that measures is not kept:

| File | Compiled, before | after | Reference, before | after |
|---|---:|---:|---:|---:|
| `libc.so.6`, 2.1 MB | 178 µs | 348 µs | 2.19 ms | 2.80 ms |
| `libz.so`, 113 KB | 16.1 µs | 20.2 µs | 232 µs | 197 µs |
| `/bin/ls`, 142 KB | 43.0 µs | 23.4 µs | 307 µs | 225 µs |

A library takes longer because more of it is read: the instances that
were left out. That `libc.so.6` takes twice as long is for the pass
over the compiled engine to look at.
