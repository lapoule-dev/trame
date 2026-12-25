# Streams

Instances with no position, reading from one stream to another.

## Point 65. Instances with no position, and more of their streams (5.2, points 36 and 58)

As built in the lowering, with no change to a
plan or to an engine. Kaitai's behaviour is taken from the guide
(4.13, 4.14, 5.4, 5.5) and the suite; where both are silent the
worker chose, and each choice is a reading to confirm.

**An instance with no `pos`.** The guide shows instances with
`pos` or `value` only, and says that an instance is read when it
is first asked for; the suite has none that is read without `pos`.
Chosen: it is read where its stream stands when it is asked for. A
plan does not know that moment, so such an instance is lowered
only where the place cannot matter, when it takes no byte: a size
of 0, a type whose sequence is empty, a choice of such types, once
or a number of times. That is what the six descriptions of the
gallery that write one mean by it. With `io`, the structure read
stands at the start of that stream, which is its own. One that
would take bytes stays refused (`instance/with no position`; read
since where its place is known, point 93). One
repeated until a condition is read as one repeated a number of
times, and one repeated to the end of its stream is there no time
at the end; before the end nothing ends it, in Kaitai neither. A
count of nothing that no byte bounds ends at the bound on the work
of a run, tested with every engine.

**The stream of an instance.** `io` may be the stream of a
structure however the structure is named, an element of an array
included; one of two streams, by a condition; or a computed
instance that stands for one. A stream that is a parameter is
refused by a name of its own: streams are not handed as values.

**`_io` inside an instance read in another stream** is the stream
of the type that has the instance. The suite says so for a size
(`instance_io_user_earlier`: `_io.pos != 0x0e ? 4 : 0` is 0 for
the one structure whose own stream stands at 14), which
contradicts what point 36 had taken. Chosen: the same for every
key worked out in the other stream, the arguments of a type, the
number of times, a terminator. Its value is worked out before the
plan goes to the other stream, and kept. An element of such an
instance that is read again, to find a value an expression names,
has nothing kept: what it asks of the stream of its type stays
refused.

**An instance asked for while it is read.** Three things were
refused as `instance/defined by itself`:
- one whose own keys ask for it: it stays refused under that name;
- one that only looked so: inside the type that the instance `x`
  reads, `_root.x.y` is that type's own `y`. It is lowered: a
  structure is named through the instance that reads it as through
  the field that holds it (point 58), and that reading, extended,
  is to confirm with it;
- one that Kaitai reads and a plan cannot: an instance of a
  structure read inside `x` asks for `x`. Kaitai reads an instance
  when it is asked for, so it reads `x` whole first; a plan reads
  the instances of a structure with the structure. Refused by a
  name of its own, `instance/asked for by what is read in it`:
  `elf` has one. Since point 66 it is read, and the name stays for
  a sequence that asks.

**A member of one of two things**, `(c ? a : b).x`, is `c ? a.x :
b.x` wherever a number is written, not for streams alone.

Readings to confirm, besides those above:
- the position and the end of the stream of the type, asked inside
  an instance read elsewhere, are those when the plan reads the
  instance: before the field that first names it, or after the
  sequence. Kaitai's moment is when the instance is asked for,
  which can be later;
- when `io` names the very stream the type is read in, the value
  is still the one before going there.

Four cases of one existing test counted on refusals that are
lifted, and now expect a plan.

Measured, by the commands of the reports, at the head of the
branch: of the gallery, 160 descriptions are lowered with nothing
left unread, where 154 were, and 21 leave 31 instances unread,
where 27 left 46; none more is lowered, 181. Of the descriptions
of the suite 304 are lowered, where 303 were, and 282
specifications pass, where 280 did: `instance_io_user_earlier`,
16 asserts of 16, and `expr_io_ternary`, 3 of 3. Of the corpus,
the same files are read and the engines agree on all 268; 129 give
every byte to a field, where 128 did, and four files give 250
bytes more. No line moves the wrong way.

Left, with what each would take: decoded bytes read from outside
the structure that decodes them (a plan that goes to a place in
another stream of the run, in both engines: done, point 92); an
instance asked for
by what is read in it (instances read after the structure that
holds them is whole: done, point 66); an instance with no position
that takes
bytes (when it is read is to be said; none is left in the
gallery); a stream as a parameter (streams as values).

## Point 92. Reading from one stream to another (5.2, points 48, 65, 66 and 88)

As built, to confirm. An address says its stream, since no two
bytes of a run have the same one: `Op::At` reads in the stream that
its two addresses are of, the input, bytes that were decoded or bytes
that were made, whichever is being read, and the run is back where it
was after it. So an instance is read in decoded bytes from outside them
(`io: body._io`) and in what holds them from inside (`io: _root._io`),
a stream is handed across, and decoded bytes are asked what any bytes
are: how many, one of them, the least, the greatest, equal to others.

