# Writing back

What makes a file again from what was read of it, and how that is held to be
right.

## 5.10 Writing

Asked by the maintainer (2026-12-24): once the optimised cores read, the way
back is done, as fast as can be, before discovery (11.3). The gate is that of
step 5 (11.1): every file of the corpus written back byte for byte, by both
engines.

What follows is a proposal, to confirm. Nothing of it is built.

**What is written from.** A file that was read, what an engine found in it
(`Parsed`), and changes: a field and its new value. Every byte of the file is
in a field, or in none, and both are known, so nothing is lost and no other
form of the data is needed. A file made from values alone is the same with
nothing to start from. It comes second: somebody has to choose where things
stand.

**Two ways, one result.**
- *Copied*: what no change touches is copied in runs as long as they come.
  This is the fast way, for who changes a few values in many files.
- *Written*: each field is written from its value, and never copied. This is
  what the judge asks of a structure (gate 2, point 12). The bytes that no
  field says are listed with where they are, since the structure does not
  explain them.

**What follows from a change.** A description says how a size, a count or a
position is used, not that it comes from what it measures.
- Where the expression can be turned round (`size: len - 4` gives
  `len = size + 4`), the field takes the value that the new content gives it.
  Two uses that ask for two values are an error.
- Where it cannot, the change is refused, and the reason names the field and
  the expression.
- A field that chooses (`switch-on`, `if`) or that is held to a value
  (`valid`, `contents`) never follows: whoever changes it says so.
- With the relations and the checksums of the model (5.2), these are worked
  out again in the same way.

**Where things stand.** What is written keeps the order that it had in the
file. The starts and ends of fields before and after the change make a map
from the old places to the new ones, and a position is written again through
it. Sizes come first, then bytes. A size that changes the length of its own
field, as a number of variable length does, is worked out again until nothing
moves, within a bound.

**Bytes made of others.** `xor` and `rol` are undone exactly. A compressed
part that no change touches is copied; one that is changed is compressed
again, at the level of 5.6 that it is held to.

**Engines.** The reference writer goes through the plan and the fields. The
compiled one is made unit by unit, as reading is. A column of numbers in the
order of the machine is one copy, and in the other order one kernel. As all
sizes are known before the first byte, the parts of a file can be written side
by side, each in its place.

**How it is held to be right.**
- Each file of the corpus, *written*, gives its bytes again.
- For changes drawn at random, what is written is read again: it gives the
  same data with these changes, and with what follows from them.
- The two ways and the two engines give the same bytes.

To decide by the maintainer: whether a file that was read, with changes, is
what the writer starts from, before values alone.
