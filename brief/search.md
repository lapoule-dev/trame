# Engines and search

Base engines, only the possible is proposed, evolution, budgets, distribution of the search.

## 7. Base engines

Each engine implements one trait: given a view and a budget, return blocks
with support, an estimate of bits saved, and the number of hypotheses tested.

**Exact**

- known signatures and four-character codes;
- trial decoding of layers at candidate offsets: decompression, base64, hex,
  JSON, YAML;
- total-length field: `value + k == size` across samples or records;
- chain walk: follow a candidate length field and land exactly on the end,
  also from every start offset to resynchronise a truncated stream;
- offset tables: increasing integers that point at record starts;
- CRC32, Adler-32, sum and XOR checks over candidate regions.

**Statistical**

- sliding entropy and change points;
- distances between repeated k-grams, to vote for record sizes;
- reshape test: fold a view at width `P`, measure column entropy; handle
  multiples of the true period explicitly;
- column typing on aligned records: constant, enumeration, counter (also
  modulo `2^n`), float (clustered exponent bits, plausible range), timestamp
  in a plausible range;
- endianness by byte-entropy gradient, and by running both assumptions.

**Pattern**

- ASCII, UTF-8 and UTF-16 strings, padded or terminated;
- length-value and type-length-value runs;
- composite nodes from the library (section 5.7);
- alignment and padding.

Every engine ships with two tests: it finds its target in a synthetic sample,
and it returns **nothing** on random bytes.

## 8. Search

All searches share the engines, the judge and the budget accounting.

Decision of the maintainer (2026-12-26): a search gives candidates, not one
candidate. What is shown of them shows only what is possible (section 8.0):
an impossible format is not shown.

Decision of the maintainer (2026-12-26): a search, whichever it is, uses the
scores of the several criteria and their combination, with a criterion to
stop or with a system of optimisation, to select candidates and to predict
the tree of likelihood.

Readings, to confirm:

- The combination of the scores is the search's: it is how a search
  selects. The scorer gives the criteria apart (section 6).
- The tree of likelihood is what a search gives: the candidates that are
  possible, with what they share at the root and what tells them apart in
  the branches, each with its scores.
- What stops a search is not decided. Proposed: the ambiguity that is left
  goes under a threshold, or the candidates that come first have not changed
  for so many trials, or the budget is spent (section 8.4).

## 8.0 Only the possible is proposed

The extraordinary must stay reachable. The impossible must not be proposable.

- **Impossible** means not valid: an expression naming a field that is out of
  scope, a dependency cycle, a length or a pointer that leaves its view, a
  sample that does not parse to its last byte or is not written back
  identically.
- **Extraordinary** means valid but unexpected or expensive. That is for the
  judge to price. No operator discards a candidate for being unlikely.

Rules, for every search:

1. Search moves through valid structures only. Engines, tree-search
   expansions, meiosis and mutations produce **moves**: changes verified
   before they are proposed. A partial structure in tree search is valid when
   it parses, on every sample, the bytes it covers.
2. Verification is part of the operator. Static checks come first (scopes,
   types, dependencies), then a parse and a write of what the change
   invalidates, on every sample. A candidate that fails is repaired or dropped
   inside the operator. It never becomes an individual: it enters no
   population, no archive, and is not sent to the judge.
3. Operators are closed: valid parents give a valid child, or no child.
4. Verification is not free. Its bytes count in the budget, and every
   candidate tried, kept or not, is a trial in the ledger.
5. The judge still runs gates 1 and 2. An individual that fails them there
   reveals a bug in an operator. The count is reported and must be zero.

Reported for each operator: the share of candidates that verification
refused.

## 8.1 R0 — greedy assembly

Run all engines, keep the consistent set of blocks with the lowest cost,
recurse into the views they create, stop when nothing improves.

## 8.2 R1 — tree search

A beam search over partial structures read left to right, then an MCTS
variant with the judge's cost on a completed rollout as reward. Once a
partial structure has decoded a length, what follows is determined: exploit
that. Expansions are moves (8.0): only legal continuations are generated.
This is the reference that evolution must beat.

Write R1 against a small game interface: a state, its legal moves, applying a
move, and the outcome of a finished game. MCTS runs on it now; a learned
search can run on the same game later (section 12.1).

## 8.3 Evolution

```
population = individuals from R0 and R1 under different seeds and priors
loop until budget is spent:
    parents  = epsilon-lexicase selection over windows
    child    = meiosis(parent_a, parent_b)   # valid, or the better parent
    operator = bandit.choose()
    child    = operator.mutate(child)        # a verified move aimed at the
                                             # costliest windows, or no change
    reanalyse only invalidated nodes
    judge(child)
    insert into island and archive if it qualifies
```

