# The judge: what is to be designed

A working document, opened on 2026-12-24. The maintainer decided that the
judge is the most important part of the project and that its design is worked
out together before any of it is started. **Nothing here is decided.** Each
question has a proposal, there to be discussed. What is agreed goes into
section 6 of `BRIEF.md`, and this file goes away when all of it is settled.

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
- Records kept hidden from the search; the final ranking uses them.
- Random, encrypted or compressed bytes have no structure to find.
- It is frozen before any search starts.

With writing done before discovery, all four gates can run from the first
day. Point 82 of section 14, which was written for a judge without a writer,
would no longer apply.

## Questions, in the order they are best taken

### 1. What does it answer?

A rank between structures, a yes or no, or how sure it is of each byte?
Section 6 asks for the three. Only the rank is needed by a search.

*Proposal:* three answers kept apart, and never one number for all: gates
(yes or no), cost (an order between structures that pass), confidence (for
whoever reads the result, computed after the search and never used by it).

### 2. Is a cost a length, or only a formula?

A formula that adds up bits can forget something, and the search finds what
it forgets. A real message cannot: if a program gives the files back from the
structure and the message, everything was paid for.

*Proposal:* the cost **is** the size of such a message. The judge is tested
by decoding it: the files come back byte for byte. Gate 2 is then a part of
it and not a check beside it. Costs are counted in whole units, a fraction of
a bit, and not in floating point: sums are the same in any order, on any
number of machines.

### 3. What does a layer cost?

Section 6.2 prices bytes by how often each comes (order 0). A layer then pays
for what it contains, once decoded. That is more than the compressed bytes
cost when they are left opaque: **the true structure loses**. Measured on
files of this repository, compressed with zlib at level 9, in bytes:

| File | Size | A layer: its content | Left opaque |
|---|---:|---:|---:|
| `crates/trame-core/src/lower/instances.rs` | 26,829 | 14,996 | 7,687 |
| `Cargo.lock` | 29,295 | 19,368 | 7,521 |
| `README.md` | 14,633 | 9,114 | 6,297 |

The program is at the end of this file. The figures are for the commit that
this branch starts from.

*Proposal:* what a layer contains never costs more than the bytes it was
found in. What shows that a layer is real is the evidence it gives: the codec
reads to the last byte, and the checksum of the container agrees by luck once
in 2^32. The structure of the content is then judged by itself, on the
decoded bytes, against leaving those opaque.

### 4. Are the trials paid twice?

Section 6.2 adds `log2(N)` bits for a block found among `N` tried. The code
of the structure already pays for choosing one structure among all those that
can be written: a longer description is what a rarer choice costs. There are
two more difficulties. The same structure costs more or less depending on the
way that led to it, and in a search spread over machines nobody knows `N`.

*Proposal:* the same structure always has the same cost, whoever found it.
What is tried and is not written in the structure is what is left to pay for.
The number of trials is kept in the report. Whether the code of the structure
is enough is measured on the files without structure (gate of M2: nothing is
found in 99 % of them).

### 5. How much does a structure weigh against few files?

With one small file, a structure costs more than it saves; with twenty, it is
paid once. A judge that is right for twenty files is too strict for one.

*Proposal:* no weight to tune. The result for few files is a smaller
structure, with what is not known left opaque, and the report says how many
files would settle it.

### 6. When are two structures the same?

Two `u16` one after the other or an array of two; a `u32` that is always
small, or a `u16` and two bytes of zero. Some of these read the same, others
cannot be told apart on the files there are.

*Proposal:* first a normal form, so that what reads the same is one
structure. Then a stated tie: when two structures are within a few bits, both
are given, with the value that a new file would need for it to tell them
apart.

### 7. What does the price of a field reward?

The models of a column decide what counts as a good field: a constant, a
small set, a counter, or bytes by how often they come. A structure whose
columns are floats, times or text gains little from them, and an opaque
region is priced by the same bytes.

*Proposal:* start from the true structures of Kaitai's gallery on the files
of the corpus and measure, for each type of field, what it saves against
opaque bytes. A model is added when a kind of true field saves nothing.
A field and an opaque region always choose among the same models.

### 8. What if one file does not fit?

Gate 1 asks that every file is read to its end. One damaged file, or one of a
later version, rejects the right structure.

*Proposal:* a file that does not fit is paid for as opaque bytes and named in
the report. The gate becomes a price, and a structure that fits no file costs
more than nothing at all.

### 9. When is a relation true?

A length that agrees on three files agrees by luck more often than one
thinks, above all when it is always small. Section 6.3 has a rule on the
measured entropy.

*Proposal:* keep that rule, and add a test the writer makes possible: change
the value, write the file, read it again. Files of one format count as
examples for a field of a header.

### 10. How is it cheated?

A list of false structures to keep and to extend: everything opaque under
another name; one field for each byte; a constant for each file; the files
themselves written in the structure; a choice with a case for each file; a
length read as a constant; a layer that decodes nothing.

*Proposal:* write this list first, before the judge, as its tests.

### 11. How fast must it be?

It runs once for each structure tried. That is more often than anything else
in the project.

*Proposal:* the cost of a part of a structure on a part of a file depends on
nothing else, is kept by the hashes of both, and is a unit of work as section
8.4 has them. Compiled code gives the columns, not a tree.

## How it is tested before it is frozen

1. The true structures come from Kaitai's descriptions, with the files of the
   corpus: far more than the thirty formats section 9 counts on.
2. For each, at least a hundred false ones: a field moved, two joined, one
   cut, bytes read in the other order, a length made a constant, a layer
   forgotten.
3. The true one comes first on 90 % of the formats, and nothing is found in
   99 % of the files without structure (M2).
4. Each format where it does not come first is looked at one by one: it is a
   fault of the judge, or two structures that the files cannot tell apart.

The first two can be made before the judge is, and show what each question
above is worth.

## The program of question 3

`python3 order0.py FILE...` prints the size of each file, the price of its
bytes, and that of the same bytes compressed.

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
