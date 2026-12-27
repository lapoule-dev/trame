# trame — the brief

The specification of trame and every decision taken on it, as a tree: one page
for each subject. Read the pages that your task is about, and no others.

- What holds is in the page of its subject. *To confirm* marks what was
  chosen while building, and that the maintainer has not looked at.
- Sections and points keep the numbers they had when the brief was one file,
  since the code and the reports name them:
  `grep -rnE "^## (Point 88|5\.8)" brief` finds them. What is new takes no
  number.
- A page says what holds now, not how it came to be: what changes is written
  again in its place. One that passes 20 kB is cut in two.

## The tree

- [goal.md](brief/goal.md): what trame is for, what it is not, what its words mean (sections 1, 2, 3, 4).

### What a format is said with

- [representation/grammar.md](brief/representation/grammar.md): Kaitai's grammar enriched, the fragment that search uses, the study of what it can say (section 5; point 12).
- [representation/model.md](brief/representation/model.md): what the typed model keeps, its hash, its stored form, its enrichments, what each type depends on (points 21, 32, 34, 39, 40, 55).
- [representation/checks.md](brief/representation/checks.md): what cannot mean anything, and the bound on the work of finding it (points 43, 61, 67, 68, 72).
- [representation/text.md](brief/representation/text.md): YAML, JSON, C source: their syntaxes and the data they write (section 5.5; points 5, 53, 102).
- [representation/layers.md](brief/representation/layers.md): bytes that are encoded in others, and the codecs that read them (section 5.6; points 47, 69).
- [representation/composites.md](brief/representation/composites.md): nodes built of others, and the types that they take (section 5.7; points 6, 45, 60).

### Reading what Kaitai describes

- [kaitai/constructs.md](brief/kaitai/constructs.md): what is read, what is left, what is refused, in the descriptions of the gallery and beyond (points 81, 88, 94, 98, 99, 105).
- [kaitai/suite.md](brief/kaitai/suite.md): its repositories as the ground truth, and the judge of its tests (points 44, 46, 49, 62, 64).
- [kaitai/expressions.md](brief/kaitai/expressions.md): casts, sizes known before reading, what is asked for and what is not (points 28, 42, 59, 93, 96, 97).
- [kaitai/numbers.md](brief/kaitai/numbers.md): where a plan and Kaitai differ, divisions, floats, eight bytes without a sign (points 22, 30, 79, 80, 87, 90).
- [kaitai/strings.md](brief/kaitai/strings.md): what they are asked for, compared, and kept as values (points 31, 75, 78, 91, 103).
- [kaitai/encodings.md](brief/kaitai/encodings.md): how a string is cut and decoded (points 50, 71, 89).
- [kaitai/arrays.md](brief/kaitai/arrays.md): arrays as values, and what they are asked for as a whole (points 38, 54, 76, 107).
- [kaitai/structures.md](brief/kaitai/structures.md): navigation, parents, `valid`, and what one structure hands to another (points 24, 58, 66, 73).
- [kaitai/choices.md](brief/kaitai/choices.md): choices of types as values, parameters of any type.
- [kaitai/instances.md](brief/kaitai/instances.md): when they are read, when they are left out, what asks for them (points 23, 36, 52, 56, 77, 104, 111, 112).
- [kaitai/streams.md](brief/kaitai/streams.md): instances with no position, reading from one stream to another (points 65, 92, 100, 108).
- [kaitai/bits.md](brief/kaitai/bits.md): bit fields wherever they stand (points 25, 51).
- [kaitai/functions.md](brief/kaitai/functions.md): `process`, opaque types, and what a function is handed (points 57, 84, 95, 106).

### Running it

- [engine/execution.md](brief/engine/execution.md): the reference engine, the compiled one, when each runs (section 5.8; points 8, 15, 114).
- [engine/units.md](brief/engine/units.md): what is compiled apart, when, kept where, and exchanged how (points 9, 13, 14, 18, 19, 20, 37).
- [engine/runs.md](brief/engine/runs.md): the work of a run and of the lowering, the limits of a plan, where a run stopped (points 41, 48, 70, 74).
- [engine/optimiser.md](brief/engine/optimiser.md): what makes a plan cheaper before it runs, and what the search needs of it (section 5.11).
- [engine/writing.md](brief/engine/writing.md): how a file is written back with other values, with elements that come and go, and by compiled code (section 5.10).
- [engine/distribution.md](brief/engine/distribution.md): units of work, processes and hosts (points 7, 109).

### A parser from a description

- [product/parser.md](brief/product/parser.md): the library and the command (section 5.9; points 16, 17, 27, 85).
- [product/data.md](brief/product/data.md): the data as JSON and in memory (points 26, 86, 101, 115 to 117, 119).
- [product/parquet.md](brief/product/parquet.md): a selective reader (section 11.2; point 83).

### The rest

- [formats.md](brief/formats.md): the known formats in one graph, from any file down to each, and why an arrow stands; what describing ours to the end showed (point 126).
- [corpus.md](brief/corpus.md): the files of tests by type, their manifest, how they are read (section 9; points 33, 35, 63); a battery of generated formats (point 135).
- [research/README.md](research/README.md): the research that comes before the design of the judge: theorems to check again, hypotheses, metrics.
- [judge.md](brief/judge.md): gates, cost in bits, relations, held-out records, null inputs; designed with the maintainer in [design/judge.md](design/judge.md) (section 6; points 11, 110); a first scorer (point 129), what the score has to weigh (point 132), its calibration and a distance between formats (point 133), the hypotheses that are tried (point 137).
- [search.md](brief/search.md): base engines, only the possible is proposed, evolution, budgets, distribution of the search (sections 7, 8; point 10); a first search, tried on JPEG files (point 130), and what it is asked next (point 134).
- [proposer.md](brief/proposer.md): after M10, search in the style of AlphaGo included (section 12).
- [plan.md](brief/plan.md): what comes first, the two phases, what is given back to Kaitai (section 11; points 29, 82).
- [repository.md](brief/repository.md): workspace, engineering rules, how it is made better to work in (sections 10, 13; point 113).
- [open.md](brief/open.md): decisions that nobody else can take (points 1, 2, 3, 4, 131).
- [decisions.md](brief/decisions.md): one line for each decision of the maintainer, and the page that holds it.
- [references.md](brief/references.md): papers and specifications (section 15).
