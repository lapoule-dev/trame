# Numbers

Where a plan and Kaitai differ, divisions, floats, eight bytes without a sign.

## Point 22. Where a plan and Kaitai differ

A number is kept as 64 bits
(what they do not hold with a sign is worked out in full: point 87);
every round of a repetition takes at least one byte (no longer of
one with a count: point 48); a division is by
a constant power of two; a computed instance is a number whatever its
`if` says; a field that was not read, under a condition that did not
hold, is 0 where it is named, where Kaitai stops. To settle for each:
the engine changes, or a description that depends on it is refused.

## Point 30. Divisions

Readings to confirm. A plan divides as the evaluator of
expressions does: the quotient rounded down, the remainder of the sign
of the divisor; the user guide of Kaitai states the second and not
the first. A number of a plan never fails: by zero it is 0, and the
lowest number by -1 wraps. The lowering puts a check before each
division whose divisor may be zero, so that a file on which Kaitai
would stop with an error does not match. Where Kaitai leaves a side
alone (`?:`, `and`, `or`, an instance whose `if` does not hold, the
later values of `any-of`), the plan works it out and drops it, and
nothing fails there. A divisor that may be zero, in a value given
back by a structure or handed to one from above, is refused: Kaitai
works such a value out only if it is used.

## Point 79. Floats in a plan (5.8, points 22 and 30)

As built, to confirm.
A plan has no type for a float: a number may hold the 64 bits of a
float of eight bytes. Eleven operations read their numbers so: the
four of arithmetic, four comparisons (`>` and `>=` are `<` and `<=`
turned round), and three that change one number into another, an
integer to a float, a float of four bytes to one of eight, a float to
an integer. `NumOp::apply` stays the one definition; compiled code
uses the instructions of the machine and gives the same bits, checked
by property tests.

To confirm:
- what is not a number has one writing after an operation,
  `7ff8000000000000`, in both engines: machines do not agree on one;
- no operation fails: a division by zero is an infinity, and the
  integer of a float that 64 bits do not hold is the nearest one;
- the versions of the store do not change: the key and the code of a
  unit without floats are what they were.

## Point 80. Floats as values (5.2, points 22 and 79)

As built in
`lower/floats.rs`, to confirm. Lowered: a float written out, a field,
a parameter or an element of an array that is one, `+ - * /`, the
comparisons with floats and with integers, `to_i`, a choice between
two numbers, a float handed to a structure or given back by one.
Nothing in a slot says that it holds a float: the lowering tells it
from the description, and lets a float through only where what takes
it knows that it is one.

**Refused by name**: a float where an integer is wanted (a size, a
count, a place, a condition); an integer handed to a parameter that
is a float, and the other way; the remainder of a float (since then,
point 90); a float in
an operation on bits or on conditions; a cast of a float; any method
of a float but `to_i`; `_` for a float that has no name; the least
and the greatest of floats.

To confirm:
- an integer that meets a float becomes the nearest float;
- `to_i` cuts toward zero, and a float that no integer of 64 bits
  holds, or that is no number, is no match where it is looked for;
- a division by zero is an infinity, not an error.

Raised, not changed: the walks that tell what an expression is are
not counted in the work of a lowering (point 74). Their length is
bounded by the depth of an expression, and they are only done for a
description that has floats.

## Point 87. Numbers of eight bytes without a sign (5.8, points 22, 42 and 81)

A `u8` or a `b64` of 2^63 and more was a negative number
wherever an expression looked at it as a whole: `a > 5` did not hold,
`a / 2`, `a % 10` and `a.to_s` were wrong, and `valid` and
`switch-on` took one number for another.

A plan still keeps 64 bits and says nothing of their sign. The
lowering tells from the description the least and the greatest number
that an expression may be. Where both sides are held with a sign it
writes what it always wrote; where both are held without one, one of
seven operations that read 64 bits so; otherwise it works them out in
128 bits. The plan of a description without such a number is what it
was: of 533 descriptions of the two repositories, 9 changed.

Readings, to confirm:
- numbers of any two types compare as the numbers that are written: a
  `u8` of 2^64 - 1 is not equal to an `s8` of -1;
- so is every number that 64 bits do not hold, whatever it is worked
  out from: the product of two `u4` past 2^63 is that number in a
  condition, as in the data. What a stream has is taken to be no more
  than 2^56 bytes, so that a sum of places asks for nothing more;
- a shift is by as much as the description says: by 64 and more to the
  right it leaves the sign alone, to the left none of 64 bits, which is
  no match where it is looked at; by less than zero it is no match;
- past 64 bits a number is compared as what it is; it is no match
  where it is divided or made a float, or past 128 bits;
- `.as<u8>` and `.as<s8>` keep the 64 low bits and read them without
  a sign or with one, in a plan and in the data: -1 as `u8` is
  2^64 - 1;
- a parameter that is a `u8` holds no negative number, and any other,
  or one with no type, no number of 2^63 and more: no match;
- a field that is `u8` or `s8` by a value of the file keeps which it
  was. An array of both does not, and is refused by name where that
  matters;
- a value of an enum has the name of the number that the field reads:
  2^64 - 1 and -1 are two names;
- a function of `process` is handed the 64 bits as they are, as an
  `i64`: `as u64` gives a key of eight bytes back.

Refused where it was accepted: an instance that depends on `_io.pos`
and has to check 128 bits (`a * a / 3 - _io.pos`), and an expression
that needs more than the 32 values a rule keeps. No description of
the two repositories is among them.

Left:
- `to_i` of a string of the file that writes 2^63 or more is no match
  where it is asked for (point 75), and the data has the number;
- a float between 2^63 and 2^64 is no integer (`to_i`);
- a size, a count, a place, an index and the bounds of a substring that
  are past 2^64 are what is left of them: `size: n + 4` reads 3 bytes
  where `n` is 2^64 - 1, and Kaitai fails. To check them takes more than
  the 32 values that a type keeps in `archive/rpm.ksy`, which would then
  be refused: these come first;
- an integer beside a float is compared as the nearest float, in a plan
  and in the data: 2^53 + 1 is equal to 2^53 as a float. It is not in the
  reader that Kaitai writes in Python.

## Point 90. The remainder of a float (5.2, points 22 and 79)

As built, to
confirm. `NumOp::FRem` has one definition, `plan::float_remainder`,
for both engines and for the data; compiled code calls it, since
Cranelift has no instruction for it. The user guide says it of
integers (`-5 % 3` is 1) and leaves a divisor below zero undefined;
the compiler of Kaitai hands `%` on floats to each language, and they
do not agree: Python and Ruby round down, Java and JavaScript cut
toward zero, C++ has none. Chosen: rounded down, 0 or of the sign of
the divisor, as for integers. By zero or of an infinity it is not a
number, and no error.
