# Units, tiers and the cache

What is compiled apart, when, kept where, and exchanged how.

## Point 9. Exchange (5.8)

The plan is the unit that is portable and checked: it
is what a machine verifies on arrival, and its content hash is the key of
the shared cache. CLIF and machine code are values of that cache, valid
for one version of Cranelift and, for machine code, one kind of
processor; both are part of the key.

## Point 13. Who may write to the shared cache (5.8)

A plan is checked before it
runs; code generated elsewhere is not, and it runs with the rights of
the process. Either only trusted machines write to the cache, or a
machine compiles again what it receives and compares. On disk, as
built, the directory is trusted as the program is (point 37).

## Point 14. CLIF between versions (5.8)

Cranelift states no compatibility of
its text format from one version to the next. Machines of one run must
use the same version, or fall back to the plan. The same holds for
what generated code reads besides its arguments: it grows only at its
end, so code made before finds everything where it was, but code made
after must not be run by a version that came before.

As built, to confirm: Cranelift verifies code that comes as text before it
compiles it, always. What a process generates itself from a plan that was
checked is verified in tests, and not in a release build: that took two
fifths of the time of compiling.

## Point 18. Tier rule (5.8)

Reading to confirm: a structure is compiled when
the bytes it is expected to run on, times the time saved per byte,
exceed the cost of compiling, estimated from its size. As implemented,
it is compiled once the time its runs in the reference executor are
expected to have taken, plus the time the bytes that are announced
would take there, reaches the time compiling its units that are not
compiled yet is expected to take; unannounced, that is within twice
the better choice. The times are computed from counts. The tier is part
of no cache key and of no result.

The constants were set again on 2026-12-25, over 289 files of the corpus
and 194 plans, 191 of the gallery and three of texts. Those before came
from seven small files, and expected of the reference executor six tenths
of the time it takes: a plan was compiled too late. With `cargo bench -p
trame-bench --bench tiers -- <store> <descriptions>`, run twice on 4 cores
that others were using, the time expected over the time measured, half of
them below and half above, is 0.89 and 1.10 for a run of the reference
executor, 0.84 and 0.98 for compiling a plan on one thread.

Raised while measuring the checking command: a plan that has not run
yet has no pace to go on, so its first input is read by the reference
executor however large it is. To refine: a first pace worked out from
the size of the plan.

As built, to confirm: the units of a plan can be compiled on several
threads (`Units::side_by_side`), the longest first. A parser of a
description uses as many as there are cores, whatever `--jobs` says, which
is about files; what works on many plans at once has one thread for each.
The rule above still counts the time of all the units, as if one thread
compiled them.

## Point 19. What a unit is (5.8)

Reading to confirm: a unit is a named piece,
that is a type, a layer or a composite; the nodes inside it are
compiled in line. As implemented, it is a rule of a plan, and its key
is the hash of its own body: two rules that differ only by what they
call and record are one unit. This key is not the content hash of a
node (5.3), which also covers what the node holds. A call between
units goes through a record; a small unit used in a hot loop may later
be copied into its caller, as a further tier.

## Point 20. Freeing compiled units (5.8)

Search creates units without end, and
machine code is not freed unit by unit. Units need generations, or a
limit and an eviction rule. Nothing is removed from the store on disk
either (point 37).

## Point 37. Compiled units on disk (5.8, step 6 of 11.1)

As built, to
confirm. A store is a directory with one file for each unit: its
machine code and its tables, under a name that is the hash of the key
of the unit and of all that made the code (the version of Cranelift,
the kind of machine and what its processor can do, the settings of
the compiler, the version of what generated code reads, the version
of the generated code), with a hash of the content. An entry that is
damaged or made otherwise is left aside and its unit compiled again.
Machine code is kept, not CLIF: it is what a process on the same kind
of machine needs, and it has nothing to resolve since a unit names
nothing outside itself. Cranelift's own cache of compilations was
left aside: its key needs the function built first, it has no hash of
the content, and it brings fourteen crates. Readings: the version of
the generated code is a number raised by hand, and a test that states
the hash of the code of known and drawn plans says when; a unit in
the store counts for 20 µs in the rule of tiers, so it is not "used
at once" as 5.8 says but after a few small files; opening a store is
a safe function although it runs code read from disk, as learning a
unit from its text already is; what is learnt from a text is neither
read from the store nor written to it; a write that fails does not
fail the compilation; nothing waits for the disk, so an entry cut
short by a loss of power is damage.

For the maintainer: where the directory is by default, and whether
the commands use it without being asked. As built no command does.
And point 13 as it stands on disk: whoever can write to the directory
runs code in the process.

Still to do in step 6: the cache over the network, removing entries
(point 20), the rule of tiers on a first input (point 18), the object
file if kept (point 16).
