# Arrays

Arrays as values, and what they are asked for as a whole.

## Point 38. Arrays as values, as lowered (5.2)

Readings to confirm. A plan
keeps where an array starts and how many elements it has, and reads
again from its bytes an element that an expression names; the last
one read and the one before the element being read are not read
again. An array that is not read, its `if` not holding, has no
element and its number is 0, where Kaitai stops with an error. In
`repeat-until` and in a check, the element just read already counts
in the number and is the last one; in its own size and arguments it
does not: this was taken from what is remembered of Kaitai's
generated code, and is to be checked against its documentation. An
element of an array of the structure above, with an index that is
not a constant, needs that structure to be of one type. A first, a
last or a constant element of the array of another structure is
worked out by that structure each time it is read, used or not. An
element that is not there fails only where Kaitai looks for it: a
value handed from one structure to another carries whether it is
there. An array that is an instance and is named only in a branch
that is not taken is read all the same, as any instance (point 36).

Raised. Reading again costs: each element of an array whose elements
have no one size, named in turn, costs the square of the length, and
arrays whose elements name each other multiply that; only the case
with no end is refused. The rule that every round of a repetition
moves forward stops sound files, an Ogg page with a segment of
length 0, an `rpm` with empty elements: with a bound on the work of a
run (point 36), a counted repetition could let a round read nothing.
It does (point 48).
One description needs 18 numbers kept where a rule has 16 slots
(`MAX_SLOTS`; more since point 70). A computed instance that names the place in the stream
and is an argument of the elements of an array that is an instance
is worked out again for each element, where Kaitai would keep its
first value: seen in the code, with no case that fails.

## Point 54. Rules of arrays that tests now hold (point 22)

The mutation run
over the lowering of arrays left 49 breaks that no test caught.
Made again by hand where the code now stands: 42 fail a new test, 3
fail a test written since, and 4 change nothing that can be seen,
each with the reason and what was tried. No fault was found. Four
readings follow from what was built and are now stated by a test,
to confirm:
- the `if` of a computed instance is not worked out when its value
  neither divides nor takes an element. Kaitai would stop on an
  `if` that takes an element past the end of an array; trame reads
  the file;
- an element of an array of another structure (`header.a[n]`),
  where that structure computes its byte order, is refused by name;
  the size of the array (`header.a.size`) is lowered;
- a type read by one type directly and by another through a choice
  has no one type above it: an element of an array of `_parent` is
  refused there;
- an element written out in an element written out
  (`_parent.rows[1].cells[0]`) is handed down by each type above;
  one whose place is worked out (`rows[1].cells[1 - 1]`) is refused.

## Point 76. What an array is asked for as a whole (5.2, points 63, 73 and 75)

As built in `lower/array_values.rs`, to confirm.

**Lowered.** The least and the greatest element of an array of
integers (`min`, `max`), kept in a slot as the array is read. A list
that an expression writes out, or a computed instance that is one,
asked how many elements it has, for its first, its last, its least,
its greatest or the one at a written place, seen as it stands or as
an array of a type or as bytes. An element that is bytes or a string,
at a written place of an array that is read, compared with constants:
which constant it is is kept in one slot for each such place. An
element of the array of a structure that a field holds.

**Refused by name**: the least or the greatest of strings, of bytes,
of floats and of structures (`expr/array: min of strings`); an array
as a number; the last element of an array of strings, in what says
how an element of it is read.

Chosen by the worker where the user guide and the suite are silent,
to confirm:
- an array with no element has no least, no greatest, no first and
  no last: no match, only where one is looked for;
- while the array is read, the least and the greatest are those of
  the elements read so far, the one just read included in
  `repeat-until` and in `valid`;
- numbers are compared as signed, 64 bits wide (point 22; no longer
  those of eight bytes without a sign: point 87);
- a list seen as an array of a type has each element cast to it;
- every number of a list is worked out whatever is asked of it, and
  one that cannot be is no match.

Two commits of this change hold a panic that the third one after
them takes out: they are not to be used alone.

Raised, not changed: `params.rs` works out what is asked of a list
that is handed to a type without working out its other elements.

## Point 107. Fewer elements than none (5.2, point 48)

Kaitai counts from zero
up to the number: a count below zero is an empty array, in every
language it writes. trame gave up on the file. The lowering now makes
such a count zero, and the operation of a plan is as it was. A count
without a sign that is 2^63 or more is not below zero: no stream
holds as many elements, and the file does not match.

Found by reading files broken at random with both programs, eight of
9 500 made from the corpus: a model of Quake and a shapefile, whose
counts are read with a sign.

## An array asked while it is read

As built in `lower/noted.rs`, `lower/later.rs` and `lower/awaited.rs`, to
confirm. Kaitai works out a computed instance when something asks for it, and
keeps it: what an element says of its array is then what the array is at that
time.
- The elements that cannot be read again are written down as they are read, one
  record for each, and only where reading again is refused.
- What an element asks of the size or of the last of its own array, for a value
  worked out later, is refused by name: a plan would hand it the array as it
  was so far.
- So is a computed instance of the structure that has the array, when it says
  how many elements there are or what the last one is, and is asked for at each
  element (`lower/first_asked.rs`): Kaitai keeps the value of the first that
  asked, and which one that is, the file says. It was worked out again at each,
  which is another value. It is refused even where the first value happens to be
  the right one.
- In the data, what an element is handed of its array (`type: p(x.size)`) is
  what the array was then: 0, 1, 2 for three elements, and no longer 3 for each
  (`computed/growing.rs`). An instance that something may have asked for while
  the array was read is told as not computed, unless the plan recorded what the
  structure was handed then (point 116).
- A value that a structure computes from a field read after it is written where
  it is asked for (`lower/awaited.rs`), when what it is made of no longer
  changes by then: constants, parameters, fields, instances that another
  structure keeps, and arrays that are known to be read to their end. A stream
  moves: a value made of where it stands is refused.
- Asked of an element, or of what is under an `if`, it is written with what has
  to hold for the structure to be there, and is no match where that does not. An
  instance under an `if` is written as a hidden instance of whoever asks. A
  negative place is no match, where Python counts from the last.
- What is written out has at most `MAX_PARTS` parts, 65 536, all together: a
  value that doubles eight times over is read, and one that does so twelve
  times is refused by name. A test holds both.
- `_parent` of a first type that is inside itself is given where its own
  description reads it there; asked of the outermost one, it is no match. A
  root that nothing reads inside itself stays refused.

## Lists that another type has

As built in `lower/far_lists.rs` and `lower/float_lists.rs`, to confirm.
- An element of a list that another structure computes, or that a type is
  handed, is asked of whoever has the list. At a place that is worked out, each
  element is asked for, 32 at most, and the one at that place is taken where it
  is wanted; when whoever hands the list knows the place as well (a number of
  `_root`, of `_parent` or another parameter), it is taken there.
- An element of a list that was not read, its `if` having said no, makes the
  list no match where the list is built, and is nothing in the data.
- An array of integers is handed as one of floats where floats are taken; Python
  leaves them integers. An integer past 53 bits compared with a float is taken
  as the nearest float; Python compares them exactly.
- Bytes that are no text are equal to no string; Python stops there.
- An element at a place that only the type which is handed the array reads, of
  an array whose length no description says, is found in what is written down of
  its elements as they are read (`lower/handed_arrays.rs`). Every array that is
  handed for the parameter writes down the same. They must be of one type;
  beside a list that an expression makes, the element is refused by name.
- An element of a choice whose cases are all of one type is asked for its lists
  as one of that type.
