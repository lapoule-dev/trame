# The check of a model

What cannot mean anything, and the bound on the work of finding it.

## Point 43. What cannot mean anything in the enrichments (5.2, 8.0, point 40)

As built, to confirm. `model::check` lists, from the structure
alone, every enrichment that cannot mean anything, with its type,
its place and what is wrong; a library with none is one an engine
may be asked to read and a search may propose. Readings:
- what nests deeper than the stored form keeps is a fault, and then
  the only kind listed for the library: what lies under it shows
  once it is cut;
- a field that a relation measures is named as `a`, `a[i]`, `a.b`
  through one type or one composite, after `_parent` any number of
  times, or after `_root`. A cast, what a switch or a text holds,
  and a type read with `parent` set are not followed, which is a
  fault of its own. The id of an alternative is no field of the
  type;
- with `_parent`, every type that reads this one must have the
  field. Set aside: one of them;
- a region whose ends are named from two bases is a fault even when
  both name one field: it can be written from one base. The order of
  two elements picked by values of the file is not judged;
- a whole number is a number that is no float, a bit field, even of
  one bit, or a switch whose cases all are. A number written as text, as the
  octal sizes of tar are, is not one: it cannot carry a relation
  yet;
- an alternative is never reached after one that always reads,
  followed through types, after the same alternative, or when its
  fixed bytes start with those of an earlier one. Classes of bytes
  that overlap are not judged;
- a repetition to the end of the stream, or as many as read, of what
  never moves forward is a fault. With the depth, it is the one rule
  that touches plain Kaitai;
- what each codec can be told is one table: padding, line width and
  line end for base64; line width, line end and case for hex;
  effort 0 to 9, memory 1 to 9, strategy 0 to 4 and a window of 9 to
  15 bits for deflate, gzip and zlib, 8 for zlib alone; effort to 12
  for LZ4; effort -131072 to 22 and a window of 10 to 31 bits for
  Zstandard; none for JSON and YAML. The bounds of zlib were tried
  against zlib; those of LZ4 and Zstandard are from their
  documentation as remembered;
- under a syntax a field holds a type, a composite, or a switch of
  these, with no sequence and no instance but through `io`: bytes or
  an opaque region there are faults, and an empty type says "JSON,
  nothing known inside". A layer over a tree is a fault;
- a composite may not take `_parent`, a byte order or an encoding
  from around its use: a number or a string in it with none said is
  a fault, listed at each use.

Left out, each for its reason: something measured and not used, or a
value that uses nothing measured, which means something and is for
the judge to price; checksums that depend on each other in a circle
(the order of relations is step 5); the kind of a value, which needs
expressions that know their type; `_io["key"]` where the stream is
no tree; names of types that name nothing, which `model::deps` lists.

Raised. `Library::define` does not keep a composite equal to a
description already there: when the first description is a
placeholder replaced later, as `model::known` writes its structures,
a composite equal to the placeholder is lost and its use names
nothing. No known structure is affected; defining should not depend
on what stands first.

## Point 61. Rules of the check of the model that tests now hold (points 40 and 43)

The mutation run over the check of the model left nine
breaks: seven that no test caught and two that ran out of time.
Made again by hand where the code now stands: three fail a new
test; four change nothing that can be seen, each with the reason
and a probe over 600 000 libraries drawn that never fired; the two
out of time are hangs, a loop that never ends and takes no memory,
and one new test fails under both. Readings that follow from what
was built and are now stated by a test, to confirm:
- `a[i][j]` is not followed, for an offset, a count and either end
  of a region;
- an index that needs nothing of the file is worked out before two
  elements are ordered: the same element written in two ways
  (`a[1]`, `a[2 - 1]`) is a region with no fault;
- after `_root` or `_parent`, `_io` is a name of the language and
  is not looked up as a field;
- what is known of two types that read each other (always reads,
  never moves) does not depend on the order they are written in.

Found on the way, and not changed then; point 67 answers the
first and the third, point 68 the second:
- **the check takes cubic time on a ring of types written against
  their order**: one type is learnt at each pass. 400 types take
  0.7 s and 1 600 take 47 s, where the same ring written with the
  order takes 0.1 s (one run each, a test build, a loaded
  machine). It ends, and nothing bounds it: a library is
  untrusted input, so the number of passes or of types wants a
  bound that is an error;
