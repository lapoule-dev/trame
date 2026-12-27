# The judge

Gates, cost in bits, relations, held-out records, null inputs; designed with the maintainer.

## 6. The judge

Decision of the maintainer (2026-12-24): the judge is the most important
part of the project. Its design is worked out with the maintainer before
any of it is started. What this section says is what that work starts from,
and not a specification to implement. The questions and the proposals are in
[`design/judge.md`](../design/judge.md) (point 110).

One implementation, used by every search. Search code never computes its own
score. The judge is **frozen before any search work starts** (end of M2) and
changes afterwards only through a recorded decision and a re-run of the oracle
test.

Decision of the maintainer (2026-12-26): a stage of research comes before
this design. Theorems that exist are read again for our case and checked by
experiment, then hypotheses are validated or refuted, each time with formats
that exist and the language of descriptions as it is; metrics from statistics
and machine learning start there. Its programme is in
[`research/README.md`](../research/README.md).

Decision of the maintainer (2026-12-26): the judge gives four answers, kept
apart and never made one number: the gates (yes or no), the cost (an order
between the structures that pass), the acceptance (whether what comes first is
supported enough to be claimed) and the confidence (how sure each field is).
A search sees the gates and the cost, and neither of the others.

Decision of the maintainer (2026-12-26): rather than a judge, a scorer is
needed, and a scorer with several criteria. It goes with two others of the
same day: a search gives candidates and not one candidate (section 8), and
what is shown of them shows only what is possible (section 8.0).

Readings, to confirm:

- A scorer gives each candidate that is possible its scores and names no
  winner. A candidate that is not possible has no score: it is never
  proposed (section 8.0).
- Several criteria are the answers kept apart of the decision above, and
  they are never made one number. Which criteria, and what a search sees of
  them, is not decided: a proposal is in
  [`research/README.md`](../research/README.md).
- The sections written before keep the word "judge" until the maintainer
  says to rename them.

## 6.1 Hard gates

Reject an individual if any of these fails:

1. **Full parse.** Every sample parses to its last byte; no pointer or length
   leaves its view.
2. **Byte-exact round trip.** `serialize(parse(x)) == x` for every sample.
3. **Anti-passthrough.** On input that is not high-entropy, a structure may
   not leave most bytes in `Opaque` or untyped `bytes`. Start with: reject if
   more than 50 % of bytes below 7.0 bits/byte of local entropy are opaque
   while a competing individual explains them. Tune on the development set.
4. **Semantic mutation.** Change non-derived values (grow a string, add an
   array item, increment a scalar), serialize, parse again: the result must
   be consistent and every `Derived` field must have followed. A structure
   that hard-codes a length or a checksum fails here.

Gates 2 and 4 need a writer. The one of section 5.10 changes values in a file
that was read, which is what gate 4 asks; writing each field from its value,
for gate 2, is still to come. What the judge does until then is a reading to
confirm (point 82).

Gates 1 and 2 say what is **possible**. Search never proposes an individual
that fails them (section 8.0); the judge checks them all the same, and a
failure there is a bug in an operator. Gates 3 and 4 catch what is possible
but dishonest: they belong to the judge alone.

## 6.2 Cost in bits

Decision of the maintainer (2026-12-24): the cost is the size of a real
message, not only a formula. What follows from it for the rules below is to
confirm, in question 2 of [`design/judge.md`](../design/judge.md).

`cost = L(structure) + L(data | structure) + L(trials)`

- **Structure.** Each node pays for its kind and parameters (integers in
  Elias-gamma). A sub-structure used several times is paid once.
- **Data.** Per field column, the cheapest of: constant, small enumeration,
  counter with coded deltas, adaptive order-0 bytes. Choosing among these
  models costs `log2(#models)` bits. `Derived` and `Magic` cost 0 bits per
  occurrence. `Opaque` costs the adaptive order-0 code length of its bytes.
- **Trials.** A block found among `N` tested hypotheses pays `log2(N)` bits.
  The ledger is inherited: a child pays for the trials of its whole lineage
  that led to the blocks it still contains.

**Cost is attributed per byte.** Each field's bits are spread over the bytes
it covers; structure and trial costs are spread over the bytes of the block
they belong to. Summing per window gives the per-window cost used by
selection and crossover. Totals must equal the sum of windows exactly.

## 6.3 Accepting an exact relation

A `Derived` relation found by search is accepted only if it has enough
examples. With `H` candidate expressions tested and a target whose
**empirical** entropy is `h` bits per example, require

`N >= (log2(H) + margin) / h`, with `margin = 4` bits to start.

