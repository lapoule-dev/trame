# Writing back

What makes a file again from what was read of it, and how that is held to be
right.

## 5.10 Writing

Decisions of the maintainer (2026-12-25): writing files back is done now
(11.3); the core of writing is independent of JSON.
It takes fields and typed values (`Change`, `Put`). Only the command reads a
text as a value, and a test holds `trame_core::write`, with all the modules
that it uses, to name no module of JSON.

Decisions of the maintainer (2026-12-25), which say what complete is:

- **Writing is complete now**, with regard to the plan that follows it: all
  that was still to come when this was decided is part of it.
- **There are two engines to write as there are two to read**: one of
  reference, and one compiled to machine code, equivalent to the one that
  reads.
- **What is read can be made again, and that is checked, for every format**:
  the data of a file is taken out, the file is made again from it, and the two
  are compared.
- **Nothing is done in silence, and what is written can be relied on.**

Decisions of the maintainer (2026-12-26): layers and composite operators have
to work in writing, and JSON and YAML used as layers have to be read and
written.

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
- Bytes that are all the same, and whose size is divided or cannot be turned
  round, are padding: they take the size that they are to have.
- Where several numbers would do, the one that is there stays when it does;
  else one is taken, and it is told with what else it could be. For a size
  that is divided (`n / 2`, `n >> 3`, `(n + 7) / 8`) it is the least. A
  remainder or a mask (`(4 - len % 4) % 4`, `flags & 0x0f`) is turned round
  when one number alone fits, and the bits of a masked field that nothing asks
  for stay as they are.
- A condition is what its field says: given, it holds, and when one number
  alone fits, or one bit of a number decides, that is set where nobody gave
  it. The last element of a list says so what ends it. A value that was given
  is never changed for that, even with `--adjust`: it is refused.
- A number of variable length that the elements of a list say together, as in
  LEB128, takes the elements that it needs, 18 at most, and those of a file 64.
  A longer one that still says the number keeps its form.
- A field that is read again from bytes that changed changes with them, and is
  told with the others.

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
position come after what is read in sequence, and one that has no position is
written where the reader has it, when something first asks for it. What is not given is worked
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
- what the description has no way to write is refused, by its path;
- a text inside a file that is not one is written in the same way, where it
  stands. What is left of a size that is given is zeros, and told;
- a composite node is written with the types that it is given.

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

- `trame corpus write` writes each file of the corpus with no change, then with
  changes drawn at random. Each field that was not changed, and that did not
  follow, has to keep its bytes.
- Files are made from parts drawn at random, whose sizes, counts and
  positions are said in nine ways, encoded or not. What is written has to be,
  byte for byte, the file that is made from the new values at once.
- `trame corpus make` prints the values of each file of the corpus as JSON, and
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
- What stands at a position, or shares its bytes with another field, is
  neither added nor taken away.

## Point 123. Elements that come and go (5.10)

Part of what complete writing is (5.10). As built, to confirm:

- `trame write` takes `--add PATH:=JSON`, `--remove PATH` and
  `--set PATH:=JSON`, in any mix. `chunks[2]` is an element, or the place
  before it, `chunks[]` the place after the last, and `ext.name` a field that
  is there at times. In the library it is `Writer::edit`, which knows nothing
  of JSON.
- Paths are those of the file as it was read, whatever the order of the
  options. Two that contradict one another are refused.
- What comes is made alone, from its values, where it is to stand. What is not
  given of it is worked out and told, and so are its bytes that no value says.
- What counts, measures or finds the rest follows, as after any change. A
  field that nobody changed and whose bytes would be others is refused.
- Room that is left in a size that nothing says is not used.
- When the last element of a list that ends with `_ == 0` goes, the one before
  is set to 0, and that is told.
- An element inside a text is refused: a text is given whole.
- A row of Parquet comes and goes in the same way (`--add rows[3]:=...`). It
  names every column, with `null` for no value.
- `trame corpus write --elements` takes elements out of the files of the corpus and
  puts copies of others in, drawn from a seed. What is written is held to the
  values and to the bytes of the file, but for what is told.

## Point 124. The compiled writer (5.10, 5.8)

Decision of the maintainer (2026-12-25): there is an engine that writes and is
compiled, equivalent to the one that reads. As built, to confirm:

