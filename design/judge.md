# The judge: what is to be designed

A working document, opened on 2026-12-24. The maintainer decided that the
judge is the most important part of the project and that its design is worked
out together before any of it is started. **Nothing here is decided, except
where a question says so.** Each has a proposal, there to be discussed. What
is agreed goes into section 6 of the brief (`brief/judge.md`), and this file
goes away when all of it is settled.

**Waiting since 2026-12-26.** The maintainer asked for a stage of research
before this design: [`research/README.md`](../research/README.md). Questions
3 to 15 wait for its results, and their proposals are to be derived from
what holds there.

It brings together two texts: the questions this file was opened with, and
the proposals of point 110, which came from a study of the
literature and of the tools of section 2 of the brief. The constants are
starting points that nothing has tested. The study found no work that shows
a cost in bits ranking the true structure of a binary file first with one to
five files: the oracle test of M2 would be the first evidence.

## What the judge is for

A search proposes structures for the same files; the judge says which one is
right. It never sees the true structure. What it can see is how short the
files become once a structure is known, and whether a structure still holds
when a value is changed or when a new file comes in.

So the judge measures something that stands in for "right", and a search
will find every place where the two differ. Its design is about those
places.

## What section 6 has, and what is not in question

- One judge for every search; a search never computes its own score.
- Hard gates first, a cost in bits after them.
- Data kept hidden from the search. How it is used is question 10.
- Random, encrypted or compressed bytes have no structure to find.
- It is frozen before any search starts.

With writing done before discovery, all four gates can run from the first
day. Point 82 of section 14, which was written for a judge without a writer,
would no longer apply.

## To settle first

These change what is ranked or refused, and so everything measured after.

### 1. What does it answer?

A rank between structures, a yes or no, or how sure it is of each byte?
Section 6 asks for the three. Only the rank is needed by a search.

**Decided by the maintainer (2026-12-26):** four answers kept apart, and never
one number for all. A search sees the first two and no other:

- gates: yes or no;
- cost: an order between the structures that pass;
- acceptance: whether what comes first is supported enough to be claimed. It
  does not change the order;
- confidence: for whoever reads the result, computed after the search and
  never used by it (question 13).

*What follows from it:* a search does not know, while it runs, whether its best
candidate would be accepted. It stops on a budget set beforehand.

### 2. Is a cost a length, or only a formula?

A formula that adds up bits can forget something, and the search finds what
it forgets. A real message cannot: if a program gives the files back from the
message and from nothing else, everything was paid for.

**Decided by the maintainer (2026-12-24):** the cost is the size of a real
message.

*What follows from it, to confirm:*

- The structure is part of the message.
- Every choice is paid for: constants, references to fields, values of an
  enumeration, the model of a column, each use of a shared structure.
- The judge is tested by decoding: a decoder written for the tests gives the
  files back byte for byte from the bits that were charged. Gate 2 does not
  replace it: a round trip shows that nothing is lost, not that all is paid.
- Costs are counted in whole units, a fraction of a bit, and not in floating
  point: sums are the same in any order, on any number of machines.
- Elias-gamma is kept for small integers: it takes 63 bits for `2^31`.

### 3. What does a layer cost?

Section 6.2 prices bytes by how often each comes (order 0). A layer then pays
for what it contains, once decoded. That is more than the compressed bytes
cost when they are left opaque: **the true structure loses**. Measured on
files of this repository, compressed with zlib at level 9, in bytes:

| File | Size | A layer: its content | Left opaque |
|---|---:|---:|---:|
| `crates/trame-core/src/lower/instances.rs` | 31,842 | 17,816 | 8,864 |
| `Cargo.lock` | 29,295 | 19,368 | 7,521 |
| `README.md` | 14,633 | 9,114 | 6,297 |

The program is at the end of this file. The files are taken as they stand in
the commit that brought these figures.

*Proposal:* what a layer contains never costs more than the bytes it was
found in. To stay a message that can be decoded (question 2), a layer says
which of the two it pays for: its content through the structure of the
content, or the bytes as they were found. Then:

- the evidence for a layer is what it makes redundant. A checksum or a size
  that follows from the decoded content costs nothing any more: 32 bits for
  zlib, 64 for gzip. That has to pay for the node;
- a layer with no checksum gains nothing by itself: it is claimed when the
  structure of its content pays for it, and is otherwise given as a note;
- the structure of the content is judged by itself, on the decoded bytes,
  against leaving those opaque;
- a layer whose first bytes are kept (frozen, section 5.6) pays for them in
  full, or it becomes a place to hide data.