**Individual.** Tree + per-node stats + ledger. Stats live in a
content-addressed cache keyed by `(node hash, view id, start offset)`. A node
is invalidated when its hash, its input bytes or one of its dependencies
changes. Build a slow reference path that recomputes everything first; the
cached path must give bit-identical costs, checked by property tests.

**Selection.** Epsilon-lexicase over **windows** (fixed byte ranges, the same
for every individual), with down-sampling of windows. Expect a modest gain;
it is one of the ablations.

**Meiosis.** Deterministic, inspired by partition crossover:

1. project both parents onto the byte range of each sample;
2. cut at byte boundaries on which both parents agree: this gives zones;
3. merge zones linked by a dependency (pointer, length, CRC, shared type);
4. for each remaining component, take the parent subtree with the lower cost;
5. the child is the best of the `2^q` combinations, obtained in linear time;
6. the child is verified (8.0) before it is returned.

Zones cut on shared boundaries and merged along dependencies should make
every combination valid. One that is not reveals a missed dependency: count
it, and keep the best valid combination. That count is a reported metric and
is expected to be zero.

If the parents share no boundary, return the better parent unchanged and
count the event. That rate is a reported metric.

**Mutations.** Each one is triggered by an observed signal and returns a
verified move (8.0), or nothing:

| Signal | Mutation |
|---|---|
| expensive window | run an engine there, splice the best block |
| near-constant column | split field, introduce `Magic` or enumeration |
| integer close to a size, count or offset | exact relation search, introduce `Derived` |
| short high-entropy field at the end of records | checksum search |
| parse derails from one point | change width, signedness or endianness upstream |
| same subtree in several places | factor it into a shared type |
| a block that may explain bytes elsewhere | reuse it: sub-structure, layer or composite, from this individual, another one or the library |
| `Opaque` with periodic content | try `Repeat` or `Chain` |

Keep two blind mutations (random subtree replacement, random parameter
change) solely as an ablation control. They draw at random among valid
changes, so the ablation measures guidance and not validity.

**Exact relation search.** Targets are structural quantities (sizes, counts,
offsets, the file size); inputs are integer fields in scope. Order: direct
tests of `y = x + b`, `y = a*x`, `y = a*x + b`; enumeration of expressions by
increasing size; genetic programming only above the enumeration limit. Exact
fits only, every tested expression charged to the ledger, acceptance by 6.3.

**Bandit.** Arms are engines and mutation operators. Reward is bits saved per
unit of work. Non-stationary policy (sliding-window UCB or dynamic Thompson
sampling) with an exploration floor. Second-order: add after the ablations.

**Diversity.** Several islands with different priors (byte order,
record-first or chain-first), rare migration. A quality-diversity archive
indexed by share of opaque bytes, tree depth and dominant construct.

## 8.4 Budgets and determinism

Budgets are counted in **bytes evaluated**, never in seconds. All randomness
comes from a seeded generator. The same input, seed and budget give the same
output on any machine and any thread count.

Every traversal can be parallelised, optimised and distributed: parse,
serialize, judging and search.

Decisions of the maintainer (2026-12-24):

- many files are read as fast as can be, on a scatter-gather model: the files
  and the formats already compiled are spread over the machines as fast as
  can be;
- discovery can be distributed over several processes and several hosts;
- an operator for Kubernetes is wished for, to scale out the analysis tools
  to come.

How this is read, and what it asks for, is in point 109.

## 8.5 Comparing searches

Always at equal budget, with at least **10 seeds**, on formats unseen during
development, and with a random-restart baseline. Rankings of search
strategies are known to flip with budget and seed count: report several
budgets, never a single run.

## Point 10. Additive costs in meiosis (8.3)

Taking the best of `2^q`
combinations assumes costs add up per zone. Column models fitted over
all records of a `Repeat`, and shared sub-structures paid once, break
that.

## Point 130. A first search, tried on JPEG files (8, 8.0, 8.2, 8.4)

Decisions of the maintainer (2026-12-26): a first search goes with the first
scorer (point 129), in Rust and not in Python. It is tried on sets of 1, 20
and 200 JPEG files, the Kaitai descriptions ignored while searching. The
result is shown, with the score of the Kaitai description of JPEG in it as
the baseline.

`trame-search` is that search. All that it chose is to confirm.

**What it does.** The start is the null: one field of bytes to the end of
the file. A move changes one leaf of plain bytes of a candidate into
something that says more, proposed from the bytes that the leaf covers in
every file seen, with an estimate of the bits it would gain:

| Move | What the leaf becomes |
|---|---|
| prefix | the longest run of bytes that every view starts with, as `contents`, and the rest |
| suffix | what comes before, and the longest run that every view ends with |
| chain | some bytes, then records of a tag, a length and a body, to the end or until a tag, and the rest |
| case | the bodies of one tag value, as a type of their own |
| cut | its first bytes, and the rest |
| number | a `u1`, a `u2` or a `u4` |

