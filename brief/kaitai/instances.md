# Instances

When they are read, when they are left out, what asks for them.

## Point 23. Instances read at a position

Kaitai reads them when asked. The
plan does not read them and says which. A parser that says which field
covers every byte must read them all: that needs an operation that
reads elsewhere and comes back, an order to read them in, and a rule
for bytes that two of them cover.

The operation exists (`Op::At`): the body is read from a position, in
a view with an end, both counted from the start of the input, and the
plan then goes on from where it stood. It is the one operation that
reads outside the view it is in, as an instance read in the stream of
the first type must. Reading to confirm: a field found there is inside
the field that was being read, so the list of spans is the tree of the
structure and no longer one of bytes that hold each other. The
lowering uses it for instances (point 36).

## Point 36. Instances read at a position, as lowered (5.2, point 23)

Readings
to confirm. An instance is read once each time its type is read:
after the sequence, in declared order, or before the field whose
expressions first name it, even when the `if` of that field does not
hold. In the data it comes after the fields of the sequence. Its
position counts from the start of the stream of its type, or of the
one `io` names; with no `pos` it is left unread (since point 65,
read where it stands when it takes no byte). Which instances can
be written is found by trying, so one that nothing needs and that
would pass a limit of the plan is left unread without a word of why.
In an instance read in another stream, `_io` was taken to mean that
stream in its size and arguments, which was refused, and the stream
of the type in its `pos` and `if`: Kaitai's suite says that it is
the stream of the type in a size too, and point 65 follows it. A
computed instance that names the place in the
stream keeps the value of its first use before a field. An instance
with the name of a field is read and cannot be named; the data then
has that name twice.

Decided (2026-12-22, section 5.2): an instance that cannot be read is
left out and told, and the file matches. A plan read every instance
and failed the file: on the first corpus 15 files that matched no
longer did, each for an instance that truly cannot be read (report of
2026-12-22 on the corpus read). Done in the lowering, with no change
to the engines: point 52 says how, and what is left.

Raised, to do in the engines. A structure that holds itself, as a
directory its own entry `.`, is followed to the limit of depth and the
engines give up: reading everything has no end there, and what to
read once is to be said. A file with no loop, where each structure
points twice at the next, doubles the work at each step well before
that limit: 21 bytes take 1.7 s in the reference engine. A run needs a
bound on its work, the same in both engines. A long list read through
instances, sound and with no loop, also ends at the limit of depth.
The bound is there (point 48): those 21 bytes now take milliseconds.
A structure that holds itself is now read once, and what is too deep
of a long list is left out: point 104.

## Point 52. Instances left out of a file (5.2, point 36)

The decision is
that an instance that cannot be read is left out and told, and that
the file matches. As built, to confirm; Kaitai's guide says nothing
of what is left of an instance whose reading failed.
- **Asked or tried.** An instance that an expression names where the
  sequence is read (a size, a condition, a count, the end of a
  repetition, a choice of type, `valid`, the position or the value of
  another instance that is asked) is read as before: where it cannot
  be, the file does not match. Any other is tried: the plan reads
  it, or finds in its place a field that covers no byte and says
  why. An instance named only by one that may itself be left out is
  tried too;
- **Who names an instance left out.** A computed instance is then
  nothing, and is not listed. An instance placed by it is left out
  too. A field of the sequence makes it asked;
- **Whole, not in part.** What was read of an instance before it
  failed is dropped with it: a structure with fields missing would
  look like a complete one;
- **Why, as far as a plan can tell**: its position cannot be worked
  out; its position is not in its stream; the bytes at its position
  do not match. The last also covers a length that names an instance
  left out. Saying more needs the engines to say where an
  alternative that was caught stopped;
- **How it is told.** The data does not hold the instance, and the
  JSON says nothing of it. The library gives, beside the data, the
  list for this file: where each would be in the data, its type and
  name, and why. `trame parse` and `trame check` write one line for
  each on standard error, and end as for a file that matches. The
  corpus read counts them for each file and tells apart a file read
  with none. To settle: whether the JSON should say it too;
