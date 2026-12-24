# Bytes and strings: comparisons

What they are asked for, compared, and kept as values.

## Point 31. Bytes and strings compared

A plan keeps numbers: every constant
of a description has a number, and a field that is compared keeps the
number of the constant it is, or 0. Readings to confirm: the value
compared is the one the data gives, up to the terminator, or without
the padding when there is no terminator (point 50; the first reading
took the padding off first, and Kaitai's suite says otherwise);
bytes or a string that were not read, their `if` not holding, are
equal to no constant, not even the empty one; an empty list `[]` is
not taken as bytes; a constant that holds the character U+FFFD is
refused, since a decoder gives it for bytes that are no text.
Raised while implementing, and corrected since (point 50): a string
in UTF-16 ended by a terminator was ended at the first zero byte,
where Kaitai (0.11) ends it at a zero of two bytes.

## Point 75. What bytes and strings are asked for (5.2, points 31, 38, 46 and 71)

As built in `lower/strings.rs`, to confirm.

**A number, kept where the field is read.** A plan keeps
integers only. What an expression asks of bytes or of a string is
an integer: how long they are (`size`, `length`), one of their
bytes at a place that is written (`x[0]`, `first`, `last`), the
least and the greatest (`min`, `max`), the number a string writes
(`to_i`, in a radix that is written, from 2 to 36). It is worked
out once, where the field that holds the value is read, in a view
that is the value and nothing else, what Kaitai holds: up to the
terminator, without the padding. It is kept in a slot of the
rule, one for each thing asked of a field, and every use reads
the slot. What is asked of a value that another structure holds
is asked of that structure, as any value of it (point 66). What a
description writes out is asked without reading.

**A string that an expression makes** is made by the plan when it
is asked anything else (point 103), which was refused here. When it
is only compared with constants, which constant it is is
known from what it is made of: bytes read as text (`to_s`) are a
constant when they are its bytes in that encoding; a string
reversed, when the string is the constant reversed; a string
joined to a constant, when the string is the rest of it; a part
of a string (`substring`) between two places that are written is
looked at where the string is read, one slot for each part. A
constant that an instance names (`ack` for `[65, 67, 75]`) is
that constant where it is compared, through 8 instances at most.

**What has no answer** is a file that does not match, only where
the value is looked for, as for a division by zero: the first
byte of no bytes, a string that writes no number, a part that the
string does not have.

**Refused by name** at this point, and read since point 103 but for
a radix that is worked out: a place, a radix or the places of a part
that are worked out; the length of a string in an encoding that is
not known (`encoding/{name} for a string that is measured`; `to_i`
and a part in UTF-16 or UTF-32 are read since point 89); a number
written as text (`n.to_s == "5"`); a made string asked anything
but which constant it is; bytes behind `process` asked anything;
and two values that are both read, compared, ordered or joined,
whichever structure holds them: a plan has no memory for the
bytes of one while it looks at the other.

**The cost.** One kept slot for each thing asked of a field, and
one borrowed where the value is cut inside counted bytes or
ended by a terminator, against the 32 of a rule (point 70): 33
things asked of one type are refused by name, with a test.
`image/png`, 169 rules, fits. Every loop over a value is over
its bytes, within the bound on the work of a run: twenty
radixes asked of 300 000 digits is an error, by a test.

Chosen by the worker where the user guide and the suite are
silent, to confirm:
- the length of a string is its characters, whether its bytes
  are well formed or not: in UTF-8 the bytes that do not
  continue a character, in UTF-16 the code units that are not
  the second half of a pair, in UTF-32 a quarter of the bytes;
  one byte each in ASCII, ISO-8859-*, the WINDOWS-125* and
  CP125* pages, CP437, CP866 and KOI8-R;
- a string writes a number when it is a `-` or a `+` or neither,
  then digits of the radix and nothing else, at least one,
  letters in either case; a number too large wraps at 64 bits.
  The suite says only that text after the digits is an error:
  the `+`, the wrapping and the empty string are the worker's;
- what no number is, in the slot, is the lowest number of 64
  bits: a string that writes exactly that number is taken as
  writing none;
- a field that is not read, under a condition that does not
  hold, answers 0 to what is asked of it;
- `size` and `length` are both taken on bytes;
- `last` of the type's own repeated bytes is that of the last
  element, and not while the elements are read again;
- the places of a part are counted in characters; a part the
  string does not have whole, or places out of order, is no
  match where it is looked for;
- a string reversed is its code points in the other order;
- a made string joined to a constant that the constant compared
  never starts or ends with is never that constant, and what it
  is joined to is then not asked;
- the bound of 8 instances through which a constant is named.

**Measured** by the integrator at the head of the code: the
gallery, 189 lowered of 194 and 186 with nothing left unread,
where 184 and 178: `png`, `nitf`, `zchunk`, `uf2` and
`php_serialized_value` are lowered; Kaitai's tests, 321 and
319, where 318 and 316; the suite, 304 specifications pass
where 300 did, 1 356 asserts of 1 372 hold, the engines confirm
212 of the 331 asserts that the data does not settle, where
154, and no specification that passed stops passing; the
corpus, the engines agree on 286 files of 286, where 276, the
three files of `png` are read whole with the description of the
gallery, and 61.2 % of the bytes counted are given to a field,
where 60.4 %. One line of the corpus moves the wrong way and is
explained in its report: two files of `nitf` that were not run
do not match, one that is not NITF and one for a field the
description reads whatever the compression is. Lowering the
gallery takes 744 672 steps where it took 672 934 (point 74),
and 0.35 s where 0.32 s.

Tests that existed were changed where they counted on a refusal
that is lifted, each given another refusal to count on: the
example of a description that gives no parser, in the tests of
`trame-cli` (`src/lib.rs` and `tests/trame.rs`), is a `to_i` in
UTF-16 where it was one in ASCII; eleven cases of
`trame-ksy/tests/lower.rs`, three of `lower_arrays.rs`, one each
of `lower_casts.rs` and `lower_instances.rs`; three lines taken
out of `lower_lists.rs`, whose case is in the worker's file.

By the integrator, on the rebase: one case of the worker's tests
counted on Shift_JIS being unknown to `to_s`, which it no longer
is since point 71; it counts on KOI8-R. And the list of the
encodings of one byte for each character, above, is the
worker's, written before `trame_core::encoding` was below: the
two are not one list yet.

**Not done.**
- Bytes compared with bytes that are both read
  (`_ == records.last`): it would take a loop over two kept
  places, within one stream only. It keeps
  `repeat_until_term_bytes` and `repeat_until_term_struct`
  refused, which would then meet the first fault below;
- an order between bytes or between strings, which keeps
  `archive/nix_nar` refused, the one description of the gallery
  that a construct of bytes still stops;
- a number written as text: the worker wrote it, and left it
  out because four tests of `trame-bench` use `n.to_s + "!"` as
  their example of a value no engine confirms. The patch is in
  the worker's notes, outside the repository;
- a place, a radix or the places of a part that are worked out
  (`to_i` and a part in UTF-16 or UTF-32: point 89); two made strings
  joined to each other; strings with `{}` inside.

Raised by the worker, not changed:
- a repetition whose round takes no byte ends (a limit of plans
  that was there): with `terminator: 0x55, consume: false` and
  `repeat: until`, the elements after the first are empty, and
  on a file of the suite one element is read where Kaitai
  expects two. Such descriptions are lowered now, so the limit
  is met one more way; no specification that passes is
  concerned;
- `switch_else_only`, a choice on bytes whose only case is `_`,
  is worked out as a number (`lower/choices.rs`) and refused;
- a method with arguments on a value reached through `_parent`
  or `_root` (`_parent.name.substring(0, 1)`) is refused
  `expr/method`; without arguments it is lowered;
- `strings.rs` has a sum of its own that `lists.rs` has too;
- the evaluator of the suite does not order bytes against a
  list: 5 asserts of `expr_bytes_cmp` stay not judged.

## Point 78. Bytes and strings that are read, compared with each other (5.2, points 31, 46, 71 and 75)

As built in `lower/compared.rs`,
`made.rs`, `carried.rs` and `until.rs`, to confirm.

**Two values that are read** are compared, or put in order, where the
comparison is written: a field keeps where its value starts and how
long it is, two slots, and a loop walks along the two, one step of
the run for each byte they share. That holds within one stream. The
element before the one being read is compared the same way
(`_ == records.last`, `entries[_index - 1].name`): what is asked of
it is kept from one round to the next. A byte at a place that is
worked out (`raw[n]`) is looked at once the place is known.

**A string that is made** is compared with constants, as before
(point 75), and more of them are: two strings joined, a string with
values inside, a number written as text. What is made of constants
alone is a constant.

**Rounds that end on an element of no byte.** The last element of a
`repeat: until` may take no byte. A plan does not keep the fields of
such a round, so the element is read once more after the rounds.

**Refused by name**: strings in two encodings; an order in UTF-16 and
Shift_JIS, where bytes do not say the order of characters; decoded
bytes compared; a string made of what is read and compared with
another one that is read; more than 64 pieces in a joined string
(`MAX_PIECES`), or constants cut in more than 256 ways (`MAX_CUTS`).

Chosen by the worker where the user guide and the suite are silent,
to confirm:
- a value that was not read equals nothing, itself included: only
  `!=` holds of it;
- strings are ordered by the numbers of their characters in Unicode;
  a byte that is no character stands at its own number;
- in a joined string, a value inside that is not a string is written
  as `to_s` writes it, a boolean as 0 or 1, an enum as its number;
- a number written as text is its decimal writing and no other: `05`
  is not 5;
- a choice whose only case is `_` does not work out what it is made
  on;
- a place that the bytes do not have is no match where it is looked
  for;
- a method with arguments is asked of a structure above, or of one
  that is handed, only when its arguments are written out.

By the integrator: an element that is read once more was compared
with itself instead of with the one before it, when `valid` names
both. A file that matches was refused. It is corrected, with a test.

**Not done**: `(a + b).length`, `n.to_s.length`, and any other
question asked of a made string; two arrays compared; a comparison
across encodings.

Raised, not changed: the last element of an array of strings, asked
its size in the size of the next one, answers 0; a round of no byte
whose condition does not hold still ends the rounds, a limit of plans
(point 75).

## Point 91. A plan makes bytes and text (5.2, 5.8, points 75, 78 and 88)

As
built in `plan/make.rs`, to confirm. A plan kept numbers only, so a
string that is made, joined or cut had no place to stand: this is what
most of the gaps of point 88 come from. `Op::Make` joins pieces
(constant bytes, bytes of the run wherever they stand, one byte that
is a number, a number in decimal), then changes the whole (from an
encoding to another, its characters in the other order, some of its
characters), and keeps the result as a stream of the run. Two slots
take its address and its length: from there on it is read as any bytes
are. Text that is made is UTF-8, so two texts are the same when their
bytes are, and stand in the order of their characters.

Both engines make them in one place, `Streams::make`. It costs one
step, one for each 16 bytes joined and one for each 16 bytes that a
change gives, within the bounds on steps and on decoded bytes.

**Measured by the worker** on a machine shared with others (release,
best of 9, `cargo test --release -p trame-jit --lib made::one --
--ignored --nocapture`): four bytes of the input kept as a stream take
60 ns compiled and 74 ns by the reference; two pieces and a dash 80 and
88; the same to UTF-16, 254 and 217. Four bytes that a `process` xors
take 49 and 79.

Chosen by the worker, to confirm:
- a made stream says that it was decoded from no byte
  (`Stream::is_made`), and a field found there ends nowhere in the
  file;
- an operation has 64 pieces and 16 changes at most; what needs more
  joins streams that were made before;
- it fails, as a check that does not hold, for a number that is not a
  byte, a piece that is not whole in one stream, bytes that are not
  text, a text that the encoding cannot write or writes in two ways,
  characters that the text does not have;
- an encoding is its first name in the keys of units and in stored
  code: that name does not change.

The lowering does not use it yet: that is the next step.

## Point 103. Bytes and strings as values of a plan (5.2, points 31, 50, 75 and 98)

As built in `lower/values.rs` and `lower/elements.rs`, to
confirm. A value that is bytes or a string is two numbers: where it
starts and how many bytes it is. What a field reads has them already.
What an expression makes (strings joined, reversed, cut, a number
written as text, bytes read as text) is written by the plan in a
stream of its own, and asked and compared there as what is read is.
A string that is made is in UTF-8.

So bytes and strings are compared with each other and put in order,
whatever their encodings; handed to a type; what `valid` says of a
field; the key of `process: xor`; what a choice is made on, and its
cases; an element of an array or of a list, at a place that is worked
out, the least and the greatest included. The list of constructions
of Kaitai that were tried and did not work
(`trame-cli/tests/constructs.rs`) was then empty. It was a list of
what was thought of: point 106 fills it again from what the lowering
refuses.

Chosen by the worker, to confirm:
- a value that was not read, its `if` not holding, can be part of
  nothing that is made, which is no match. Of one that is compared,
  only `!=` holds; a choice made on it takes its default; it may
  stand in a list, which then has no least and no greatest;
- strings in two encodings are compared as text, in UTF-8; bytes that
  are not text in their encoding are no match there;
- text that is made of bytes and compared with a constant is not
  checked to be text: `b.to_s("UTF-16LE") == "a"` is false on bytes
  that are no text, where the evaluator has an error;
- a field in ASCII compared with one in UTF-8 is compared as its
  bytes stand;
- Kaitai builds a list before it asks anything of it: every value of
  it is made, and one that cannot be is no match;
- a parameter that declares no type takes bytes, as the guide of
  Kaitai says: a description that hands it a number or a string is an
  error, told as it is read. A library of the model that was not read
  from a description may hand it a string or a number;
- a key of `xor` of no byte is no match;
- the cases of a choice are looked at in the order they are written;
- an instance that asks where the stream stands is worked out once,
  where it is first asked for, as Kaitai does. One whose `if` did not
  hold has no value yet, and is asked again;
- an order against a constant that the encoding of a field cannot
  write is answered, in UTF-8; `==` with it is false.

**Refused, by name**: an instance that is a list, or one of two arrays
or structures, and that asks where the stream stands; a list with an
item that is worked out, compared with bytes (`[n, 3] == b`); an
element of an array that a type is handed, where something is read;
more than 32 values kept in one type. Kaitai reads all of these. A
radix that is worked out, and bytes or a string handed to a function
given to the library, were refused too and are read since (point 106).