Use measured entropy, never nominal width: a `u32` that is almost always 0
or 1 supports nothing. Relations on a one-off header rarely pass; they are
kept as low-confidence annotations, not as `Derived` nodes.

## 6.4 Held-out records

Once a `Repeat` or `Chain` yields at least 16 records, a deterministic share
(1 in 5, chosen by hash) is hidden from search. Column models are fitted on
visible records only. The judge reports the cost on hidden records
separately, and the final ranking uses it.

A one-off header has no hidden records. Its confidence is capped and reported
as such.

## 6.5 Confidence

Computed per byte from the weighted agreement of the best individuals, then
calibrated on the benchmark. Never output a raw bit difference as a
probability.

## 6.6 Null inputs

On uniformly random, encrypted or already-compressed input, the expected
answer is a single `Opaque` (or a `Layer` when a standard codec really
decodes it). Any other structure is a false positive.

## Point 11. Anti-passthrough gate (6.1, gate 3)

It depends on a competing
individual, so it is not a function of the individual alone.

## Point 110. The design of the judge (6, 9 and 11)

For the maintainer. The questions, a proposal for each and what a study of the
literature and of the tools of section 2 says of them are in
[`design/judge.md`](../design/judge.md). Nothing there is decided except
where a question says so, and section 6 stands as it is for the rest. What is
agreed is written in section 6, and answers points 10 and 11.

## Point 129. A first scorer (6, 6.2, 6.4)

Decisions of the maintainer (2026-12-26): a scorer with several criteria is
worked out now, with a first search (point 130). It is written in Rust, not
in Python.

`trame-score` is that scorer. It is a first version: it freezes nothing, and
section 6 stands as it is. Of the four answers of section 6 it gives the
gate (possible or not) and the costs, and neither the acceptance nor the
confidence. All that it chose is to confirm: nothing below is a decision but
the two above.

**What it gives.** A description is a program that, with a message, makes
each file again. Its score on files is the size of that message in bits,
under a code that a decoder could decode. The criteria are given apart, the
scorer sums nothing and names no winner:

- `data_bits`, the message; `null_bits`, the same files as one field of
  bytes to the end; `description_bits`, a count over the model;
  `stored_bytes`, the description as it is stored, which is a real message
  and holds the names as well;
- `explained_bytes`, the bytes paid by something else than plain bytes;
  `length_bits`; the bytes that no leaf paid and their bits; the bits that
  no leaf paid in a byte that bits were read from;
- the leaves over bytes that another leaf paid, those whose bytes are not in
  the file, those whose bytes hold no value of their field;
- each field with its bytes, its bits and what the null pays for them;
- the same for files kept out, with how many of them the description reads.

**Possible.** A description has a score when it reads each file to its last
byte and the writer makes the same bytes again. Otherwise it has none, and
the scorer says why, with the first file that fails: it is not a bad score
(section 8.0). A description that somebody wrote and that does not read
every file can be scored on those it reads, with the others named: this is
for a reference, and is not "possible".

**The code of the data.** The decoder runs the description as a reader does
and takes each value from the message when the reader would read it. The
length of a file costs `2 * floor(log2(n + 1)) + 1` bits. Each leaf is paid
by the coder of its field, which a type used in two places shares. A value
that the description fixes costs nothing. A number is paid by a coder of
whole numbers of its width, bytes and text by a coder of bytes: each gives a
value the probability it has given the values of the same field before it,
then learns it. Both sum to one and do not depend on the order of the
values, which their tests check. Each byte of a file is paid once, by the
first leaf of the walk that covers it. The bytes that no leaf paid are paid
by one coder of bytes. Nothing is rounded up to whole bits.

**The bits of a description** are a count and not a code: each thing a
description says is given the bits that telling it among its alternatives
takes. Names cost nothing. That a decoder could read a description back
from exactly these bits is not proved. The table is in the crate.

**Files kept out** are coded after the files seen, by the same coders in the
state that the files seen left them. One that the description does not read
is counted, and is no error.

**The command.** `trame-score [-I DIR]... DESCRIPTION.ksy SEEN.tsv COUNT
HELD.tsv STORE`, or `--null` in place of a description, prints one JSON
document: the sets, the score, the files that are not read and why, and
what paid the bytes of the first file that is read. No byte of a file is
printed.

To confirm:

- the criteria above, and their names;
- the two coders, and that a number of a column uses the coder of its
  field; coders keyed by field and width;
- a byte is paid once, by the first leaf; a leaf with a bit already paid
  pays nothing; a bit that no leaf paid costs one bit;