### 4. Are the trials paid twice?

Section 6.2 adds `log2(N)` bits for a block found among `N` tried. The code
of the structure already pays for choosing one structure among all those that
can be written: a longer description is what a rarer choice costs. There are
three more difficulties. The same structure costs more or less depending on
the way that led to it; a ledger by lineage forgets the trials of the
lineages that were dropped; and in a search spread over machines nobody knows
`N`.

*Proposal:* the same structure always has the same cost, whoever found it,
and trials leave the ranking. The number of trials is kept in the report, as
a measure of effort.

This rests on a condition that is not verified, since that code is not
written: it is a complete prefix code, fixed before the files are seen. If it
cannot be, what is accepted is charged `log2(M)`, for a budget of `M`
candidates declared before the search, the same for all. Whether the code of
the structure is enough is measured on the files without structure (gate of
M2: nothing is found in 99 % of them).

### 5. What does the price of a field reward?

The models of a column decide what counts as a good field: a constant, a
small set, a counter, or bytes by how often they come. A structure whose
columns are floats, times or text gains little from them, and an opaque
region is priced by the same bytes. The other way round, order 0 is a weak
price for what is opaque: on plain text, a structure with no meaning can win
by catching what a byte says of the next.

*Proposal:*

- a field of bytes, a string and an opaque region always choose among the
  same models, so that calling text text costs nothing more. To start: a
  small mixture of raw bytes and orders 0 to 2;
- integers are priced as numbers, by value and by difference, beside the
  models by byte;
- a raw model bounds what a column of random bytes can cost;
- start from the true structures of Kaitai's gallery on the files of the
  corpus and measure, for each type of field, what it saves against opaque
  bytes. A model is added when a kind of true field saves nothing.

### 6. What becomes of gate 3?

The gate against leaving bytes unexplained asks what a competitor explains
(point 11). The same structure then passes or fails according
to the others.

*Proposal:* drop it once opaque bytes have the stronger price of question 5,
and claim a structure only if it saves a least number of bits over everything
opaque. *Or* keep it, and compare with a reference frozen with the judge,
never with a competitor.

### 7. When is a relation true?

A length that agrees on three files agrees by luck more often than one
thinks, above all when it is always small. Section 6.3 has a rule on the
measured entropy, with a margin of 4 bits.

**The two texts differed here.** One kept that rule. The other replaces it,
for two reasons. The margin bounds the risk by target field, at 1 in 16, and
not by file: over 50 fields that depend on nothing, it allows about 3 false
relations. And `N * h` takes two counters of the same step for a proof.

*Proposal:* replace it. A relation is accepted on the bits it saves over the
best other model of its column, its own expression and constants paid: at
least `7 + log2(T)` bits, for `T` target fields tried. A counter that its
step already explains has almost nothing left to save.

*Or* keep the rule of 6.3 with a margin that grows with `T`. It is simpler,
and still wrong on counters.

In both cases, from the text that kept the rule: a test the writer makes
possible, change the value, write the file, read it again; and files of one
format count as examples for a field of a header, copies of one file counting
once.

### 8. What if one file does not fit?

Gate 1 asks that every file is read to its end. One damaged file, or one of a
later version, rejects the right structure.

*Proposal:* a file that does not fit is paid for as opaque bytes and named in
the report. The gate becomes a price, and a structure that fits no file costs
more than nothing at all. This changes section 8.0 too, where a structure
that does not read every sample is impossible and is never proposed: both are
settled together. Data hidden from the search has to fit all the same
(question 10).

## To settle before the judge is frozen

### 9. How much does a structure weigh against few files?

With one small file, a structure costs more than it saves; with twenty, it is
paid once. A judge that is right for twenty files is too strict for one.

*Proposal:* no weight to tune. The result for few files is a smaller
structure, with what is not known left opaque, and the report says how many
files would settle it.

### 10. What is hidden data for?

Section 6.4 hides 1 record in 5, chosen by hash, from 16 records on, and the
final ranking uses them. Of 16 records that hides 3: too few to conclude
anything. The neighbours of a hidden record tell its value when the column is
a counter. And what a search looks at again and again is no longer hidden.

*Proposal:* hide a whole file, or a block of records that follow each other,
chosen before the search and not by the structure. Open it once, for the last
few candidates, to confirm and not to rank.

### 11. When are two structures the same?

Two `u16` one after the other or an array of two; a `u32` that is always
small, or a `u16` and two bytes of zero. Some of these read the same, others
cannot be told apart on the files there are.

*Proposal:* first a normal form, so that what reads the same is one
structure. Then a stated tie: when two structures are within a few bits, both
are given, with the value that a new file would need for it to tell them
apart.

