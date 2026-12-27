# The optimiser of plans

What makes a plan cheaper before it runs, and what the search needs of it.

## 5.11 Optimiser of plans

Decision of the maintainer (2026-12-26): a part of trame optimises plans. The
search comes after the judge, and rests on it; a description that comes from
Kaitai says what a file is, not how to read it fast.

All that follows is a proposal, to confirm.

**What is there.** Some of it exists, scattered in the lowering:
`lower/tighten.rs` writes small rules where they are read and turns a choice
into a switch on the next byte, for texts alone; `lower/columns.rs` finds an
array of numbers as one field; `lower/worth.rs` works out in the plan the
computed instances that are made of fields of their own structure. Nothing
does it for a plan as such, whatever made it.

**Where the time goes.** Reading as far as the values takes from 8 ns a value
(`quake_mdl`) to 424 (`quake2_md2`), and 1 590 for an Ethernet frame of 178
bytes (`trame corpus times`, 20 ms for each file, on a machine that others
were using). Of 16 samples of the stack for each of the last two, 11 and 13
are in `Parser::values`, which makes the values of the fields once the plan has
run, for two reasons:

- `quake2_md2`: expressions are gone through as trees, for each field that
  asks;
- the Ethernet frame: what follows from the description alone is worked out
  again for each file, the whole lowering with it (12 samples of the 13).

These are few samples of two formats: to be measured over the corpus before the
first pass. The first thing to optimise is what the plan does not say, and what
is known before a file comes is worked out before it comes.

**Place.** `trame_core::plan::optimise` takes a plan and gives a plan. It stands
between the lowering and the engines, so all that makes plans has it: a
description, a structure of the search, a plan written by hand. Reading and
writing have it alike.

**What holds it.**

- The plan that comes out matches the same files, finds the same fields, gives
  the same values and refuses with the same words. The reference engine runs
  the plan as it was lowered, both engines run the one that comes out, and the
  tests compare, over the corpus, the gallery and plans drawn at random.
- It names no format and asks for none: it sees operations.
- Its work is bounded and counted, as that of the lowering. The same plan gives
  the same plan, on every machine: it is part of the key of the cache.
- Each pass can be left out, so that what it brings is measured alone.

**Passes**, by what they are expected to bring:

1. **All the values in the plan.** What is computed, and which type a choice
   takes, become operations and are compiled. The interpreter of expressions
   stays as the reference.
2. **Nothing that nobody asks for.** A field, an instance or a value that is
   not asked for is not kept, and is not read where its size is known without
   it. This is the fifth construct of point 125, the columns of a Parquet file,
   for any description; a judge that needs lengths alone is served the same.
3. **One check for what follows.** Fields of known sizes that follow one
   another are checked against the end of the view once.
4. **Out of the loop.** What does not change from one element to the next is
   worked out before the first. A list of structures of one size is found
   where it stands, and its numbers taken as columns.
5. **Straight to the one.** A choice becomes a switch on what tells its
   alternatives apart, for bytes as for texts.
6. **Kernels by shape.** Those of point 125: unpacked bits, runs, places in
   another list, sums of differences.

**For the search**, which runs many structures over few bytes:

- **What is refused is refused early.** The cheapest check that refuses the
  most goes first, where the order changes nothing of the answer. A structure
  that is wrong costs a few reads.
- **Two levels.** A candidate has the passes that cost less than they save on
  the bytes it runs on, by the rule of point 18; a known format has them all.
- **A common beginning is run once.** The children of a structure differ from
  it by a few nodes. Those that begin alike are run together up to where they
  part, and a part that did not change, at the same place and with the same
  numbers, is not run again.
- **One form.** Two structures that come out as the same plan are one
  candidate, run once. The judge still weighs each as it was written: what is
  cheap to run is not what is short to say.

**Ergonomics.**

- `trame plan DESCRIPTION [FILE]` prints the plan before and after, and with a
  file what each part cost: steps, bytes, values, and what was not compiled or
  took no kernel, with the reason.
- `trame corpus times` gives the times of all types, before and after a change.
- For the search, no text in between: a structure of the model goes in, a
  program that runs on a batch comes out, and the cost of each is told.

**Order.** Pass 1 first: the same interpreter also slows writing. Then the frame
with what `lower/tighten.rs` and `lower/columns.rs` do, moved and made general;
then passes 2 and 6, which Parquet needs; then the rest, each on a measure.
What is for the search alone is built before it, and after the judge is
designed: the judge says what it asks of a run.
