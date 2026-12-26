# Goal, prior art, vocabulary

What trame is for, what it is not, what its words mean.

## 1. Goal

Build a Rust tool that discovers the structure of an unknown file format
from **one or several sample files**, without the program that reads them.
The format may be binary or text: a YAML or JSON document, C source or a
Kaitai description itself must be inferable (section 5.5).

Output, for a given input:

1. the best few candidate structures, as typed trees;
2. a per-byte confidence map (sure, disputed, unknown);
3. a parser **and** a serializer for the best structure, verified byte for byte;
4. the most useful next piece of evidence to ask the user for.

Decisions of the maintainer (2026-12-26): a search gives candidates, not one
candidate (section 8). What is shown of them shows only what is possible: a
format that is impossible (section 8.0) is not shown. And what gives them
their order is a scorer with several criteria, rather than a judge
(section 6).

The research bet of this project is specific, and the code must be able to
prove or refute it:

> Base engines (exact, statistical, pattern-based) produce typed blocks.
> A population of whole-file structures recombines them. Each individual
> carries the statistics of its blocks, inherits them through crossover, and
> only re-analyses what changed. Crossover is deterministic and picks, zone by
> zone, the better block of the two parents. Mutations are driven by detectors
> aimed at the worst-explained bytes. No operator proposes an impossible
> structure: a child is verified before it exists.

**Order of work.** Before any inference, trame must be able to *represent*
existing formats: load a description of a known format and parse real files
with it (section 5, milestone M0). A search cannot find what the language
cannot express. Writing files back comes later, once reading is fast (section
11.1).

**A product on the way.** Representing a format and compiling every construct
gives, before any inference, an optimised native parser from the description
of a known format (section 5.9). It is secondary: it comes out of M0 and does
not change the order of work.

The bet is **not** assumed true. Published evidence supports searching over
whole structures instead of assembling greedily; nothing shows that evolution
beats a well-tuned tree search. So the evolutionary layer must beat two
references at equal compute: a greedy assembly and a tree search (beam or
MCTS). If it does not, it is removed and the project keeps the engines, the
judge, the tree search and the benchmark. Make that comparison one command.

## 2. Prior art to know

- **BinaryInferno** (NDSS 2023): ensemble of detectors, conflicts settled by
  an integration step. Needs aligned messages. Reported GPL-3.0: do not copy
  code, re-implement from the paper.
- **BitInfer** (COMPSAC 2025): NSGA-II choosing among detector hypotheses,
  bit level. Closest prior art to the evolutionary layer.
- **PVParser** (CCS 2026): MCTS over whole-payload segmentations, with an
  ablation where greedy inference is far worse. It uses outside reference
  values, which we do not have.
- **DP-Reverser** (USENIX Security 2022): genetic programming for field
  formulas. **Labell et al.** (PLAS 2020): checksum synthesis.
- **codecforge**, **Cweex**, **autostruct** (2026): heuristic tools with
  Kaitai export. codecforge has a byte-exact round trip and an anti-cheat
  oracle worth copying in spirit.

Not found in prior work, and therefore what the ablations must justify:
zone-wise deterministic crossover on format trees, inherited per-block
statistics, lexicase over file zones, a judge that charges trials to the
lineage.

## 3. Non-goals

- No dynamic analysis of a reader program (taint tracking, fuzzing).
- No decryption, no custom decompression beyond trying standard codecs.
- No GUI. A CLI, a JSON report and a static HTML map are enough.
- No LLM and no neural network before milestone M10. When they come, they
  propose; they never judge. A learned value may steer a search (section
  12.1); acceptance and ranking stay with the judge.
- No Kaitai code, tool, runtime or dependency. Do not embed or link the Kaitai
  compiler (GPL). Reading and emitting `.ksy` files with our own code is
  fine, in the crate `trame-ksy` and nowhere else.

## 4. Vocabulary

| Term | Meaning |
|---|---|
| **View** | A byte slice under analysis: a whole file, a record, the output of a layer. |
| **Node** | One element of a structure tree (section 5). |
| **Block** | A subtree plus its statistics. The unit that engines produce and that crossover exchanges. |
| **Individual** | A whole-file structure: one tree covering every byte of every sample. |
| **Record** | One item of a `Repeat` or `Chain`. Records exist only relative to an individual. |
| **Window** | A fixed byte range of a sample, set once per run and identical for all individuals. The unit of comparison between individuals. |
| **Stats** | Per-node measurements: bytes covered, bits spent, bits saved, support, violations, trials. |
| **Ledger** | The count of hypotheses tested to obtain each block, summed along a lineage. |
| **Judge** | The only component allowed to rank individuals (section 6). |
| **Layer** | A node that turns the bytes it covers into another view, or into a tree of views, and back (section 5.6). |
| **Composite** | A named structure built from base nodes and from other composites (section 5.7). |
| **Valid** | Well-formed, parsing every sample to its last byte and writing it back identically (gates 1 and 2 of section 6.1). |
| **Move** | One change to a structure, verified before it is proposed (section 8.0). What tree search expands and what a mutation applies. |