- A file that is made from its values is written by machine code, unit by
  unit: a type is a unit, two types that are written alike are one, and a
  unit is compiled once, kept in the same store as those that read, and
  carried by the same pack.
- A change to a file that is there (`--set`, `--add`, `--remove`) copies all
  the bytes but those that change: the reference does it, and there is no code
  for it.
- `write::writing` says how each type is written, with no word of a machine:
  the steps, the numbers that sizes, counts and conditions are, and what is
  left. `trame-jit` makes the code from it.
- **The reference is the host of the code.** The code writes numbers, bits,
  bytes, ASCII, lists, windows and structures, and asks the reference, field
  by field, for the rest: instances, `process: zlib`, a structure that ends
  within a byte, a text of another encoding, a composite that is given types.
  Numbers that are not given are found by the reference once all is written:
  that is one algorithm and not two.
- **Code never words a refusal.** What it cannot write is given up, and the
  reference makes the file or says why not. The command tells when code gave
  up and the reference then made the file.
- The engine is chosen by the rule of reading (5.8): compiled for a known
  format, and otherwise once what code saves is worth what compiling costs,
  counted by values and by bytes, with no clock.
- A text is printed by the writer of texts, whichever engine is asked for.
- `trame corpus make` makes each file by both, in three ways: with what no value
  says, from the values alone, and without the numbers that follow. Both give
  the same bytes, and code gives up on none.
- Code gains where a file has many small fields. One long column, and bytes
  that are copied, cost the same by both. The times are in the README.

## Point 128. A file made faster: relations settled once, columns, windows (5.10, 13)

Decisions of the maintainer (2026-12-26): writing JSON, YAML or WAV far
behind the parsers made for them is not acceptable, given the goal; what makes
a format faster is general, and names no format. Two lots answer it for every
description. Neither names a format outside the benchmark. As built, to
confirm:

- **Relations are settled in one pass.** A file that is settled is looked at
  once for each version of it. What follows from the library alone is worked
  out once for a description and shared by the threads. A walk of the file
  says of each thing that a description states whether it can fail to hold,
  and the evaluator of expressions is asked of those only: the walk and the
  evaluator find the same things not so, and tests draw files to compare
  them. A file that is read back as it was made has its relations worked out
  once.
- **The walk has bounds**, each an error and not a crash: 32 for the nest of
  an expression, 128 for that of parts that are worked out, 1024 structures
  kept aside, 65536 in all.
- **A list of whole numbers is kept together**, in the narrowest type that
  holds them all, and equals the same list kept one by one. It is compared
  with the file all at once.
- **A closed window is written where it stands** by compiled code, when it
  starts at the open end of what holds it: one copy of its bytes. The
  reference still writes each window apart, and stays the witness.
- **Values that are JSON are read in one pass** by `write --from`. What that
  reader does not take goes to the reader of YAML, which words the errors as
  before. A character written as two `\u` halves is still refused, and `1.`
  is still a number.
- **A stream is decoded once** while a file is made, where it was three
  times: a function that is handed nothing is taken to give the same bytes of
  the same bytes.
- `foldhash` is a dependency of `trame-core`, for the names that are looked
  up while a file is made.
- The benchmark of writing takes the names of the formats to time, and has a
  file that is no known format, beside a loop written by hand.

**The goal is not reached.** By the workers, each on its own branch, on a
machine that other work shared:

- `chrt -f 50 trame corpus times corpus/manifest.tsv <store> <descriptions>
  20`, release without LTO, best of two runs taken in turn: the 119 types are
  made in 3961 ms before the first lot and 2477 ms after, and read in 763 and
  764 ms. 95 of the 119 types still take more than 5 times their reading to
  make; they were 115.
- `TRAME_BENCH_MS=10 TRAME_BENCH_SAMPLES=15 cargo bench -p trame-bench
  --bench writing -- WAV PNG JPEG Base64 Tracks`, least of 6 rounds, in
  microseconds, before and after the second lot: WAV 79890 and 454 (`hound`
  1410), PNG 3030 and 722 (`img-parts` 104), JPEG 1200 and 403 (`img-parts`
  32), Base64 4100 and 699 (`base64-simd` 68), the file of no known format
  11770 and 298 (the loop by hand 37). WAV is ahead of the crate beside it;
  the others are 7 to 13 times behind.

