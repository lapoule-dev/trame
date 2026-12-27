# Milestones and order of work

What comes first, the two phases, what is given back to Kaitai.

## 11. Milestones

Each milestone ends with a report in `reports/` and a go or stop decision.
Thresholds are proposals: confirm or change them before M1 ends, then freeze.

| | Deliverable | Accept if | Otherwise |
|---|---|---|---|
| **M0** | Representation: Kaitai's grammar modelled in Rust and enriched, `.ksy` importer, interpreter and serializer on existing formats; the `parse` command (5.9); sufficiency report (5.4) | At least 80 % of the chosen formats parse fully and 60 % round-trip byte for byte once annotated; every failure is tied to a named missing construct | Extend the language or change representation before going on |
| **M1** | Benchmark: synthetic generator with per-byte labels, metrics, sealed split; real formats come from M0 | Ground truth round-trips on every benchmark sample | Fix before anything else |
| **M2** | Judge: gates, costs, ledger, held-out records | **Oracle test:** the true structure ranks first against at least 100 decoys (shifted fields, flipped endianness, blob, over-segmentation) on 90 % of formats; no structure on 99 % of null files | Below 80 %: rework the judge; do not start search |
| **M3** | Base engines and greedy assembly (R0) | Beats "everything opaque" on 80 % of development formats; still silent on null inputs | Improve engines |
| **M4** | Tree search (R1): beam, then MCTS | At least +10 F1 points over R0 at equal budget | Keep the better of R0 and R1 as the product baseline |
| **M5** | Evolution with cache and dependencies | Cached and reference costs identical; no invalid individual reaches the judge; at least +5 F1 points or 5 % fewer bits than R1, 10 seeds, unseen formats. If R1 is already above 0.95 F1, measure on the hard subset only | Keep R1, stop the evolutionary track |
| **M6** | Ablations | Report: optimal vs random vs no crossover; guided vs blind mutation; lexicase vs tournament; inherited vs recomputed stats | Remove every part without a significant effect |
| **M7** | Exact relations and checksums; then bandit, islands, archive | False relations below 1 % on random fields; each addition improves a stated metric at equal compute | Tighten 6.3; drop the addition |
| **M8** | CLI, JSON report, HTML byte map, `.ksy` export, next-evidence suggestion | Usable end to end on an unseen file | — |
| **M9** | Comparison with Cweex, codecforge, autostruct and BinaryInferno on the sealed set | Clear advantage on at least one regime | Consider contributing the useful parts upstream |
| **M10** | Learned proposer (section 12) | Gain at equal compute on unseen format families, larger than seed-to-seed variance | Leave it out |
| **M11** | Search in the style of AlphaGo (section 12.1), to be refined | Gain at equal compute, network cost included, over the best search kept so far, on unseen format families | Leave it out |

## 11.1 Two phases

Decision of the maintainer (2026-12-22): the representation and its engines
are finished first; discovery comes second.

Decision of the maintainer (2026-12-23): writing files back is not needed
now, nor for discovery. It will be done later. It was step 5 of phase 1: it
then came after phase 2. The decision of the next day puts it after the
optimised cores and before discovery (11.3), and that of 2026-12-25 does it
at once (5.10).

- **Phase 1** is M0 carried to the end: all of Kaitai's grammar read,
  every enrichment of section 5.2, the engine of section 5.8, and
  the proof on real files. It goes past the thresholds of M0: its gates are
  those of the steps below.
- **Phase 2** is discovery: M1 to M11 as they stand above. Nothing of
  sections 6, 7, 8 and 12 is written in phase 1.

Phase 1 is done in steps. A step is over when its gate, which is measured,
holds.

