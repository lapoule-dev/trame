# Runs and their bounds

The work of a run and of the lowering, the limits of a plan, where a run stopped.

## Point 41. Where a run stopped, and why (5.4, 9, point 35)

As built, to
confirm. For an input that does not match, the reference engine
gives the furthest position it reached and what could not go on
there (`plan::run_explained`): the fields being read, outermost
first, an element of a repeated field by its number; the field last
read before; and the reason, one of: the bytes are not a constant,
a byte is not of a class, the end comes too soon, more rounds asked
than bytes left, a negative length, a check that does not hold, no
case for a number, a repetition that does not move, a position
outside the input, bytes left where a view should end, something
found that must not be there. It is the plain run, watched: the two
share their code and give the same answer. Readings:
- failures that were caught count, as in a parser that tries its
  alternatives in order: of all those met, the ones at the furthest
  position are told, each once, 8 at most;
- what fails under a negation is how it matches and does not count;
  that its body matched does. What fails while reading ahead counts,
  at its position;
- a position read elsewhere says nothing of how far the run went:
  when what is read at a position matches, what failed in it is
  forgotten; when it does not, what failed in it is kept before
  anything met elsewhere, however far that was;
- a repetition that stops because its element read nothing is noted
  even when the run goes on: it is often why what follows fails;
- a position outside the input names the first field that would
  have been read there, since a plan holds no name for an instance;
- the last field read is the field that holds no other and ends
  furthest without passing the end reached; a field read at a
  position beyond that end does not count;
- the bytes given to a field are those covered by at least one
  field that holds no other, each counted once, wherever it was
  read. A structure in which nothing is read counts as such a
  field.

`trame check` prints the place and the reason on standard error for
a file that does not match, and names the last field read for one
read in part; what it prints on standard output and its exit codes
do not change. The compiled engine says nothing more than before:
the reference engine is run again when the answer is no. Where the
lowering writes a check before an operation (a position that must
not be negative), the reason is only that a check does not hold.
The plain run did the same number of instructions before and after
on JSON (60 027 637 then 59 994 111, counted with callgrind on one
run of the plan of JSON) and was timed 5 % slower on that input, 3 %
at most on the others, on a loaded machine: the gap is not
explained. The deepest plan needs 1 280 KiB of stack in a debug
build, where it needed 1 216 at most.

## Point 48. The work of a run (5.8, points 36 and 38)

As built, to confirm:
- a run counts steps: a rule entered, the first included; a round of
  a repetition begun, the one that ends a repetition with no count
  included; and each 16 whole bytes that one run of bytes goes over.
  What was tried and given up stays counted;
- past its bound a run gives up, with an error that is neither a
  match nor a failure. The bound is that of the caller, or 2^18
  steps and 16 for each byte of the input. Of the files of the
  corpus that are read, the one that takes the most for its size
  takes 1.83 steps a byte;
- both engines count the same and give up at the same step: compiled
  code keeps the count in its context. Units stored before do not
  count, and are not taken;
- a round of a repetition with a count may read nothing. A count
  larger than the bytes left still fails at once where an element
  takes a byte at least, which is worked out from the whole plan
  before the run; a negative count fails, and a description gives
  none (point 107). A repetition with no count keeps the rule: each
  of its rounds moves.

What it costs, by the bench `compare` of `trame-jit` on a busy
machine, where a few percent are not a result: some 10 ns for a run,
about a tenth on base64 and on a large JPEG in compiled code,
nothing found in the reference engine. To measure again on a quiet
machine. The constants of the tiers (5.8) were not fitted again.

Raised:
- a sound file can give up. Reading again the elements before one
  (point 38) costs the square of their number: 400 elements take
  161 601 steps for 1 603 bytes, under the 2^18 that every run has,
  and some 540 would not pass. The way out is a lowering that does
  not read again, not a larger bound;
- a file that states more elements than it can hold, of a kind that
  reads nothing, gives up where it did not match before: one file of
  the corpus, a list of 1 696 165 225 elements of a type the
  description has no case for. `trame check` then answers in
  under a tenth of a second with compiled code and in half a second
  with the reference engine;
- the bound grows with the input, and so does what a run that
  explodes holds before it gives up: on 10 MB, 160 million steps,
  and the fields kept until then were not measured;
- what a search asks of a run is less than what a file read once
  may take: the caller's bound is there for it, and its value is to
  be chosen with the search.

## Point 70. The limits of a plan (5.8, points 56 and 66)

As built, to
confirm. A rule kept 16 numbers and nested 32 deep, and those two
limits kept more instances of the gallery unread than any
construct of the grammar (point 66).

**What a plan may say.** A rule keeps 256 numbers at most,
parameters included, and gives as many back (`MAX_SLOTS`); its
operations and its numbers nest 256 deep (`MAX_NESTING`). The
check of a plan refuses one more of each, by name. Readings:
- both engines give a rule the slots it says and no more. The
  reference engine keeps 16 on its stack (`LEVEL_SLOTS`) and is
  compiled twice, for a frame of that size and for one of any
  size, which a rule with more gets outside the stack. Compiled
  code had one variable for each slot already;