The two lots are yet to be measured together, with the lot on texts. The
tables of the README wait for that.

**Faults that reading these lots showed, and that were there before them.**
All five were settled on 2026-12-27, each with a test that failed before:

- Compiled code takes an empty list for `repeat: until`, where the reference
  refuses it.
- `list.size` asked in a `repeat-until` is one too many while the list is
  read: with `x.size == 3`, the end is found at the second element.
- A length given by hand in `_rest` is not bounded: an enormous one ends the
  process, and one shorter than what was made cuts the file without a word.
- When the evaluator runs out of steps on a large file, the rules that are
  left are not looked at, and nothing tells of it. Since these lots the rules,
  keys, relations and choices of one version share one count of steps, where
  each question had its own.
- The walk takes a field as decoded only for `process`, where the evaluator
  takes a layer too: for a field under a layer with a size, the two may not
  measure the same bytes. No description in the tests has both. To check
  with the lot that writes under layers.

Breaks by hand that no test sees, of 40 on the first lot: a type cast where
the number does not fit, two fields of one name, a parent across
descriptions, the bound of 65536 structures, the start of streams when a file
is laid out again. A closed window made longer is reached only by the tests
of `trame-jit`.

## Point 136. Texts written straight on (5.10, 13)

Decisions of the maintainer (2026-12-26): writing JSON or YAML far behind the
parsers made for them is not acceptable; what makes a format faster is
general and names no format; writing has to be reliable, with no silent
behaviour.

What is done:

- **Steps made once.** The printer follows a description piece by piece and
  tries each way in turn, whatever the value is. A description is now made
  into steps once: which alternatives take a value of each form or start
  with each byte, what each byte settles of what is looked for ahead, which
  texts are written as they are. A value then takes the step that its form
  says. It holds for any description and names no syntax.
- **Two ways, one answer.** The quick way writes a text only where the
  printer writes the same bytes, and leaves the others to it. The tests hold
  the two to the same bytes or the same refusal, with no tolerance:
  248,040 values of 25,000 drawn descriptions, none that differs.
  `Writer::trying_all()` is the printer alone, the reference.
- **The printer tries what it left out.** An alternative that goes against
  something said before its choice ended the whole choice: a value was
  refused, or written in a longer way, though another alternative would have
  done.
- **A constant** is written whether it is given or not, in a text and in
  binary; one that is given and differs is refused by its name.
- **A syntax that nothing knows**, settings in sections, is in the tests and
  in the bench: what holds for JSON is to hold for any syntax that is
  described.

Bounds, past which the printer takes over: 1000 types, 10,000 starts looked
at, 500 steps for a look ahead, 64 pieces a byte. The count that the quick
way keeps of what the printer would do is an estimate with a margin of two,
and not a proof: no value was found that passes it.

**The aim of speed is not reached.** For about 1 MB, on a busy machine
(load 10), best of 60 samples of 20 ms, in milliseconds; to be measured
again with the other lots of writing on a quiet one (`cargo bench -p
trame-bench --bench writing`):

| | Text alone, before | After | Beside it |
|---|---|---|---|
| JSON | 433 | 12.8 | serde_json 3.0 |
| YAML | 4025 | 64.2 | saphyr 8.2 |
| Lines | 24.9 | 9.2 | `join` 0.17, which checks nothing |
| Settings | 537 | 19.5 | a loop made for it 2.3, which checks nothing |

What is left is asked of every value and could be decided once from the
description: whether the bytes that may follow a piece settle what it
leaves waiting (209,536 times in the JSON, where the next byte nearly always
tells), and which bytes an alternative that is left out could take. After
that the steps themselves have to be compiled.

Readings of the worker, to confirm: an unnamed constant that is given is
refused as no such field; null counts as not given; the fields of a
structure may be given in any order; a field that is not repeated takes the
whole value that is given; the look ahead may cost ten times what the pieces
do.

Open: a field of a file that is no text, and that is a choice between a
number in digits and a mark, is read as bytes where it is a mark, and the
writer asks for its characters: what was read is refused for writing, in
words.