| Step | What | Gate |
|---|---|---|
| 1. Model: foundations | Content hash of every node; references resolved, and what each node depends on; trame's own stored form, versioned | The 194 descriptions of the gallery, stored and read back, give the same hashes |
| 2. Plan: all of Kaitai, read | Reading at a position, streams as values; instances in the data; bytes, strings, floats and arrays as values; division, casts; bit fields whose place depends on a value; the simple `process` | Every description of Kaitai's two repositories, the gallery (194) and the test suite (339), imported and lowered, with nothing left unread, compiled, both engines giving the same; the values the test suite states, found |
| 3. Model: the enrichments | Stated relations, checksums, opaque regions, text, layers with their level of round trip, composites, evidence | Each enrichment of 5.2 is a node, stored and hashed |
| 4. The enrichments, read | Relations and checksums checked; layers decoded and read again; text lowered from the model; composites called by hash | A PNG read with its checksums and its compressed data; JSON and YAML read from the model as the plans written by hand read them |
| 5. Writing: once the optimised cores read (11.3) | Data that loses nothing; the reference writer; derived fields and checksums worked out again; layers at their three levels; the compiled writer | Every file of the corpus is written back byte for byte, by both engines |
| 6. Engine | The rule of tiers on a first input (point 18); the cache shared on disk, then over the network (points 13, 14, 20); the object file, if kept (point 16) | A unit compiled by one process is taken up by another |
| Throughout: corpus | The store, real files by type, a report per format, the M0 report | Each format kept: read whole, every byte given to a field; written back exactly once step 5 is done |

Steps 2 and 3 go side by side after step 1; the corpus goes on from the
start. Outside phase 1: vectors wider than 128 bits, which are speed, and
the comparison with Kaitai's own parsers (point 17), which is a measure.

## 11.3 What comes first

Decisions of the maintainer (2026-12-23):

- the reading of Kaitai is finished first, to its last construct, in the
  model, the plan and both engines; and with it the benchmark of the README
  gives the actual values (5.9);
- then comes a pass over the optimised engine: which native kernels can be
  added to it (5.8), and the speed that the engines lost since the first
  measures.

Decisions of the maintainer (2026-12-24):

- what that pass aims at is a batch of files of one format, say twenty of
  MP3, base64, JPEG or Avro: to extract them as fast as can be;
- once the optimised cores are ready for reading, the way back is done:
  writing the files again, as fast as can be. Writing comes before
  discovery;
- before writing, the question is asked of how to improve the repository:
  refactored to repeat itself less, and so that what follows is more
  productive, for an agent in particular. The order of point
  113, is accepted, these refactorings are done before what follows, and
  the number of tokens is optimised too.

Decisions of the maintainer (2026-12-25):

- of all this, the reading of Kaitai is finished first, with floats, when
  a plan is compiled, the README, and the demonstration on Parquet (11.2);
- writing files back is done now (5.10);
- a format that is known always runs compiled, and its compiled code is
  packaged in the app (5.8).

Decision of the maintainer (2026-12-26): no work is put off to a later date
any more, and the order is layers, then the optimiser of plans (5.11), then
Parquet, with what it needs in the grammar (point 125). To confirm, around it:
writing is made fast meanwhile; after Parquet, a batch of files read fast; then
the judge; then the search. The research that comes before the design of the
judge (`research/README.md`) goes on meanwhile.

What follows from them, to confirm: the measure of the pass is the time
for the whole batch, compilation included, against the best parser there is
for each format. Of the four formats, the gallery of Kaitai describes JPEG
and the tags of an MP3 file. A description of its frames and one of the
container of Avro are to be written; the records of an Avro file are
described by the schema in its header, so what reads them is made from it.

## 11.4 What is given back to Kaitai

Decision of the maintainer (2026-12-24): once this whole programme is
finished, and the judge built and tested, with real descriptions of Kaitai
for instance, time is taken for a few pull requests to Kaitai. They carry no
annotation of Claude: the maintainer says that it matters.

The faults found so far, how to see each again and what is known upstream
are in `reports/2026-12-24-kaitai-faults.md`. A fault found later is added
there. Nothing is sent before.

## 11.5 What was asked and is not there yet