- **what keeps a run within its stack is its depth, and a rule
  now weighs in it**: one level for each 16 slots past the first
  16, and one for each level its numbers stand past 32
  (`SHALLOW`). A call is refused, as before, when the rule it
  calls would pass 1 024 levels at its deepest, in both engines
  at the same depth. A plan whose rules keep 16 numbers and nest
  32 deep at most goes as deep as it went;
- what a rule gives back stands last in the context of compiled
  code and is not written before a run. No `unsafe` block is
  added: the one that runs compiled code says why nothing reads
  there what was not written. Both versions of the store are
  raised, so code kept on disk before is left aside;
- each bound is an error and not a crash, by a test, and the
  deepest things a plan may ask for run in a thread of 2 MiB, by
  tests in a debug build: the deepest calls of the widest rule,
  the deepest numbers under the deepest calls, the deepest rule
  gone through by the check and compiled, and the deepest
  recursion of compiled code whatever a rule keeps.

**What the lowering writes.** Rules of 32 numbers at most
(`lower::MAX_KEPT`): a bound of its own, chosen by the integrator
on a measure. An instance that is left out for the numbers it
needs is worked on until the bound is met, and that work grows
fast with the bound: with the lowering at 256 the gallery took
378 s to lower, `elf` alone 277 s; with 64, 2.0 s; each measured
once. With 32 it takes 0.53 to 0.76 s over five runs, where it
took 0.40 to 0.43 s over three before, the machine doing other
work each time. As many descriptions are lowered with 32 as with
256, and as many leave nothing unread.

**Measured** (reports of the gallery and of the corpus): 183 of
the 194 descriptions of the gallery are lowered, where 181 were,
`rpm` and `gguf`; 175 leave nothing unread, where 169 did; 8
leave 13 instances unread, where 12 left 20. Of the corpus, 273
files are read by both engines, where 268 were, and they agree
on all; 136 give every byte to a field, where 132 did, and 60.4 %
of the bytes counted are given, where 56.9 % were. No line moves
the wrong way. The descriptions of Kaitai's tests and the
specifications of its suite give the outputs they gave.

The worker measured the need with the bounds lifted, before
point 66 was below: 18 numbers in the widest rule of the gallery
(`rpm`, `dex`) and 40 levels (`mach_o`, a number of variable
length); 8 numbers and 15 levels in the suite. With point 66
below, 5 instances of `elf` need more than 256.

The cost in the reference engine, measured by the worker with
cachegrind on a release build: a call that hands nothing takes
219 instructions where it took 256, one that hands two numbers
and takes two back 630 where it took 612.

Raised:
- **the lowering has no bound on its work**, and three things
  show it: the 378 s above, which only a bound on numbers kept
  holds back; a computed instance written out at each use (point
  66); and **a conditional, whose else side is written twice**
  (`lower/numbers.rs`), so that a chain of n conditions, each in
  the else side of the one before, is written as 2 to the n. Such
  a chain was refused from ten conditions, the worker reports,
  for a plan nested more than 32 deep and after the work was
  done; it is now lowered. Measured with `trame check`, built for release, on the
  worker's descriptions of one field whose size is such a chain:
  0.12 s for 14 conditions, 1.5 s for 18, each once. The worker
  reports that 30 conditions end the command for lack of memory,
  and did before this change. A search writes such things, and a
  search has a limit (CLAUDE.md): the lowering needs a bound
  that is an error, or to keep what it wrote. Point 74 is that
  change;
- one break made by hand is caught by no test: in the lowering of
  an element of an array, the bound that stops writing once a
  rule keeps too much, moved by one. It is a way out taken
  early, and no answer depends on it;
- the bound of the lowering names a number, 32, that no need
  sets: `rpm` and `dex` need 18, and `elf` more than 256. It
  goes up, or away, once the lowering has a bound on its work.
  It has one, and 32 stays, on a measure (point 74).

## Point 74. The lowering has a bound on its work (5.2, 13, points 66 and 70)

As built in `lower/work.rs` and `lower/once.rs`, to
confirm. Point 70 raised that it had none.

**The bound.** The work is counted in steps, as it is done: one
for each rule that is written, for each field of it, for each
instance read at a position and for each expression written as a
number; one more for each number that this number is made of and
that no expression inside it was counted for; and one for each
value handed to a rule and for each value it is compared with,
where it is handed and where it is asked for. What is written
once counts once, and what is written out at each place that
names it counts at each. A lowering takes 4 194 304 steps at
most, all its tries together (`lower::MAX_WORK`), and one try an
eighth of that (`lower::MAX_TRY`). The numbers that a plan
records for the data (point 116) are written once the tries are
over, in two more at most, which are not counted. A try that
would pass a bound is given up as one that meets a construct
no plan can say: the instances it added are left unread, or
tried again by halves,
and the bound is named (`work/more than 524288 steps in one
try`, `work/more than 4194304 steps in all`). Each is an error by
a test, which ends on its own: a chain of values refused by
name, an instance left unread for it, twelve such instances that
end on the bound of the lowering. `lower::lower_counted` gives
the steps a lowering took.