A plan whose rules neither decode nor make bytes has the code it had.
In the others, a rule that holds an `Op::At` is another unit, with
another key, which asks the host for the stream when the addresses are
not of the one being read.

Chosen by the worker, to confirm:
- going from one stream to another takes no step of the budget;
- an element that an index chooses is decoded again, and what is read
  there is told as being in the one stream: `_io.pos` counts in the
  copy. Bytes that were made are a copy of nothing;
- `Reason::OutsideAnother` tells a place in the stream where it was
  looked for;
- a rule keeps no number for an element that is always there, by the
  description alone, and lends again the slots of a key: it is what
  `process_repeat_usertype_dynarg_rotate` needed to stay within 32.

**Measured by the worker**: 315 of the 320 specifications of the suite
pass, where 312 did (the three `process_repeat_usertype_dynarg`), and
1 is not judged; 328 of Kaitai's test descriptions have nothing unread,
where 325 had. The gallery and the corpus are read as before. The
lowering of Kaitai's tests takes 12 914 steps, where it took 18 329.
`compare` in eight pairs of runs shows no line slower by more than 4 %,
on a machine shared with others.

Still refused by name: a comparison with a constant and `valid` on
bytes to be decoded, which look before the bytes are;
`_io.pos` and `_io.eof` of an element that an index chooses. Raised: an
instance that an expression names is read even where the expression
would not reach it (`flag == 1 and far.a == 2`): Kaitai reads the file
when `far` is outside it and `flag` is 0, trame does not.

## Point 100. Bits, streams and instances with no position, from one structure to the other (5.2, points 51, 65 and 93)

As built, to confirm; no engine
changed.
- The bits left of a byte stay with the stream, as in Kaitai: a
  structure that shares it starts with them, and leaves its own. The
  rule of a type is written once for each count of bits taken where it
  starts. This replaces what point 51 says of where trame differs.
- An instance with neither `pos` nor `io` is read where Kaitai reads it
  in more cases: several that one field asks for, in the order in which
  its expressions do; beside part of a byte that it passes; in a
  structure that is the last thing read of the stream it shares.
- `_parent._io.pos` and `_root._io.eof`, asked by a structure that reads
  from the same stream, say where it is then: they said where it was
  when the structure began. `xs[i]._io.pos` is told.
- A choice with a size and no case for the value is all the bytes
  counted, its terminator and its padding too; with a terminator and no
  size it reads nothing.
- A string is never a constant that its encoding cannot write, where the
  description was refused.

Chosen by the worker, to confirm: an element that is not there is no
match, whichever stream it reads from; `_parent._io.pos` in a type read
in the same stream under a `parent` key is refused.

**Still refused, by name**: `repeat-until` over structures that may take
less than a byte; an element read again that shares a byte with the one
before; `_io.pos` once an instance has moved the stream; an instance
with no position that starts with bits after part of a byte, that a
field which may not ask asks for, or of a structure that is repeated or
has others after it; the stream of one type of a choice with no bytes of
its own; where a stream above stands, in a type that is read both in
that stream and in bytes of its own; an order against a constant that
the encoding cannot write.

**Left, a wrong value**: a computed instance `_io.pos` of a structure
with no size, first asked for by a field of another structure once more
was read, is in a plan where its structure ended, and in Kaitai where
the stream is. The data says that it is not known.

**Measured by the worker**, for this point and the two before: all 1405
asserts of the suite hold, where 1402 did, and 316 specifications pass,
where 315 did; the report on the corpus is the same.

## Point 108. A position past the end of its stream (5.2, points 36 and 48)

Kaitai goes there without a word, and what reads no byte is read:
bytes of size 0 or to the end of the stream, an array of no element,
a structure that has only computed instances. trame left such an
instance out, as if it were not there. An `Op::At` whose position is
past its end now reads as at its end, where nothing is left, in both
engines. A position before the start of the stream still is no place.

An instance that asks for one byte there is left out as before, and
the reason is the same: its position is not in its stream.

Readings to confirm:
- it is what the runtimes in Python, JavaScript, Ruby and C# do, and
  the one in Java over a file; over bytes in memory, that one
  refuses the position;
- `_io.pos` asked there is refused by name, as everywhere where it
  depends on when it is asked. Where it can be told, in a stream of
  its own, it is that of the end, and in Kaitai too: the structure
  then has a stream of no byte.

## A value that says where the stream stands

As built in `lower/reached.rs`, to confirm. An instance that depends on
`_io.pos` is worked out once, where it is first asked for, as Kaitai does:
- one that may be no match (an element, a cast, a number past 64 bits) is worked
  out where it is reached and not before the field, so that it fails only if it
  is asked for;
- of a list or of a choice, all that says where a stream stands is kept the first
  time that any part of it is asked for;
- one whose `if` said no is asked for again the next time. When the data cannot
  tell which time that was, it says that the value is not known.