Looked up in the code on 2026-12-26, and again after the layers were read
(point 127). The gate of step 4, a PNG read with its compressed data, holds
for reading. Phase 1 is not over: nothing under a layer is written.

| What | Where it stands | Asked in |
|---|---|---|
| Layers over any node (base64, hex, gzip, zlib, deflate, LZ4, Zstandard, Snappy) | Read by both engines, to any depth, the codec chosen by a value too (point 127). A value under a layer is not written | 5.6 |
| A stream made of several fields end to end, as the data of a PNG | Read by both engines (`-join`, point 127); not written | 11.1, step 4; point 40 |
| Layers, text and composites written in a description | `-relation`, `-layers`, `-opaque` and `-join` can be; text and composites are made in Rust | 5.2 |
| Opaque regions | Read as bytes and told (point 127) | 5.2, 6.1 |
| JSON and YAML as layers | Read by every engine; writing them is refused by the name of the field | 5.6 |
| The three levels at which a layer comes back | In the model, nothing in the engines; what the reading keeps for it is in point 127 | 5.6 |
| C source and CSV | No description, and nine files in the corpus | 1, 5.5 |
| Parquet and Thrift described | The structures of Thrift are; the rest is written by hand | point 125 |
| The cache of compiled code, shared over a network; CLIF exchanged | Between the processes of one disk | 5.8, points 9, 13 and 14 |
| Many files over many machines | Many files over the cores of one | 8.4, point 109 |
| Invented formats | A battery of 50, drawn with their truth (point 135); none in the corpus | 9 |
| All that is computed, in the plan and compiled | A computed instance made of fields of its own structure is; the others, and the type that a choice takes, are worked out by an interpreter once the plan has run | 5.8, 5.11 |
| The report that ends M0, with its recommendation | Not written | 5.4 |

What is written beside the language of descriptions, looked up the same day:

| What | What for | What becomes of it |
|---|---|---|
| `trame-cli/src/parquet` | Parquet | Goes once Parquet is described (point 125) |
| `model::known`: JSON, YAML, lines | They are in the grammar, but made in Rust, since a description cannot say a text | Become descriptions once it can |
| `plan::known`: PNG, RIFF, JPEG, Base64, JSON, YAML, ZIP, lines | Plans written by hand, used by tests alone | Go, or stay with the tests, once each has a description that gives the same |
| The values given to `trame write`, read by a crate for YAML | JSON given to the command | Could be read by trame's own JSON: to be measured |

## Point 29. Phase 1 (11.1)

Proposed with the plan and awaiting the maintainer:
the corpus keeps every format of the gallery for which a file that may
be used freely exists, rather than the forty of section 5.4; the object
file of point 16 is in phase 1, last. Decided since (2026-12-22, section
5.6): a codec is trame's own when measured faster, a proven crate
otherwise, behind one interface.

## Point 82. Without writing, until it comes (6.1, 8.0 and 11.1)

The
maintainer decided on 2026-12-23 that writing comes after discovery.
On 2026-12-24 the maintainer put it right after the optimised cores
(11.3), before discovery, and on 2026-12-25 it was started (5.10): what
follows stands until fields are written from their values. That is done
since 2026-12-26 (5.10, points 123 and 124), so the writer that gates 2 and 4
need is there. How the judge uses it is part of its design, which is made
with the maintainer.
What follows from it is a reading, to confirm:
- gate 2 (byte-exact round trip) and gate 4 (semantic mutation) of
  the judge need a writer. Until there is one, the judge has gates 1
  and 3, and says in its report that the two others were not run;
- what gate 4 was there to catch, a length or a checksum that is
  hard-coded, is looked for by reading: a relation is kept when it
  holds on every sample, held-out ones included;
- an operator of 8.0 verifies a change by a parse alone;
- the thresholds of M0 and M1 that count round trips are not asked;
- the model keeps what a writer will need (relations, checksums, the
  level of a layer): nothing of step 3 is undone.
