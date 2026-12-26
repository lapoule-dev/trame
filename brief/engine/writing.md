# Writing back

What makes a file again from what was read of it, and how that is held to be
right.

## 5.10 Writing

Decisions of the maintainer (2026-12-25): writing files back is done now, and
does not wait for January (11.3); the core of writing is independent of JSON.
It takes fields and typed values (`Change`, `Put`). Only the command reads a
text as a value, and a test holds `trame_core::write`, with all the modules
that it uses, to name no module of JSON.

Decisions of the maintainer (2026-12-25), which say what complete is:

- **Writing is complete now**, with regard to the plan that follows it: all
  that is under *To come* below is part of it.
- **There are two engines to write as there are two to read**: one of
  reference, and one compiled to machine code, equivalent to the one that
  reads.
- **What is read can be made again, and that is checked, for every format**:
  the data of a file is taken out, the file is made again from it, and the two
  are compared.
- **Nothing is done in silence, and what is written can be relied on.**

The gate is that of step 5 (11.1): every file of the corpus written back byte
for byte, whichever engine read it.

As built, to confirm:

**What is written from.** A file that was read, what an engine found in it
(`Parsed`), and changes: a field and its new value. Every byte of the file is
in a field, or in none, and both are known: what no change touches is copied,
and nothing is lost. The writer needs only the fields, so it is the same
whichever engine found them.

**What follows from a change.** A description says how a size, a count or a
position is used, not that it comes from what it measures. Once a change is
made, each of them is worked out again, and where it is not what it has to be
the expression is turned round: `size: len - 4` with a body of 10 bytes gives
14 to `len`. That moves other things in turn, and it is done again until
nothing moves, 64 times at most.

- Turned round: `+`, `-`, `*`, `<<`, `^`, a change of sign, a choice whose
  condition is known, a cast, an instance that is computed, a parameter, a
  field of a parent or of the root, an element of an array, a text in digits
  (`to_i`), and fields put side by side in one number (`high << 8 | low`).
- A field that was changed by hand never follows. Neither does one that
  chooses (`switch-on`, `if`) or that is held to a value (`valid`,
  `contents`): whoever changes it says so.
- What cannot be turned round, or could be in two ways, is refused, with the
  field and the reason. Of two ways, one that would undo what is right
  already is not taken.
- What the file already said wrongly is no business of a change: it stays, and
  is told. So is the size that a description gives to a number, which no
  engine looks at and which may be another.
- Bytes that are all the same, and whose size cannot be turned round, are
  padding: they take the size that they are to have.

**Relations.** What a description says that a field is (a checksum, a length,
a count, a place: `-relation`, [point 120](../representation/model.md)) follows
as well. Lengths, counts and places are worked out with the sizes; checksums
come once all of those have settled, from the inside out, until nothing
moves. As built, to confirm:

- a value that is given has to be the one that its relation says, and is
  refused otherwise, with both;
- a checksum that was wrong before a change is told. It is left as it is while
  what it is over is the same, and is worked out again, and told, when
  something of it changes;
- one that cannot be worked out (`checksum: unknown`) is told each time, and
  what it is over is not changed with `--set`. In a file that is made from its
  values it is what was given, or the file is refused when it is not given.

**Where things stand.** What is written keeps the order that it had. The
places of the fields before and after make a map from the old places to the
new ones, and a position is written again through it.

**Bytes made of others.** `xor` and `rol` are undone exactly. A compressed
part that no change touches is copied. One that is changed is compressed at
the level that gives the bytes of the file back, when there is one.

**The file is read again before it is given.** It has to give the fields that
the writer expects, where it expects them. Otherwise nothing is given, and
the first field that differs is named.

**A file made from its values.** `Writer::make` follows the description along
the values: each gives its bytes where its field stands. A field with a size
of its own, or that something decodes, is written apart and put in its place
once all that stands in it is there; the instances that are read at a
position come after what is read in sequence. What is not given is worked
out: a field that is always the same (`contents`, `valid`) is what it is, and
a number is zero until what it says of the file (a size, a count, a position)
says otherwise, as after a change. Positions that are counted from the end of
the file ask how long it is: it is made again with the length that was found,
8 times at most. So it is when an instance stands in a structure that is
closed already and had to be longer.

**Nothing in silence.** What was given is what is in the file, or there is no
file:

- A value that does not agree with the others (a size, a count, a position, a
  checksum, a computed value) is refused, with the path and both values. Working it out
  again is asked for (`--adjust`), and each one is told.
- A value under a name that the description does not have, a name given
  twice, a list where one value is asked for, a number that does not fit, a
  name that its enum does not have, a value where the condition does not
  hold: each is refused, with the path. So is a field that nothing says.