- **Checking** recorded no field. It now runs a plan that keeps the
  fields that say where an instance was left out, and no other. That
  plan may be deeper than the one with no field: where an engine
  gives up on it, the file is checked by the plan with no field, as
  before, and the command says that what was left out is not told.
  One file of the corpus did, the journal of systemd, until point
  104;
- **Chosen.** A repeated instance whose elements an expression names
  is asked, whoever names it. A description with no sequence, whose
  instances nothing asks for, matches any file and reads no byte of
  it, as Kaitai's reading on demand has it
  (`gpt_partition_table`). A refusal by name was added, `instance/read
  in a way that cannot be left out`: no description of the gallery or
  of the suite meets it;
- **Left as it was.** An instance that reads itself (`cast_to_top`
  in the suite, `iso9660` in the corpus) took the engines to their
  limit of depth: it is now found to be what is being read, and one
  that passes a bound is left out (point 104). An instance with no
  position (13 in the gallery, none in the suite) was read in no file:
  point 65 has them now;
- **Not held by a test.** The corpus read compares what checking
  left out with what writing the data left out. No input was found
  on which they differ, so nothing shows that the comparison is
  made.

## Point 56. Why an instance is unread (step 2 of 11.1, point 36)

As built,
to confirm. The gate of step 2 asks that nothing be left unread, and
nothing said what kept an instance out. The lowering now keeps, for
each instance it leaves unread, what was refused when the plan was
written with that instance added, alone, to those that are read
(`Lowered::why_unread`, beside `unread` and in its order). The
lowering report names those constructs in the row of the
description, and counts them in a table of its own, "What keeps
instances unread". The plans, the fields and the data are as they
were. Readings:
- a refusal is found where its construct is, which is often not in
  the instance: in a type that the instance reads, or in a rule that
  has one number too many to keep once the instance is read with the
  others;
- an instance that is unread only because it needs another one that
  cannot be written has the refusals of that other, and is counted
  under its construct;
- two of the lines are limits of a plan and not constructs of the
  grammar (16 numbers kept by a rule, 32 levels of nesting): which
  instance meets the first depends on the order in which they are
  tried. Point 70 moves both;
- in the table an instance counts once for each construct that keeps
  it, a description counts as stopped by one construct alone when
  every unread instance of it has that construct and no other, and
  an instance of an imported description is counted in each
  description that reads it;
- nothing of this is told by `trame parse` or by the library of the
  command yet: only the report says it.

## Point 77. A value read later, compared with a constant (points 66 and 75)

A fault, found on the way and corrected in
`lower/later.rs`. A structure may ask for bytes or a string that the
structure above reads after it. The constants that the value is
compared with were not handed on to the field that reads it: the
value was then never one of them, and the data was wrong without a
word. A number asked for the same way and compared with bytes gave
false, or stopped the lowering with a panic. The constants are now
handed on, by one line. With the line taken out, three of its four
tests fail; the fourth holds what was right before.

## Point 104. Instances without end, and what passes a bound of a run (5.2, 5.6, points 36, 48 and 52)

As built in `plan/same.rs`, `plan/bound.rs`,
`lower/again.rs` and `lower/endless.rs`, to confirm. Kaitai reads an
instance when it is asked for; trame reads them all, so a structure
that holds itself had no end, and a long list ended the run.

- **A structure that is being read is not read again.** An instance
  whose type may lead back to itself first asks whether what it would
  read is being read around it: the same type, in the same byte order,
  at the same place of the same stream, in a view of the same size,
  handed the same values. It then reads nothing, an expression that
  asks something of it asks that structure, and the data has the way
  to it: `{"path":"node/then"}`.
- **An instance that passes a bound is left out**, and why is told: it
  is nested too deep, reading it takes too many steps, decodes too
  many bytes, or what reads its type gave up. The file matches. Where
  something that the file needs passes a bound, it is still an error.
