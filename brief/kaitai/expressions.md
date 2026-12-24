# Expressions

Casts, sizes known before reading, what is asked for and what is not.

## Point 28. Sizes known before reading

Reading to confirm: `x._sizeof`,
`sizeof<type>` and `_sizeof` are numbers the lowering works out, never
the engine, as Kaitai's compiler does. Only what is always there and
always as long has a size: not a field under a condition, repeated a
number of times that is read, ended by a terminator, or of a type that
a value chooses, even when every case is as long; not a structure that
ends inside a byte. A size is worked out through 64 types inside one
another at most. Since then, a field under a condition counts, and so
does what ends inside a byte (point 93).

## Point 42. Casts, as lowered (5.2)

Readings to confirm. The user guide of
Kaitai Struct says that a cast enforces the type of an expression
that cannot be inferred, and that a wrong one is an error in most
languages; it says nothing of numbers.
- An integer cast to an integer type keeps its value. When the type
  cannot hold it (`256.as<u1>`, `-1.as<u4>`) there is no match, only
  where the value is looked for: it is neither cut to the size of the
  type nor kept as it is. Set aside: cutting it, which is what a cast
  does in C and what a reader may expect.
- `.as<u8>` and `.as<s8>` keep the 64 bits: a plan has numbers of 64
  bits, and a negative one seen as `u8` is the number of the same
  bits. It is compared as that number since point 87.
- A member asked through a cast of a field that read another type,
  that was left as bytes, or that was not read, is no match, only
  where the member is looked for. This is stricter than a plain
  field that was not read, which is 0.
- A cast to the only type a field has changes nothing: what was not
  read is 0, as without the cast.
- A condition or an enum cast to an integer is its number. Refusing
  it would take expressions that know their type.
- `_parent.as<t>` where several types read this one is lowered: a
  caller of another type says the value is not there. Where no
  reader is a `t`, it is lowered too and fails wherever it is used.

- A float cast to an integer is cut toward zero, and is no match if the type
  cannot hold it. A number cast to `f4` is the nearest of those; to a
  condition, it is true unless it is 0, and what is not a number is true.
  Bits are held as in `u8`.
- A cast to what says less of a value than it is (`struct`, `io`, `any`, an
  array of what its elements are) changes nothing.

Refused by name: a cast to a type that is not found or that the field never
reads, and the least and the greatest of an array seen as one of wider
elements.

Raised. Each choice of types seen through a cast costs a rule one of
its 16 slots, and one more for each value asked: three descriptions
of the gallery now stop at that limit, one alone. `java_class` reads
its constant pool again from the start for each name it looks up: no
time was measured on a large class. A `long` of that pool is followed
by an entry of no byte, which the rule of point 38 stops.

## Point 59. Rules of casts that tests now hold (point 42)

The mutation run
over the lowering of casts left 18 breaks that no test caught. Four
were closed by the tests of point 54. Of the other fourteen, made
again by hand where the code now stands, 12 fail a new test and 2
change nothing that can be seen, each with the reason and what was
tried. No fault was found in what is read. Readings that follow
from what was built and are now stated by a test, to confirm:
- an instance whose value is a cast gives, for an element of an
  array of the type it sees, the plan of the cast written out;
- a number reached through a cast to a type is cast to an integer
  type like any other: 257 as `u1` is no match;
- a cast in a computed instance names its type from the type that
  declares the instance: a name that only the type using the
  instance knows is not found;
- `_root.as<one>` in a first type that is no `one` is a cast that
  may fail. Point 42 says it of `_parent` only;
- in an instance that depends on where the stream is, what may be
  no match is refused as a cast when a cast is among what may fail;
  a cast that always holds and a size are worked out;
- an element of what is no array (`kind[0]`) is refused as an
  element of an array, whatever it is seen as and whatever follows.

Two names of refusals disagree with their neighbours and are held
by no test: an element of an array behind a cast of an element
(`items[0].as<two>.list[kind]`) is refused as an element of an
array where a number or a size there is refused as a cast to a
type that is never read; and a type not found through an instance
is refused as an element of an array for `[0]`, as a cast to a
type that is not found for `.last` and `.size`. What is refused is
the same; only the name differs.

## Point 93. Expressions and keys as the compiler of Kaitai has them (5.2, points 28, 65, 86 and 88)

As built, to confirm. What the user guide does not
say was read in the compiler (`469a5bcb`), and nothing copied. The list
`GAPS` of point 88 goes from 93 lines to 67: one was added on the way, a
number among the types of a choice that has a `size`, which takes all of
the size here and its own bytes in Kaitai.

**Expressions** are read by Kaitai's grammar: strings side by side are
one, `.5` and `5.` are floats, `007` is refused, a word may touch a
number (`1or 2`), `not`, `and` and `or` are names where no operator may
stand, a name that starts with `::` is looked for from the first type.
In the data, a string has `to_b`, bytes have `index_of`, and a list of
numbers that bytes hold is asked what bytes are. Bounds of trame's own:
128 bits for a whole number, a finite `f64` for a float, no half of a
surrogate pair.

