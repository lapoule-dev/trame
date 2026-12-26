# What parsing gives

The data as JSON and in memory.

## Point 26. What the JSON holds

Reading to confirm: a structure is an object,
a repeated field an array, and a field its value: an integer or a
float as a number, a string decoded as its encoding says, bytes in
hexadecimal, a value of an enum by its name with its number. Computed
instances are there, and so are instances read at a position (point
23). To settle: integers JSON readers do not keep exactly (beyond
`2^53`), bytes too long to print, and whether each value comes with
the bytes it was read from. So that no engine can differ from another,
the values are worked out from what every engine already gives, the
fields and where they are, with a table the lowering writes beside the
plan (how the bytes of each field are read, point 25 included), and a
test compares the JSON of the engines.

As built, to confirm: one line of JSON for each file, `null` for a
file that is not what the description says. An integer is written in
full whatever its size: a reader that keeps numbers as doubles loses
the last digits beyond `2^53`, and a string in their place would make
the type of a field depend on its value. Bytes are written whole. No
value comes with its place. A field of one bit is `true` or `false`.
A float that is not finite is a string. Text in an encoding other
than ASCII, UTF-8, UTF-16 and ISO-8859-1, or not valid in its own, is
given as its bytes with the name of the encoding (the encodings that
Kaitai knows are text too since point 89). A field that was
not read is absent. Instances are not written yet.

## Point 86. What a description computes, in the data (5.9, point 81)

A
computed instance (`value:`) is a member of its structure in the
JSON, among the other instances and in the order they are declared.
It is worked out by the evaluator of expressions once the fields are
found, in `trame_core::computed`, unless the plan has recorded the
number (point 116). The judge of the test suite uses the same code. The
judge also holds trame to what is written: an assert fails when the data
says something else than the evaluator. `trame check` computes nothing.

Readings, to confirm:
- a structure as a value is written where it is,
  `{"path":"entries/2"}`, and not a second time. The first structure
  is `{"path":""}`;
- a list written out whose items are numbers that a byte holds is
  bytes, in hexadecimal; any other list, and `[]`, is an array;
- integers are exact, past 64 bits too, where a plan counts on 64
  bits. A value that is a field of 4 bytes has its digits; any other
  float has those of 8 bytes;
- an instance whose `if` does not hold is not there, and neither is
  one that is only another name of a field that was not read. One
  that needs such a field is told;
- what cannot be worked out is not in the data and is told, on
  standard error for the command (`not computed: ...`) and in
  `Data::uncomputed` for the library: once for each structure when a
  value of the file is why, such as a division by zero; once for
  each instance, with how many others are like it, when trame does
  not know how;
- a description may stop before the end of a file. `trame parse` then
  tells the last byte that a field holds, those read at a position
  included, and that `--whole` prints the rest (`Data::furthest` for
  the library). The code stays that of a file that matches;
- `_io.pos` and `_io.eof` depend on when they are asked, and Kaitai
  works an instance out when it is first asked for. They are given
  when that moment is known, and told otherwise. A stream as a value
  is told;
- the steps are bounded: four million, and 256 for each byte and each
  field. Past that the file has no data and an error says so, rather
  than data with holes;
- a parameter of the first type (point 85) is no field of the file
  and is not in the data; what is computed from it is.

A computed instance that is a number, or true or false, is worked out
without a name looked for: what each name of its expression stands for
is found once for all the structures of a type
(`trame_core::computed::quick`). It is so when the expression names
fields, parameters and such instances of its own type, and asks numbers,
elements and counts of them. The evaluator is asked for every other, and
for each value that such an expression does not give: a division by zero,
a field that was not read, a number past 64 bits. The two give the same,
which a test holds on descriptions drawn at random. The structures around
one are known only when a value needs them.

To confirm: the steps counted are not the same this way. They are one for
each part of the expressions of a type, for each of its structures.

A plan and the evaluator work out the same numbers, past 64 bits too
(point 87), as the reader that Kaitai writes in Python. Where the plan has
no such number there is no match. Kaitai leaves it to the language it
writes.

## Point 101. What a file holds, in memory (5.9)

As built, to confirm. The
library gives the values themselves (`Parser::values`), and the JSON
of `trame parse` is what they print: one walk makes both, and what a
type read by a function found is there too. Text and bytes are
borrowed from the file, or from what its bytes decode to, wherever
nothing had to change.
- A name that comes twice in a structure or a map is there twice, and
  a look by name gives the last.
- A whole number is there whatever its size, a float of four bytes is
  told from one of eight, and a structure that stands elsewhere is
  its path.
- What holding a found value takes is counted before it is made, at
  most: a small file that says the same bytes many times is stopped
  before they are written.
- The numbers of a list may stay in the file (point 115).

## Point 115. Columns of numbers (5.8, 5.9, points 15 and 101)

As built, to confirm. An array of numbers of one type took 24 bytes for
where each is and 24 more for its value, whatever its size: 48 for a
sample of two bytes. It is now found as one field, whatever its length,
and its numbers stay where they are in the file.
- That holds however the array ends: a number of times, at the end of the
  stream, or on a number that says so, as a number of variable length does.
  It holds when expressions name the array or an element: the evaluator
  finds a number by its place in the bytes. An array of which nothing is
  kept while it is read is also read at once.