### 12. What does gate 4 see?

It changes values, writes, and reads again. It does not see a relation that
the structure leaves out: a length kept as a plain integer, before bytes that
run to the end, passes.

*Proposal:* the gate says which fields and relations it exercised, and "not
tested" when there was nothing to change. A relation that is left out is the
business of the cost, and of a last look for relations in the structure that
wins.

### 13. How sure is it?

Section 6.5 takes the agreement of the best structures. They come from the
same search and the same judge: their agreement proves little.

*Proposal:* confidence comes from the distance in bits to the best structure
that disagrees. It is calibrated by family of formats, since files of one
family are not independent, and it may be "undecided".

### 14. How is it cheated?

*Proposal:* write this list first, before the judge, as its tests, and extend
it with each fault a search finds:

- everything opaque under another name; one field for each byte;
- a constant for each file; the files themselves written in the structure, in
  a constant, an enumeration or a name;
- a choice with a case for each file;
- a length read as a constant;
- a layer that decodes nothing, or that serves to store data;
- the same bytes read twice, one reading "derived" from the other;
- bytes that no field covers;
- a choice that is not paid: a count, a branch, the model of a column;
- a writer that remembers what was read.

### 15. How fast must it be?

It runs once for each structure tried. That is more often than anything else
in the project.

*Proposal:*

- what is measured of a part of a structure on a part of a file is kept by
  the hashes of both **and by the values it takes from outside**, such as a
  count read elsewhere. It is a unit of work as section 8.4 has them;
- the total is worked out from those parts, and not by adding their costs: a
  column is priced over all its records, and a shared structure is paid once.
  The cost by byte guides the search; a child of a crossover is priced again
  as a whole (point 10);
- compiled code gives the columns, not a tree;
- a slow and simple calculator is written first, and the fast one gives the
  same costs to the bit.

## How it is tested before it is frozen

1. The true structures come from Kaitai's descriptions, with the files of the
   corpus: far more than the thirty formats section 9 counts on.
2. For each, at least a hundred false ones: a field moved, two joined, one
   cut, bytes read in the other order, a length made a constant, a layer
   forgotten. To these are added the best that a small search finds by
   minimising the cost of this very judge: they are the hard ones. The
   maintainer has to say whether such a search, kept for the tests, is
   allowed before the freeze.
3. Files without structure: random, encrypted and compressed, and also bytes
   of low entropy, long runs of zeros, and columns of real files shifted
   against each other.
4. No structure that is not equivalent to the true one is clearly cheaper, on
   90 % of the formats, and nothing is found in 99 % of the files without
   structure (M2). What is equivalent is decided before the costs are seen.
5. Each format where it fails is looked at one by one: it is a fault of the
   judge, or two structures that the files cannot tell apart.

The first three can be made before the judge is, and show what each question
above is worth.

**Observed or demonstrated?** M2 has to say which. What a result demonstrates
with 95 % confidence, by the exact one-sided binomial bound and for
independent cases:

| Observed | Demonstrated |
|---|---:|
| 27 formats of 30 | 76.1 % |
| 30 of 30 | 90.5 % |
| 20 families of 20 | 86.1 % |
| 29 of 29 | 90.2 % |
| 996 files without structure of 1,000 | 99.1 % |

*Proposal:* demonstrated, counted by family.

The order proposed for the work: the first eight questions; the slow
calculator; its decoder; the gates; the acceptance of relations; the tests
above; the fast version; the freeze.

## The programs

Question 3: `python3 order0.py FILE...` prints the size of each file, the
price of its bytes, and that of the same bytes compressed.

```python
import math, sys, zlib

def order0(data):
    seen, total, bits = [1] * 256, 256, 0.0
    for byte in data:
        bits -= math.log2(seen[byte] / total)
        seen[byte] += 1
        total += 1
    return round(bits / 8)

for name in sys.argv[1:]:
    data = open(name, "rb").read()
    print(name, len(data), order0(data), order0(zlib.compress(data, 9)))
```

What a result demonstrates: `python3 bound.py PASSED TRIED`.

```python
import math, sys

passed, tried = int(sys.argv[1]), int(sys.argv[2])
low, high = 0.0, 1.0
for _ in range(60):
    rate = (low + high) / 2
    luck = sum(math.comb(tried, k) * rate**k * (1 - rate) ** (tried - k)
               for k in range(passed, tried + 1))
    low, high = (rate, high) if luck < 0.05 else (low, rate)
print(f"{100 * low:.1f} %")
```