- `_root._parent.data` in the value of a relation has no fault,
  where `_parent.data` in the first type is refused for having no
  parent: the name after `_root._parent` is never looked up;
- the tests of the check, of the known structures and of text and
  composites that go through `Reads::of` have no limit of their
  own: they end because that loop ends.

## Point 67. The check of the model has a bound on its work (points 40, 43 and 61)

As built in `model/check.rs`, to confirm. It answers
the first and the third of the things point 61 found.

**The work.** What is known of the types without a file, that one
always reads or never moves forward, was found by going over the
types that read each other until nothing changed. Each rule now
gives a formula over what is asked of other types, all of them or
any of them, and one loop finds the least that holds: what is
found to hold is told once to what waits for it. Chosen by the
worker over a list of types to look at again, which stays cubic
when one type reads every type of a ring.

**The bound.** A step takes one thing found to hold, and each is
found once: there are no more steps than the sequences hold parts,
two for each type and one for each choice or switch in it. The
loop takes that many at most. `faults_bounded(tree, steps)` lets a
caller allow fewer, as `plan::run_bounded` does for a run; where
they are not enough the library has one fault, `TooManySteps`, on
a type that was being looked at, and no other is listed, as
`TooDeep` stops the check. `faults` allows any number: with it the
fault is reached only if the code is wrong. Tested: every
allowance under the least gives that one fault and nothing else;
the least is the same in four orders and grows by the same number
for each hundred types; a ring of 4 000 types written against its
order, and a type that reads every type of such a ring, are each
checked within 60 s, a limit the test holds itself.

Measured by the worker, one run each, a test build, a busy
machine, with a harness kept out of the repository: the ring of
1 600 written against its order, 34.3 s before and 80 ms after;
that of 4 000, 703 s and 0.46 s; a type that reads every type of a
ring of 1 600, 60.6 s and 150 ms. What reproduces it here is the
test of 4 000 types: `cargo test -p trame-core --test models check_bound::
in_time`.

**The tests with no limit of their own.** With each of two changes
that keep the new loop supplied without end, every test program
ended, by the fault or by a wrong answer, and none by time. No
test that existed was changed.

**The same answers.** While the work was done, the check as it was
ran beside the new one and the two lists of faults were compared:
the same on the 533 descriptions of the two repositories, on every
library the tests of the workspace build, and on 842 000 libraries
drawn. That probe is not committed. The four measures of the
reports are the same bytes before and after.

Raised, not changed:
- `Tree::find_type` looks a name up among the types beside it one
  by one, so with n types beside each other the check still grows
  as the square, and `Deps::of` and the lowering pay it too: it
  wants an index in `model/tree.rs` (point 72 gives it one;
  the lowering has a lookup of its own, not changed);
- the lowering of text asks `faults` for `NeverMoves` alone: if
  the check gave up it would see none;
- `Library::define` with a placeholder first (point 43) was met
  again in the libraries drawn.

## Point 68. `_root._parent` is looked up (points 43 and 61)

As built in
`model/check.rs`, to confirm. It answers the second of the things
point 61 found: the name after `_root._parent` was never looked
up, and what is measured through it was refused whatever it was.

`_root._parent` is `_parent` as the first type of the description
has it, one type more outwards for each `_parent` after it, in
every place a name is looked up: what is measured, the value of a
relation, an element picked, what a layer is told, what a
composite takes. It is `NoParent` when that first type is the
first of the library or nothing reads it, `NotFollowed` when a use
sets the parent, and `NoField` when a type around has no such
field: every type that reads the first type is looked at.

Kaitai's guide leaves its sections on `_root` and `_parent` to be
written, and no description of the two repositories writes
`_root._parent`. Chosen, to confirm:
- for the first type of another description that a type reads, it
  is followed to that reader, which goes further than the first
  type of the library that point 61 named;
- in a composite it counts from the first type of the description
  of the type that writes it, and only when that first type is
  read under the composite. Elsewhere it takes nothing, as
  `_root.x` does;
