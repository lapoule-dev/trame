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