**The stream of another structure** (`part._io.pos`) stands, in the
data, where the sequence of `part` ended.

**Keys.** The importer passes over a key that says nothing where it
stands (`ks-zero-copy-substream`, a terminator on a number, a size
beside `contents`), and reads the others as the compiler does: `_on`,
`imports` as one string, a parameter with no name, the booleans and the
octal numbers of YAML 1.1.

**Sizes** (`_sizeof`, `sizeof<>`), which replaces what points 28 and 65
say of a field under a condition: every field counts, there or not, and
a size in bytes is rounded up. The place of an element in an array still
takes only what every file takes.

**An instance with neither `pos` nor `io`** that takes bytes, which
point 65 left refused, is read where its stream stands when it is first
asked for, and leaves the stream where it ends: before the field that
asks for it, when that field asks whatever the file says, or after the
sequence, in the order of the description, when the structure has a
stream of its own. Any other is refused by a name that says what is not
known: a stream shared with what holds it, part of a byte, a field that
may not ask. Where a stream stands is no longer told in the data when
such an instance may have moved it.

Chosen by the worker, to confirm:
- `index_of` a number that no byte holds is -1; `to_b` of a character
  that the encoding lacks is an error;
- `_sizeof` of a repeated field is that of all its elements (Kaitai's
  compiler fails on it);
- what is not bits starts on a byte in a size as it does when it is
  read: `b4`, `u1`, `b4` are 3 bytes, and 2 for Kaitai's compiler (2
  here too since, point 99);
- two instances with no position that one field asks for are refused
  (read in turn since, point 100).

**Measured by the worker**: the reports on Kaitai's tests, the gallery,
the suite and the 303 files of the corpus are the same, byte for byte,
and so are the steps of the lowering.

Left, known and different from Kaitai: the arguments of a type with a
size that name `_io.pos` are worked out before its bytes are taken, and
after in Kaitai; a list of fields of one byte (`[n, m]`) is a list in the
data and bytes in Kaitai; `['65']` in `contents` is text here and a byte
there; `any-of` with one value and `xor` with no parentheses are
refused. Since then those about arguments, `contents` and `xor` are
taken away (points 98 and 99).

## Point 96. Floats, lists, choices and cases that are worked out, in a plan (5.2, point 88)

As built, to confirm. The 17 constructs of this group that
a plan did not say are said, with no change to an engine: elements,
`min` and `max` of floats, read or written in a list; a choice made on a
float; a case that is any expression; two lists compared or put in
order; `index_of`; anything asked of one of two arrays, structures or
streams; a key of `xor` that is a list worked out, or one of two.

One behaviour was not that of Kaitai and now is: a number or bits among
the cases of a field that has a size, a terminator or a `process` is
read as if the field had none.

Chosen by the worker, to confirm:
- with something that is not a number among several floats there is no
  `min` and no `max`: no match where one is asked for. One float alone
  is its own, whatever it is;
- a whole number beside a float in a list is a float, in the data too, and
  so are those of a list beside a list of floats, in a list or as the other
  side of a condition;
- cases are tried in the order of the description, where Kaitai sorts
  them by their text: it matters only when two are the same;
- two lists of numbers larger than bytes are compared as bytes are,
  where Kaitai compares no arrays;
- `index_of` a number that no byte holds is -1; of bytes that were not
  read, no match. A list whose items may not fit a byte has none;
- a list with an item that may not fit a byte is a key of `xor`, and no
  match where one does not.

**Left**: a whole list handed to a type; a whole array that is read, as
a value; the fields that a choice makes of floats and that an array of
such fields holds; an alias of a structure under an `if`, which is
followed without it; in the data, `(c ? 3 : 2.5) / 2` divides whole
numbers where the first side is taken, and Kaitai divides floats.

## Point 97. What an expression does not reach is not asked for (5.2)

As built,
to confirm. Kaitai reads an instance when something asks for it. Past an
`and` or an `or` that is settled, in the side of a `?:` that is not
taken, in a later case, under an `if` that says no, by an array with no
element, nothing asks. A plan now tries such an instance: one that
cannot be read is left out, and there is no match only where something
reaches it. An array that is an instance is no longer needed because it
is named.

Chosen by the worker, to confirm:
- a computed instance whose `if` says no is 0 in a plan when its value
  names an instance that may not be there;
- an instance that depends on where the stream is, first named where it
  may not be reached, is refused to the fields that follow and name it:
  where it is read depends on the file. Neither the gallery nor the
  suite has one.

**Measured by the worker**, for this point and the one before: the
reports on the gallery and on the corpus are the same; the engines
confirm 312 asserts of the suite, where they did 306. Lowering the
gallery takes 829248 steps, where it took 746215, almost all of them
more for `elf`, and 10 % more instructions.
