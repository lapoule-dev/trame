# Writing back

What makes a file again from what was read of it, and how that is held to be
right.

## 5.10 Writing

Decisions of the maintainer (2026-12-25): writing files back is done now, and
does not wait for January (11.3); the core of writing is independent of JSON.
It takes fields and typed values (`Change`, `Put`). Only the command reads a
text as a value, and a test holds `trame_core::write`, with all the modules
that it uses, to name no module of JSON.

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
- What the file already said wrongly is no business of a change.
- Bytes that are all the same, and whose size cannot be turned round, are
  padding: they take the size that they are to have.

**Where things stand.** What is written keeps the order that it had. The
places of the fields before and after make a map from the old places to the
new ones, and a position is written again through it.

**Bytes made of others.** `xor` and `rol` are undone exactly. A compressed
part that no change touches is copied. One that is changed is compressed at
the level that gives the bytes of the file back, when there is one.

**The file is read again before it is given.** It has to give the fields that
the writer expects, where it expects them. Otherwise nothing is given, and
the first field that differs is named.

**The command.** `trame write --set PATH=VALUE DESCRIPTION FILE` prints the
new file on standard output, and names on standard error each field that
followed. It says nothing else, and writes to no file (5.9).

**How it is held to be right.**

- `corpus write` writes each file of the corpus with no change, then with
  changes drawn at random. Each field that was not changed, and that did not
  follow, has to keep its bytes.
- Files are made from parts drawn at random, whose sizes, counts and
  positions are said in nine ways, encoded or not. What is written has to be,
  byte for byte, the file that is made from the new values at once.

What it does not do:

- A checksum is not worked out again: no description of Kaitai says that a
  field is one. It comes with the relations of the model (5.2).
- A field of a text with a meaning (JSON, YAML) is not written.
- Bytes that a function given in Rust decodes are not encoded again.
- A size that is divided, as `n / 2`, is not turned round, and neither is a
  number of variable length that needs one more byte.
- An element is neither added to an array nor taken away.
- A Parquet file is not written.

To come: *writing each field from its value*, with the list of the bytes that
no field says, which is what gate 2 of the judge asks (point 12); a file made
from values alone, where somebody has to choose where things stand; and a
writer compiled unit by unit, which matters once a file is made from values.