The best few moves of a candidate are verified: the description is built,
read and written back on every file seen, and scored. Only a candidate that
is possible enters the tree; one that is not is counted and never shown
(section 8.0). The search is best-first on `data_bits + description_bits`:
this sum is the combination of this search, not of the scorer. It stops
when nothing is left to expand, when its budget of candidates verified is
spent, or when its time is: it says which. A description that two ways lead
to is verified once. Nothing is random.

Sixteen candidates at most are kept whole: the eight of the least sum, then
candidates of the front on (`data_bits`, `description_bits`). The files kept
out are tried on these and on the null, and on nothing else. No move knows a
format, and the search reads no description that somebody wrote.

Bounds, each told when it is reached: 1024 bytes for a constant, 65,536
records in a walk, 64 cases, 8 levels of types, 8 bytes for a cut, 6 tags
tried as the last of a chain; 300 candidates verified, 20 minutes, 6 moves
verified for each candidate.

`trame-search SEEN.tsv COUNT HELD.tsv STORE [--budget N] [--minutes M]`
prints one JSON document: the ledger, every candidate with its parent, its
move and its score, the front, the candidates kept with an outline, the
bounds. No byte of a file is printed but those of a constant that the search
found.

**The files.** `corpus/jpeg.tsv` names 200 JPEG files that a search may see,
its first line being the set of 1 and its first 20 lines the set of 20;
`corpus/jpeg-held.tsv` names 86 that no search sees. Both say at their head
how the files were taken and drawn.

**What came**, in
[`reports/2026-12-26-first-search.md`](../reports/2026-12-26-first-search.md),
with the commands:

| Files seen | Best candidate: bits saved | Its description, bits | Files kept out that it reads | Gallery: files seen read | Gallery: bits saved | Gallery: files kept out read |
|---|---|---|---|---|---|---|
| 1 | 22.74 % | 1,447 | 25 of 86 | 1 of 1 | 12.27 % | 82 of 86 |
| 20 | 2.79 % | 10,856 | 64 of 86 | 20 of 20 | 2.67 % | 82 of 86 |
| 200 | 0.15 % | 1,260 | 84 of 86 | 194 of 200 | 3.24 % | 82 of 86 |

- With 1 and 20 files the search finds by itself the chain of records of
  JPEG (a tag of two bytes, a length, a body, until one tag), then says too
  much of what is inside: it saves as much as the description of the
  gallery on the files seen, and reads far fewer of the files kept out.
- With 200 files it does not find the chain. A move is proposed only when
  it holds in every file seen, and the chain does not hold in 2 of the 200.
  Scored apart, the chain alone reads 198 of the 200 and saves 1.51 % of
  their bits. What follows from this is point 131.
- The three searches stop on their budget. With 200 files, 276 of the 300
  candidates verified are cuts of a few bytes.
- No candidate verified was impossible, and each estimate is the gain that
  the scorer found.

The result is shown in a page of six views kept outside the repository:
the three searches, the candidates on one scale, their criteria apart, the
tree of what they say, the bytes of the first file, the progress and the
stop. Only what is possible is in it; the description of the gallery is
pinned beside as a reference.

To confirm:

- the six moves, and that a tag is a field named `tag` of a record of a
  chain;
- that every draft counts as proposed, and that only moves whose estimate
  gains are verified, the best six of a candidate;
- the order of the search, and its three stops;
- what is kept, and that the front is on two criteria only;
- the bounds above;
- that of two orders of bytes that cost the same, the highest byte first is
  taken;
- how a suffix is written (bytes of a computed size, then the constant), and
  that a cut always leaves something;
- canonical names, and cases in the order of their values;
- `trame-search` uses `Parser` of `trame-cli`, and so has `trame-ksy`
  beneath it, though it reads no description: where `Parser` lives.

Not done:

- a candidate that takes more bits than the one it was made from is not
  expanded: with exact estimates that is never reached, and no test sees it;
- no suffix was verified on real files;
- the search builds a description for each draft, which is where its time
  goes;
- `cargo-mutants` was not run on the two crates: they are not the engines.

Checked: 37 breaks by hand. One is not seen, the first of the list above.

## Point 134. What the search is asked next (8, points 130 and 135)

Decisions of the maintainer (2026-12-26):

- on 200 JPEG files that are correct, the prediction should be perfect;
- the same is tried on some 2000 IP packets that are all very different, and
  what it takes to discover their format is done, by generic algorithms;
- it would be better that the first bytes of JPEG, `ff d8`, be recognised. It
  is not compulsory, as a discovery can make mistakes: a test tells;
- the search advances on a battery of 50 generated formats (point 135) and
  on the whole of what trame can describe.

Reading, to confirm: no move, no bound and no price names a format or is
chosen for one, and no rule is chosen by looking at the files kept out.