- The bytes that no value says are zero, and are told: how many, in which
  structure the first is, and where. Those of what is decoded count too.
- Decimal text gives the float next to it, as everywhere. One that would be
  infinite, or that would be zero and is not, is refused.

**Texts.** A text with a meaning (JSON, YAML, lines) is written by its
description followed the other way round. As built, to confirm:

- each piece of the description is asked to be worth a value, and gives the
  bytes that are. Where there is a choice, what is read back as another value
  is passed over, then the shortest is taken, and of the several that are as
  short the first;
- white space that a description lets stand anywhere is left out, and a level
  of YAML is two spaces in;
- a number is written as the shortest that gives it back. A float that is a
  whole number is written as one, and one that is not finite, which the
  command prints as a string, is written as a string from that;
- a name that is no text, `true` or `7`, is printed as text and is one from
  then on;
- what the description has no way to write is refused, by its path. The block
  style of YAML has none for an empty list or map, nor for a value alone;
- a text inside a file that is not one, and a composite node, are not written.

**What the values do not say.** A file may have bytes in no field, and what is
compressed may be compressed in other ways. `Writer::rest` gives both
(`Rest`), and with them the file is the same to the last byte. As built, to
confirm:

- **What no value says of a structure stands with it** (`Left`), and goes
  where it goes: a packet that is moved, copied or taken out has its bytes
  with it, and one whose time to live is changed keeps the others. A
  structure has such bytes when it has a length of its own, is decoded, or is
  the file: those between what its values say, and those after the last.
- There has to be room for them: as many gaps, each as long. When there is
  not, they are refused, with both sizes, or left out and told with
  `--adjust`. A structure whose length is not given is made as long as they
  ask.
- A value written in another way than others of its worth, as a string with
  something after its end or a NaN with bits of its own, has its bytes beside
  it, with those that it would have. They are for that value, and refused
  with another one.
- A value that is not what its relation says, as a checksum that is wrong in
  the file, has beside it what it is and what it should be (`unheld`). It
  stays and is told while both are the same. Otherwise it is a value that does
  not agree with the others.
- Compressed bytes are found by the hash of what they decode to: they are
  used where a value was not changed, and what was changed is compressed anew.
- What remains goes by its place in the file, which a hash holds to the very
  values it came with: today the blanks of a text, and nothing else in the
  corpus.

**Functions given in Rust.** One that `process` names is written by the way
back that it says (`Function::encode`, or two closures in `BothWays`), with
what it is handed worked out from the new values. When it says none, or is
handed a structure or a stream, what it decodes keeps its bytes, and is not
written with other values. As the file is read again, a way back that does not
give the same is found out. As built, to confirm.

**The command.**

- `trame write --set PATH=VALUE DESCRIPTION FILE` prints the new file on
  standard output, and names on standard error each field that followed. It
  writes to no file (5.9).
- `trame write --from VALUES DESCRIPTION` prints the file that is made from
  values, in JSON or in YAML, as `trame parse` prints them.
- `trame parse --whole` prints with the values what they do not say, in each
  structure under the name `_rest`, and `write --from` takes it: `gaps` and
  `after` are bytes, how many zeros, or a list of both; `written` has the
  values that are written in another way, each with its bytes and those it
  would have; `unheld` has those that are not what their relation says, each
  with what it is and what it should be.

**How it is held to be right.**

- `corpus write` writes each file of the corpus with no change, then with
  changes drawn at random. Each field that was not changed, and that did not
  follow, has to keep its bytes.
- Files are made from parts drawn at random, whose sizes, counts and
  positions are said in nine ways, encoded or not. What is written has to be,
  byte for byte, the file that is made from the new values at once.
- `corpus make` prints the values of each file of the corpus as JSON, and
  makes the file again from that text: with `_rest`, where it has to be the
  same to the last byte, and without, where it has to give the same values.
- Texts drawn at random in JSON, YAML and lines are written again: the same to
  the last byte with `_rest`, and worth the same without.
- Boxes drawn at random, with bytes that nothing says in and after them, are
  changed, moved, copied and taken out of what is printed: the file is the
  one that the same changes make of the boxes.
- The same files drawn at random are made again from their values without
  their sizes, counts and positions: they have to come out the same.

What it does not do:

- A checksum that neither its description nor `formats/relations.tsv` says is
  one is a field as the others: nobody can know that it had to follow.
- A size that is divided, as `n / 2`, is not turned round, and neither is a
  number of variable length that needs one more byte.
- An element is neither added to an array nor taken away with `--set`: the
  values are printed, changed and made into a file.
- A Parquet file is not written.

To come, in this order: elements added and taken
away; what cannot be turned round yet; Parquet; the writer
compiled unit by unit, checked against the one of reference on the whole
corpus.
