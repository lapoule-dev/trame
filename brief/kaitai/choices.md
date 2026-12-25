# Choices of types as values

What a field that chooses its type is worth in an expression, and types that
are handed values of any type.

## A choice of one sort

As built in `lower/choices.rs`, to confirm. What a choice reads is a value of
one sort when its types are: one structure, whole numbers, numbers with a float
among them, strings. It is then compared, handed, checked and asked as that
sort.
- With a float among numbers it is a float of eight bytes, whichever type was
  read. Bits are numbers, but one bit alone is a condition: beside a float, the
  choice has no sort.
- With no case for the value and a size, it is as a field that is not read, 0
  or empty, and no match under `valid`. With no size, nothing is read: a
  round of a repetition adds nothing to its array, which counts the elements
  it takes apart from its rounds (`lower/skipped.rs`). `_index` counts the
  rounds: `a[_index - 1]` may then come later, and is refused by name in a
  value that is asked for later.
- It has a size (`_sizeof`) when all its types have the same one.
- Strings have one encoding: neither a case nor the field of a choice may say
  one.

## A parameter of any type

As built in `lower/any.rs`, to confirm. Kaitai lets nothing be done with a
parameter of type `any` but to cast it and to hand it on. A type that has one is
written once for each list of sorts it is handed, before anything is lowered:
the first list is that of the type itself, and each other has a copy beside it,
named `piece<str>`.
- 64 copies at most, and the library is gone through 128 times at most: past
  either, the construct is refused by name.
- A library with composites is left as it is, since a composite is named by the
  hash of what it is.
