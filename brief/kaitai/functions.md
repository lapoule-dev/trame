# Functions given to a description

`process`, opaque types, and what a function is handed.

## Point 57. Bytes decoded before they are read: `process` (5.2, 5.6, 5.8, step 2 of 11.1)

As built, to confirm. A plan has one more operation,
`Decode`: the bytes left in its view are decoded into a stream of
their own, and its body must match exactly that stream. It decodes
by xor with a number, with constant bytes or with bytes read
before, by a rotation of each byte, or with a codec of
`trame-codec`, every one of them: what layers need is there. Both
engines decode in one place (`plan::stream`), so that they give the
same bytes, take the same steps and give up at the same point;
compiled code calls it through the context of its run and holds no
address, so a unit that decodes is stored and taken up as any
other. The lowering writes Kaitai's `xor`, `rol`, `ror` and `zlib`
with it. Readings:
- **one space of addresses for a run.** The input has the addresses
  from 0 to its length; each stream starts one past the end of what
  came before. A span says by itself which stream its field is in,
  and `Parsed::streams` holds the bytes. No operation, slot or span
  grew;
- **nothing is read across streams.** A place is a place of the
  stream being read. What a description would need across (an
  instance with the `io` of another stream, an array read again
  across) is refused by name, and left unread when nothing needs
  it. Two specifications of the suite are judged in part for it;
- the streams of what failed later are kept and counted against the
  bound: an address never names two things;
- **bounds**, each an error and not a crash, in both engines at the
  same point: decoding costs a step for the stream, one for each 16
  bytes read and one for each 16 written; the streams of a run hold
  16 times the input and 4 MiB more, all together
  (`most_decoded`), or what the caller says; a few bytes that stand
  for a gibibyte end the run; a stream in a stream is one operation
  deeper; a constant key holds 256 bytes at most (`MAX_KEY`). The
  figures are a choice;
- a codec does not say how much it will write: it is given 16 bytes
  for each byte it reads, then 16 times more each time it needs
  more, and decodes again from the start. `trame-codec` cannot go
  on from where it stopped, nor say how much is needed;
- terminator and padding are looked for in the bytes as they stand,
  and what is left is decoded: the suite says so. A decoded field
  starts at a whole byte;
- an instance that cannot be decoded, when nothing asks for it, is
  left out and told (point 52);
- `process` on a piece of text is refused; a composite and the type
  a use gives are read in decoded bytes as any type is; in text, an
  alternative with a `process` stays refused;
- a routine that Kaitai does not define was refused here, as
  `process/custom`: it is a function given in Rust since (point 84).

Where Kaitai's guide and its suite are both silent, what was
chosen, each with its test. Its code would settle them, if it is
read for more than bit fields (an open question to the maintainer):
a number as a key of xor is its low eight bits; a rotation is taken
modulo 8, and a negative one turns the other way; bytes that follow
a zlib stream inside the field are not read, and are no error; a
key that is bytes not read, their condition not holding, is no
match; a key that depends on the position is worked out past a
terminator that is consumed; what a type is handed is worked out
where the bytes start, as without `process` (past them since, point
99); with a choice of types
where no case is taken, the field is the decoded bytes; `process`
on a string, a number or `contents` is refused, as are bytes with
`process` that are compared with a constant or have `valid`.

Cost where nothing is decoded, counted in instructions with
cachegrind by the worker, the timing of this machine being too
noisy to tell: nothing for each byte or operation. The reference
engine takes 52 to 63 instructions more for a run of a binary plan
and none for text; compiled code takes 50 more for a run, whatever
the plan: 9 % of the shortest run measured (a WAV of 44 bytes, 545
instructions), 0.4 % of a JSON file. A second entry for programs
that decode nothing would take it away; it is not written.

Measured (reports of 2026-12-22 on the suite, the descriptions and
the corpus): 297 of the 339 descriptions of the suite are lowered,
where 277 were, and 271 specifications pass, where 253 did; 180 of
the 194 of the gallery, where 178 were; in the corpus six files
more are read, three XAR archives whose table of contents is
compressed and three SWF files, and both engines give the same
data for the 221 files that match.