- The numbers that are checked one by one, or that have a name of an enum,
  are found one by one, as before; so are those of an array whose end asks
  for more than the numbers just read, as another element of an array.
- Whoever goes through the list sees no difference, and the JSON is the
  same. Whoever wants the numbers takes them all at once, in the type that
  they are of (`Column::numbers`), in vector code.
- `Parser::fields` gives one field for all of them, and a run counts them
  as one towards the most fields that it may find.
- A file that ends too soon is told so of the array, and not of the
  element where it does.
- To come: arrays of structures of a fixed size, a column for each of
  their fields; and writing back, where a column is copied.

## Point 116. Numbers that a plan works out (5.8, 5.9, points 15, 18 and 86)

As built, to confirm. What a type computes was worked out once a file was
read, for each of its structures. Where these are small and many, as in
Avro or MP3, that was most of the time. A number made of the fields of its
own structure is now written in the plan, where the rule of the type ends.
The run records it as one more field, of no bytes
(`trame_core::lower::worth`).
- It is written only where what the fields may be says that 64 bits hold it
  with a sign, for integers, floats of eight bytes, truths and names of an
  enum. What is made of a field or of an instance under an `if`, of an
  instance that is read elsewhere, of a float of four bytes or of another
  structure stays with the evaluator.
- An element that is not there or a division by zero records nothing, and
  the evaluator says why.
- The two give the same, which a test holds on descriptions drawn at
  random. They differ where the evaluator gives up and the plan does not: a
  step of an expression past 128 bits whose result is not,
  `(1 << 200) & 255`; and what a structure was handed while an array was
  being read, which the plan knows and gives as Kaitai does.
- Nothing of what is read changes for it. The plan is written without these
  numbers, then with them, and each rule is held to what it was: a type that
  would keep more than 32 numbers, or that nests in itself and would go
  deeper, leaves its own to the evaluator. Where writing it again takes more
  steps than a try may (`lower::MAX_TRY`), the plan has none of them.
- `Parser::fields` gives them, and a run counts them towards the most fields
  that it may find. `trame check` drops them from its plan.

## Point 117. Values told one after the other (5.9, points 101, 115 and 116)

As built, to confirm. The values of a file in memory are a list, which is
made, then gone through. Whoever takes each value once needs no list:
`Parser::told` hands them over in the order of the data, each name, value,
start and end as one event, and `trame parse` writes its JSON from these.
- Where each value is one field, or a number that the plan recorded, the
  events come straight from the fields, in one pass
  (`trame_core::contents::Pass`). Nothing is made, and text and bytes are
  borrowed from the file.
- An instance read at a position waits for the end of the fields of its
  structure, and comes in the order of the description.
- The pass stops at what it does not know how to tell: text in an encoding
  that is to be decoded, a number that the plan did not record in this file,
  a structure without a field where some type computes a value. The values
  are then made, and told from where it stopped: an event is never told
  twice, and never missing.
- A description that reads a syntax, or a type that is not described, has no
  pass, nor has one that computes what a plan never records: a text, a list,
  a structure, what is made of the fields of another structure. Its values
  are made first, and the events are the same.
- An error is that of `Parser::values`. Some events may have been told before
  it.
- Tests hold the two to the same events, on every file that the tests of the
  lowering read and on fields changed at random.
- To come: passing over what is not asked for, which the fields already
  allow, as each says how many it holds.

## Point 119. A file read while it comes (5.9, points 26, 41 and 117)

Asked by the maintainer: `trame parse` reads a stream, a capture of a
network that goes on among them. As built, to confirm:

- `trame parse --each FIELD` prints a line for each element of the last
  field of a file, as soon as the last of its bytes is there. In the
  library it is `Parser::each`, which is given bytes in pieces of any
  size.
- It is the same plan but for one thing: the last field, repeated to the
  end of the file, is repeated as often as it can be. What was read is
  dropped, but for what stands before the first element: that and the
  bytes that are left are read as a file of their own. Both engines read
  so.
- Before it starts, the description says whether that gives the same
  elements (`model::elements`): none may ask where the stream ends or
  where it stands in it, look at another element, or end within a byte.
  A description of which one of these cannot be ruled out is refused,
  with the field that is in the way.
- An element that does not match is told apart from one that is not
  whole yet by why the run stopped (point 41): at the end of the bytes
  for want of more, or on what is there. The first ends the reading at
  once, with the number of the element and its place in the file.
- An element that says how long it is (a packet) is read once, when it is
  all there. One that does not is read again from its start each time more
  of it comes, and one that never ends is kept in memory for as long as it
  grows.

`trame corpus each corpus/manifest.tsv <store> <descriptions>` reads so
the 258 files that have a description, in pieces of 1 to 65 536 bytes: 18 types can be, and the 61 741
elements of their 39 files are those of the whole files. Of the 222 formats
that the command carries, 38 can be.

A list that ends by a condition is read so too, as the chunks of a PNG file
are, when that condition asks for the element, what is before the list or
`_io.eof` alone. After its last element the rest of the input is read,
counted and told.

Not done: a list with fields after it; writing a file element by element.