- a leaf whose bytes hold no value of its field is left to the coder of the
  bytes that no leaf paid, and counted;
- an enumeration costs nothing and gains nothing;
- the count of a description: its table, that names are free, and its
  counts of variants, which are written by hand and which no test ties to
  the model;
- files kept out coded after the files seen by coders that go on learning,
  so that their null is over the files read and differs a little from one
  description to another;
- the engine is the reference one;
- a description scored on the files it reads, for a reference;
- the names: `trame-score` where section 10 says `trame-judge`, and the two
  commands apart from `trame`, where the commands on the corpus became
  `trame corpus`;
- what the crate adds beyond what was asked: `Parser::library()` in
  `trame-cli`, `score_on`, `score_parser`, `leaves`, the dependency `libm`.

Known limits:

- a `contents` that is one case of a `switch-on` is not seen as fixed, and
  is paid as bytes;
- a `valid` that is a range or a list is not used;
- the writer is not coded in its own order, so what a description says twice
  is not found by the score (design, question on redundancy);
- nothing here measures robustness.

Checked: 30 breaks by hand, each seen by a test that is named in the pull
request. Not broken: that the result does not depend on the number of
threads, and the comparison of what the writer made with the file, which
have a test each.

## Point 132. What the score has to weigh (6, 6.2, 6.3, point 129)

Decisions of the maintainer (2026-12-26):

- the scorer covers every expression. One that it does not handle makes the
  scorer fail, and makes the search fail too;
- precision counts, and not only compression: when one structure is found in
  2000 packets and all 2000 agree with it, it cannot be ignored. The metric
  and the scorer are to take more account of structures that are repeated
  from file to file.

Decisions of the maintainer (2026-12-27):

- the more files a construction is repeated in, the truer it is, and the
  scorer has to count this;
- so it is inside one file: when a structure is repeated there, its weight is
  greater. If every JSON file has commas and texts between quotes, that
  weighs more. A structure that cannot be the work of chance is scored high;
- JSON is an example: the principle is generic.

Readings, to confirm:

- "expression" is every expression and every construct of the model, and to
  fail is an error that names the construct and the field, given by the
  command, and not a crash;
- a construct weighs what it determines, in bits, at every place where it is
  read, in a file and from file to file, less what it costs to say. A code
  that learns does not give this: once it has learned that four bytes are
  always the same, the next file pays almost nothing for them with or without
  the construct. It is counted under a second code, of what the description
  allows, which learns nothing;
- this is one more criterion, kept apart from the size of the message, and
  the two are never made one number by the scorer.

## Point 133. Calibrating the scorer, and a distance between formats (6.5, 9, point 132)

Decisions of the maintainer (2026-12-27):

- once every structure has its price, a way has to be found to calibrate the
  scorer;
- the way: everything is scored by how much it is repeated, then many strange
  formats are generated, or existing ones are taken, and it is checked that
  the greatest score found is that of the format the closest to the one the
  files were made with;
- a distance between file formats is needed for that, which can perhaps be
  computed with the code of the scorer. A docx and an xlsx are expected to be
  closer to each other than a docx and a UDP packet;
- such a distance is better computed with files of the formats at hand.

Reading, to confirm: when the distance is computed by the scorer, it cannot
be the only judge of the scorer, or the scorer would be measured with itself.
What judges a calibration comes from outside too: the boundaries and the
types of the truth (point 135), and whether each of two descriptions reads
the files of the other.

## Point 137. The hypotheses that are tried (6.5, 11, points 132 and 133)

Decision of the maintainer (2026-12-27): the README says where the scorer
stands, and which hypotheses are to be shown.

The README has the list, with what refutes each. Where they come from:

- H1, repetition, and H2, the best score is that of the closest format, are the
  decisions of points 132 and 133, turned into something that can fail;
- H6, a distance between formats, is the one of point 133, with the example of
  the maintainer;
- H7 is the bet of section 1 on the search, before evolution comes into it.

Readings, to confirm:

- H3, the background is what the files are made of and not uniform bytes; H4,
  the sources are the witnesses; H5, the number of files can be told beforehand;
- what refutes each of the seven, and that no threshold is set but those of the
  calibration: ahead means that the least of a bootstrap over the formats is
  above one half, with six formats at least;
- one evidence is proved to be no accident; that the greatest is the right
  structure is what H2 tries, and is not proved.

A first case against H2, on a made-up format
([report](../reports/2026-12-27-made-up-format.md)): on the files seen, a wrong
structure can be ahead of the truth, by a list of values that is too short. The
files kept out tell them apart.