## Point 84. A `process` written outside the description (5.2, points 44 and 57)

Decision of the maintainer (2026-12-23): such a function is
accepted in Rust, the language of trame.

What Kaitai says: a function is made with the arguments that
`process` gives, and has a `decode` that takes bytes and gives bytes,
as many or not (user guide, "Custom processing routines"). Its test
suite has the functions of four specifications in Rust.

As built: `Parser::new_with` and `Parser::load_with` take functions,
each a value under the name that the description uses. A plan names a
function and never holds it, and compiled code holds the name and no
address, so that the key of a unit, the cache and what is exchanged
are those of any plan. Both engines call it in the one place where
they call a codec. trame starts no program and loads no code.

Readings, to confirm:
- a function that is missing is told by name, with every field that
  uses it, before anything is read; one that only an instance calls
  is missing too;
- a function that says it failed, or that refuses its arguments, is
  no match with its reason, as for a codec, and what it gives counts
  in the bounds of a run;
- a function that panics ends the run with an error that names it, in
  both engines: no choice goes on past it, and an instance is not
  left out for it;
- it is made and called anew for each field, and may be called again
  for the same bytes. The time and the memory it uses inside are not
  bounded, nor counted;
- it is handed integers of 64 bits with a sign, floats, booleans,
  and strings or bytes that the description writes. An enum is its
  number. Bytes or a string of the file, a structure and an array are
  refused by name (`process/argument that is ...`), as are more than
  16 arguments;
- `_io.pos` in an argument is the position after the bytes of the
  field, as for a key;
- on a piece of text, a function is refused as any `process` is.

Of the four specifications, three pass and the fourth holds as far as
it is judged: it asks for an instance read in decoded bytes from
outside (point 81; read since, point 92).

An opaque type (`ks-opaque-types`), a type that a description names
and does not define, is given in the same way: a function in Rust that
reads the stream (decision of the maintainer, 2026-12-23; done since,
point 95).

Open: how the command `trame parse` is given such a function, since
it takes no code: it says which are missing and that the library takes
them.

## Point 95. A type read by a function that is given (5.2, 5.9, points 84 and 88)

As built, to confirm. A description that sets `ks-opaque-types`
may name types that nothing defines. What reads one is given to the
library by the name of the type, as a function of `process` is (point
84): `Functions::with_type`, with something written in Rust that is
shown the bytes from where the type stands to the end of what it stands
in, and says how many it read and what it found
(`trame_core::plan::Reader`, `trame_core::found::Found`). The parser of
another description is one (`Parser::into_type`, `Parser::type_of`).
Both engines run them, and those that are missing are told, by name and
place, before anything is read.

The four descriptions of the suite that name such types are lowered,
and the suite is refused none: 332 of 332. Two more specifications pass.

Chosen by the worker, to confirm:
- the name is the whole path as it is written, `a::b`; a type that the
  description defines or imports comes first; what the first type of a
  description says holds for all of that description;
- such a type is handed neither `_root` nor `_parent`, as in Kaitai; a
  parser given as a type keeps its own `_root`;
- a plan may ask what was found for numbers only (whole numbers of 64
  bits with a sign, booleans, `size`, `length`, `first`, `last`, `min`,
  `max`, `to_i`). A member that was not found is no match where it is
  needed. The rest is refused by name: an element by its number, a
  stream, text to compare. What is computed for the data sees all of
  it but the stream;
- it takes steps as what is decoded does, for the bytes it read and
  those it found; what nests more than 1024 deep ends the run;
- a parser as a type takes its steps from those of the file, and nests
  as if it were read there. For each list of arguments one is made, for
  1024 steps, and 64 are kept from one run to the next. Past 256 levels
  it reads on a thread of its own;
- arguments that do not fit the parameters are no match, since the file
  may say them;
- the stored form of a library stays at version 3, with one tag more.