- `_parent._root` is left as it was: it does not check that there
  is a parent, and takes the first type of the description of the
  type that writes it, not of the parent's.

No description is affected: a `.ksy` carries no relation, layer or
composite. The check before and after this change gave the same
faults on 130 000 libraries drawn and on every test that existed,
by a probe that is not committed, and the measures of the reports
are the same bytes.

## Point 72. A type is found among those beside it by halving (points 61 and 67)

As built in `model/tree.rs` and `model/check.rs`, to
confirm. It answers the first thing point 67 raised.

**The lookup.** `Tree::find_type` compared the name it was given
with each type nested in a type, one by one, and made the list of
the imports again at each call. The tree now keeps, for each
type, the types nested in it sorted by name, and for each
description the first types of those it imports, sorted the same
way: a name is found by halving. The rules are those the lookup
had, each held by a test against the lookup as it was, which is
kept in the test file: from a type outwards, the nearest wins;
the first type of a description is known by its own name in all
of the description, after the types nested in it; then come the
imports of the description the name is written in, and only
those; the further names of a path go inwards only; a type hides
those of its name further out, and what they hold with them.

Chosen by the worker, to confirm:
- of two types of one name beside each other, the first written
  is found and the second cannot be named; of two descriptions
  imported under one name, the first imported. It is what the
  lookup did, and a stable sort keeps it. Whether a description
  can hold two such types at all was not looked into;
- sorted lists and halving, not a hash map: the count of
  comparisons is then exact, and the same at every run;
- the work is counted, not timed. `Tree::new_counted` and
  `Tree::find_type_counted` give the comparisons made: they are
  public, two more names on the surface of the model, so that a
  test from outside the crate sees them;
- the lists are made for every type when the tree is made,
  whether a name is looked up or not.

**The bound.** Among k types beside each other, a lookup compares
two names more, at most, than k has bits: tested for k up to
100 000, and for up to 20 000 imports. Sorting k names compares
no more than 2 k times the bits of k. A lookup still grows with
how deep the type is nested, which the stored form bounds at 64,
and with the length of the path.

**What a composite reads as a tree.** For each use of a
composite, the check went over every field of the description of
that composite to see whether a type parameter is read as the
tree of a syntax. It now looks at the fields of every description
once, when it starts.

**Measured** by the worker, a release build, a busy machine, one
run each, by measures that are in the test file and are not run
with the tests (`cargo test --release -p trame-core --test
tree_index -- --ignored --nocapture times_`); "before" is the
same measure with the two files as they were. With 25 600 types
beside each other, each reading the last: what the types depend
on, 6 384 ms before and 17 after; their hashes, 6 466 and 36; the
check, 35 572 and 76. The check of 102 400 uses of a composite:
23 154 ms and 535. Making the tree of those 25 600 types takes
3.5 to 4.7 ms where it took 1.1 to 1.6. Two tests hold a time
themselves, 60 s: 60 000 types beside each other, and 120 000
uses of a composite; the worker saw each fail on the code as it
was.

**The same answers.** While the work was done, the lookup as it
was ran beside the new one, and the two answers were compared:
the same on the 533 descriptions of the two repositories (14 945
lookups), on every library the tests of the workspace build
(3 814 671), and on 200 000 libraries drawn (194 691 618). That
probe is not committed; a test draws 1 000 libraries and holds
the tree to the lookup as it was. The measures of the reports
are the same bytes before and after.

Raised, not changed:
- the lowering has a lookup of its own (`lower/names.rs`), still
  one by one: lowering 25 600 types that each read the last takes
  about a minute, before and after. The few lookups counted on
  the 533 descriptions are for that reason;
- the check compares the alternatives of a choice two by two
  (`reads_first`): one choice of 12 800 alternatives that are
  types takes 39 s to check. A measure is committed, no change;
- the hash of a ring of types writes the whole ring once for
  each of its members: 24 s for a ring of 25 600;
- `Tree::find_enum` goes over the enums of a type one by one, and
  the check over the fields of a type to find one by its name:
  3.3 s for 25 600 enums in one type, 9.9 s for 25 600 fields
  that each name the last.