- **What is tried has steps and room of its own**, as many as the rest
  of the file: it takes nothing from what the file needs, and a run
  takes at most twice what it took. Once they are spent, each
  instance that comes after and asks for a step is left out.
- Checking and parsing leave out the same instances, in both engines.

So a list of 5000 nodes, each an instance of the one before, is not
read whole: 145 nodes are, and the next is left out.

Chosen by the worker, to confirm:
- `_parent` does not tell two structures apart, unless a value of it
  is asked for;
- the outermost structure is known to be the same as one that reads
  its type again only when it knows, where it starts, all that this
  one would be handed. Otherwise it is read once more, and what is
  inside that one is found;
- a structure that is found and is not what `valid` wants of the
  instance is no match, and is not read again;
- an instance with no position that follows one that was found is left
  out: where the stream would stand is not known;
- the ways written in the data take 4 MiB, and 256 bytes for each byte
  and each field of the file, at most: past that the data is an error.

**Not found to be the same**, and so read until a bound: a repeated
instance, as where its elements end is not known before they are read;
one in decoded bytes, or handed bytes or a string that are made, as
each time makes a stream of its own; a type that comes back to itself
through another description that reads it as an opaque type.

## Point 111. An instance that another one asks for, and that other is not there (5.2, points 48 and 108)

Found by reading files broken at random
with trame and with the compiler of Kaitai: an instance that stands at
a place of its own was lost with the first one that asked for it, when
what is read in that one takes a size or ends with a terminator. It is
read by itself now, as anywhere else.

Two differences found with it are Kaitai's in Python, and are not
followed, to confirm:
- a list that fails at one of its elements is kept in part, so whoever
  asks for it a second time is given the elements read until then.
  trame says that the list was left out (`section_names` of an ELF
  file, `type_name` of a DEX file);
- `x.as<t>` is not checked, and a member that two types have by the
  same name is read from the other one. trame says what the structure
  is and that it is no `t` (`name_as_str` of a Java class).

## Point 112. When an instance is asked for, and what is read as Kaitai reads it (5.2, points 78, 103 and 106)

What was left of the differences found
by comparing trame with the compiler of Kaitai, as built, to confirm.

Read since: aliases of YAML, and keys merged under `<<`; `contents`
with a `process`; a name of a type looked up among all the
descriptions that are loaded; a string of a choice whose bytes are
decoded; an integer where a float is taken; what an instance kept, told
in the data whoever asked for it first. The place where a stream stands
is that of the first who asks, within one structure. Three of the 92
constructs of point 106 are read with them: a choice of floats that is
compared, `contents` with a `process`, a string of a choice with one.

Refused by name, where trame would give another value than Kaitai:
- an instance that depends on where the stream stands, asked for by
  another structure once the stream has moved (what point 103 said was
  wrong is this one), or by a field that is begun, or by a field
  before it and after;
- what is handed to an element of an array, and that this element may
  not ask for;
- lists of lists of floats; an item at a place that is worked out of a
  parameter that is a list; a list that says `_io.pos` itself.

Chosen, to confirm:
- an instance whose `if` says no is no match for whoever needs it.
  Bytes and strings under such an `if` are equal to nothing, and a
  computed number is a number whatever its `if`;
- an integer handed to a parameter that is a float, or in a list
  handed to `f8[]`, is a float; a choice between numbers with no case
  that holds is 0.0 where a float is asked;
- the aliases of a file stand for 2^20 nodes at most, and what an alias
  gives has the lines of its anchor;
- an argument that cannot be worked out and that nothing uses is no
  error;
- a name is looked up among the imports of the description, then in the
  order the descriptions were loaded; Kaitai has the second rule only;
- `contents` with a `process` is bytes of that size and a `valid`;
- who asks first is looked for 32 structures deep.

More lenient than Kaitai: a condition between lists of different types
is read, and the explicit tags of YAML are passed over.