**Written once.** Two of the three shapes of point 70 no longer
grow as a power:
- a conditional was `other + (then - other) * cond`, which says
  its else side twice. Where the condition is made of fewer
  numbers than the else side it is written
  `other * (1 - cond) + then * cond`: the same number modulo
  2^64, with the condition said twice instead. A chain of n
  conditions, each the else side of the one before, is written
  as n and no longer as 2 to the n. No slot;
- a computed instance made of 256 numbers or more
  (`lower::once::HEAVY`) is worked out once, before the field
  that first names it, and kept in a slot of the rule, where
  that is the same number: where what is put before a field
  does run, for a value that reads neither the position nor a
  slot the field fills, that needs nothing run first, and that
  divides by nothing that may be zero. Any other value is
  written out as before, within the bound. One slot each. The
  worker reports, from a print since removed, that no value of
  the gallery or of Kaitai's tests is kept this way: their
  plans are what they were.

The third shape, an instance left out and worked on again, is
what the bound holds.

**The bound of 32 numbers stays** (`lower::MAX_KEPT`, point 70),
on a measure by the worker, built for release, three runs of the
gallery and one of `elf` alone:

| `MAX_KEPT` | Gallery | `elf` alone | Against 32 |
|---|---|---|---|
| 32 | 0.328, 0.332, 0.326 s | 0.158 s | |
| 64 | 0.696, 0.707, 0.705 s | 0.555 s | nothing more is read: `elf` leaves 5 unread, `rpm` 1 |
| 256 | 2.583, 2.532, 2.580 s | 2.363 s | less is read: `elf` leaves 8 unread, for the bound on work |

At 256 the gallery had taken 378 s (point 70). Where the time
went, by the worker: for each value a rule takes, the list of
the values already handed was searched by comparing
expressions, 22 million comparisons for `elf` at 256, and no
step was counted for them. They are counted now. And the
readers of a type, counted again for each value named through
`_root` or `_parent`, are counted once when the lowering starts
(`lower/holders.rs`).

**Measured by the integrator** at the head of the code, built
for release. The seven outputs of the reports are the bytes
that were committed: no description lowered is refused, none
leaves another instance unread, the suite and the corpus give
what they gave. Lowering the gallery takes 0.322, 0.323 and
0.322 s, the machine doing other work. The worker's
descriptions of point 70: a chain of 22 conditions is checked
in 0.002 s, where the worker measured 15.9 s before, and a
chain of 10 values each naming the next in 0.003 s, where 16.2 s.
The steps, with
`cargo test --release -p trame-ksy --test lower work_steps:: -- --ignored --nocapture`:
672 934 for the 194 descriptions of the gallery, of which
363 797 for `elf`, less than a tenth of the bound, 57 714 for
`gguf` and 30 387 for `jpeg`; 16 454 for the 339 of Kaitai's
tests, 5 019 at most. With a print since removed: 362 tries for
the gallery, the heaviest of 36 245 steps, less than a tenth of
the bound of a try; 378 for Kaitai's tests, the heaviest of
1 308.

Chosen by the worker, to confirm:
- the unit, and the two numbers: 4 194 304 steps is about half
  a second of a release build and a few seconds of a debug
  build, where the tests run; a try has an eighth;
- 256 numbers before a computed instance is kept;
- a kept instance is worked out before the field that first
  names it, even where a condition would skip the place that
  names it: hence it is kept only if it divides by nothing that
  may be zero;
- a condition that is neither 0 nor 1 gives one number in both
  ways of writing a conditional, held by a test; the guide and
  the suite say nothing of such a condition.

Breaks by hand that no test catches, the worker reports, for
the mutation run: in `kept_once`, each of the guards on where
the value is placed, on the field being read, on a value in
doubt, on what was put before and on a slot that is busy,
broken alone, since they overlap (in pairs, three are caught);
the guards on a rule read elsewhere and on a slot that lasts,
which nothing the worker could write reaches; and three ways
out taken early, where the answer is the same and only later.

Raised by the worker, not changed:
- other shapes still grow as a power and are held by the bound
  alone: chains of `and` and `or` over divisions that may be by
  zero, the condition of a conditional written once for each
  divisor, the index of a list written out for each item
  (`lower/lists.rs`), and chains of instances that divide, read
  an element or depend on the position, as in `ml/gguf`, which
  are not kept;
- `lower/later.rs::waits` is not counted in steps: it is held
  to 16 instances for each value handed, and ran 756 117 times
  in the run of `elf` at 256;
- the instances that were already kept, those that depend on
  the position, are not looked at for a division as the new
  ones are;
- the parser refuses more than 31 conditions that follow one
  another: the tests count on it.