**Not done**: strings and bytes that a plan asks of such a type; what a
parser given as a type leaves out or cannot compute is not told; a type
with arguments inside another that is repeated takes 1024 steps each
time, so many small records may use up the steps of the file; `trame
parse` cannot be given a function (point 84).

**Measured by the worker**: the reports on the gallery and on the
corpus are the same. 1395 asserts of the suite hold, of 1407 judged,
where 1393 of 1405 did.

## Point 106. What a function is handed, and what is left of Kaitai (5.2, points 84, 88, 95 and 103)

As built in `plan/function.rs` and
`lower/lists_handed.rs`, to confirm. A function of `process`, and one
that reads a type the description does not define, are handed what the
run holds: a string or bytes that are read or made, and lists, of
numbers, conditions, floats, strings, bytes or other lists, as
`Arg::List`. What a list is made of is told from the description, as
Kaitai does: one whose items are all numbers of one byte is bytes.
What is handed is looked for where the function is called, once for
both engines, and costs steps; what is not there is no match. The
radix of `to_i` may be worked out.

Chosen by the worker, to confirm:
- an array is handed as far as it was read, to its own elements too;
  one of no element is an empty list, one that was not read is no
  match;
- `[]` alone is refused, as nothing says what it is a list of; cast to
  an array or to bytes, it is handed;
- a list of integers and floats is a list of floats; an enum is handed
  as its number, and a `u8` as 64 bits with a sign;
- a string declared ASCII is handed when its bytes are UTF-8;
- 16 lists hold one another at most, and 16 384 expressions at most
  are looked at to say what a list is made of;
- an element that is handed costs a step, and so do 16 bytes of text;
  making the record of an element costs 2 steps and 24 bytes;
- a type given by another parser (`Parser::into_type`) takes no list.

**What is left.** The list of point 88 was empty, and the lowering
still refused by name much that Kaitai reads. Each name that it can
refuse with was tried with a description that gives it. Those to which
Kaitai gives a value are in `trame-cli/tests/constructs.rs` again, 92
of them, each with an example that is run and the name by which trame
refuses it: the test fails when one starts to be read, or is refused
by another name.

| What it is about | Constructions |
|---|---:|
| bits | 5 |
| an element of a list that is computed | 8 |
| an array asked while it is read, or read again | 10 |
| a choice of types as a value | 13 |
| casts, and parameters of any type | 10 |
| values compared | 13 |
| where a stream stands | 11 |
| instances with no position | 12 |
| `process`, and what a function is handed | 6 |

The other four are worked out by a plan and not in the data.

**Checked with Kaitai itself**, by the integrator, outside this
repository: each description of `constructs.rs` was compiled by the
compiler of Kaitai (the package `kaitai-struct-compiler` of npm,
0.12.0-SNAPSHOT20261126.191537.469a5bc) to Python and run on the same
bytes.
- Of the 92, 85 give the value that is written there. One more is
  compiled for Nim and Perl alone. Six are refused by the compiler for
  every language (`to_b`, which its check of expressions lacks though
  Python and Java have it, and lists that are not constant compared
  with bytes): they are not left to do, and leave the list with the
  work on their theme.
- Of the 809 cases that trame reads already (what functions are
  handed is not among them), 750 give the same. For the 59 others:
  trame writes otherwise an enum, a structure that is named twice and
  a text that is none; it takes what the compiler refuses for Python
  (`index_of` and `to_b`, two lists compared, two conditions put in
  order, `to_s` of a list, `_on` beside a choice, a list as a key of
  `xor`); a choice made on a condition is misread by the Python that
  is generated; a remainder by zero is an error in Python; and Python
  reads `UTF-16` and `SJIS` as point 89 says, and does not know two
  names of encodings that the compiler lets through.

**Decision of the maintainer (2026-12-24)**: a function in Rust is
handed a structure as its data, the tree that the JSON writes; an
array of structures as the list of these trees; a stream as its bytes
and the current position. Kaitai hands the objects they are. Three of
the 92 waited for it.
