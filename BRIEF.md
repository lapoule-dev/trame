# trame — brief for Claude Code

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

## 5. Representation first

Nothing about inference is written before existing formats can be
represented, parsed and rewritten. This also decides what the search space is.

### 5.1 Candidate: Kaitai Struct

`.ksy` is the obvious candidate: a declarative YAML language with a public
gallery of descriptions of real formats. Per its user guide it offers
sequences, nested and parameterised types, enums, bit-sized integers,
`size` / `size-eos` / `terminator`, repetition (`eos`, `expr`, `until`),
`switch-on`, `instances` at computed positions and in other streams,
`contents` and `valid` checks, `process` routines, and an expression language
with arithmetic, bitwise, comparison and ternary operators. Its compiler
ignores keys that start with `-`, so extra metadata can live in a valid file.

Expected gaps for our purpose, to confirm or refute in M0:

- **Relations are implicit.** `size: len` tells a reader how to use a length;
  it does not state that `len` is *derived* from the payload. Writing and the
  semantic-mutation gate need the relation stated.
- **No checksum declaration** or verification was found in the language.
- **Writing.** Upstream serialization is reported for some targets only. We
  need our own, in Rust, at run time.
- **Too large for search.** The expression language is far wider than what a
  search should explore.
- **No place for evidence**: support, cost, trials, confidence.
- **Licence.** The reference compiler is GPL. Write our own reader; each
  gallery description carries its own licence, to be recorded.

### 5.2 Decision: Kaitai's grammar, enriched

trame adopts the **grammar** of Kaitai Struct, meaning its constructs and
their semantics, as the base of its own structure language. It does **not**
adopt the `.ksy` file format as its representation.

- **A native model.** The language is a typed Rust model of Kaitai's
  constructs: types with `seq` and `instances`, parameters, enums, primitive
  and bit-sized types, sizes and terminators, the three kinds of repetition,
  `switch-on`, substreams, `process`, `contents` and `valid`, and the
  expression language with `_root`, `_parent` and `_io`. How a construct
  behaves is taken from the public documentation, then from the test
  suite, and where both are silent from the code of Kaitai: read, and
  not ported (decisions of the maintainer, 2026-12-22 for bit fields,
  2026-12-23 for every construct). No line of it is copied or
  translated: its compiler is under the GPL.
- **Complete.** What Kaitai implements and its descriptions use is
  implemented in trame, whether it is documented or not: the aim is that
  whatever a description does with Kaitai, it does with trame (decision
  of the maintainer, 2026-12-23).
- **Instances.** Kaitai reads an instance when it is asked for. A plan
  reads them all, since it must say which field covers every byte. An
  instance that cannot be read does not fail the file: it is left out and
  told, and the file matches (decision of the maintainer, 2026-12-22). A
  value of it that an expression needs is no match where the value is
  looked for, as in Kaitai. How it is told is a reading to confirm
  (section 14, point 52): the library gives the list beside the data, and
  the command says it on standard error.
- **Enriched.** First-class constructs that Kaitai lacks are added to the
  grammar itself, not bolted on as comments:
  - derived fields with an explicit relation (`len_of`, `count_of`,
    `offset_of`, arithmetic);
  - checksums over a declared region;
  - explicit `Opaque` regions;
  - text: delimited, nested and line-oriented content (section 5.5);
  - layers (section 5.6) and composite nodes (section 5.7);
  - two-way semantics: every construct must serialize as well as parse;
  - evidence on every node: support, cost, trials, confidence.
- **Kaitai's own definitions are the ground truth.** Its two public
  repositories, the gallery of formats and its test suite, are git
  submodules of this repository under `kaitai/`, pinned at a revision:
  nothing of them is copied (decision of the maintainer, 2026-12-22). Every
  definition they hold is to be read and lowered, and where the test suite
  states the values a parser must find in given bytes, trame must find
  them. They are used as data: definitions, bytes, values.
- **`.ksy` is a doorway.** An importer loads gallery descriptions, which give
  ground truth for M0 and the benchmark. An exporter comes later for
  interoperability and is lossy: enrichments are dropped, or carried in
  `-`-prefixed keys that Kaitai tools ignore. Both live in the crate
  `trame-ksy`, the only place where Kaitai is accepted. Everywhere else there
  is no Kaitai code, tool, runtime, file format or dependency, and
  `trame-core` does not read `.ksy` files.
- **Own syntax.** trame stores structures in its own versioned form, chosen
  in M0 (a serialisation of the model is enough to start).
- **Wide representation, narrow search.** The grammar can represent far more
  than search is allowed to generate. Search works in the fragment of 5.3,
  which grows only when the benchmark requires it.

M0 checks that the grammar, as modelled, represents the chosen real formats,
and lists exactly which enrichments were needed.

### 5.3 Search fragment

This is the part of the grammar that search may generate. In Kaitai terms:
`Seq` is `seq`; `Repeat` is `repeat`; `Switch` is `switch-on`; `Field` is a
primitive type; `Magic` is `contents`; `At` is an instance with `pos`;
`Layer` generalises `process`. `Chain`, `Derived`, `Opaque`, `Composite` and
the evidence are enrichments.

A structure is a typed tree. Every node is addressed relative to its parent,
never by absolute file offset, so a subtree stays meaningful when moved or
swapped.

```
Seq(children)                      fixed order
Repeat(child, count)               count = Fixed(n) | UntilEnd | FromField(expr)
Chain(header, len_expr)            blocks that each give the distance to the next
Switch(tag_field, variants)        variant chosen by a tag value
Field(kind)                        u8..u64 / i8..i64 (LE or BE), f32, f64,
                                   bytes(n), cstring, utf16, timestamp(kind)
Magic(bytes)                       constant
Derived(field, expr)               value computed from the structure:
                                   len_of, count_of, offset_of, crc_of, arithmetic
At(offset_expr, child)             child located through a pointer
Layer(codec, child)                base64, hex, zlib, gzip, deflate, lz4, zstd, JSON,
                                   YAML; child describes the output (section 5.6)
Composite(name, args)              a named structure from the library (section 5.7)
Opaque(len_expr)                   explicitly unexplained bytes
```

`expr` is a small exact integer language over fields and structural
quantities: `+ - * / % << >> &`, `align(x, n)`, constants.

Requirements:

- A structure both **parses** and **serializes**.
- On serialization, `Derived` fields are recomputed from the structure.
- Every node has a stable content hash (structure only, no data).
- Each node declares its **dependencies**: the nodes whose value decides where
  it starts, how long it is, or how often it repeats.

Keep the search fragment small. Add a construct to it only when a benchmark
format cannot be found without it. Whether bit-sized fields are needed is decided by M0.

### 5.4 Sufficiency study (milestone M0)

1. Model the grammar in Rust, then write a `.ksy` importer and an
   **execution engine** (section 5.8): it takes a description at run time,
   parses a file into our tree, tells for every byte which field covers it,
   and writes the file back.
2. Pick about 40 gallery formats for variety, with real files: chunked
   (PNG, RIFF), pointer-based (ZIP, ELF, TIFF), tag-length-value, fixed
   records (pcap, DBF), bit fields (GIF), compressed parts, nested containers.
3. For each format record: does our interpreter parse it fully; which
   constructs it uses; does it round-trip byte for byte; which enrichments
   were needed (relations, checksums, anything else), and can the
   expression language state them.
4. Count construct usage over the **whole** gallery (static scan of all
   descriptions) to know what the model must cover first.
5. Write the report: coverage table, missing constructs by frequency, and a
   recommendation among (a) the grammar plus the listed enrichments is
   enough, (b) some Kaitai constructs do not fit two-way semantics and must
   be redesigned, (c) another base grammar is needed.

By-product: per-byte labels on real files, which are the real half of the
benchmark and later training data.

### 5.5 Text

Text is in scope. Any file must be inferable, text included: YAML, JSON, C
source, a Kaitai description itself. The structure language therefore
describes delimited, nested and line-oriented text as well as binary layouts.

### 5.6 Layers

A layer is a node of the grammar that turns the bytes it covers into
something else, which is described in turn, and back again.

- Byte codecs (base64, hex, gzip, zlib, ...) give another byte view.
- Syntaxes (JSON, YAML) give a tree whose leaves are views.
- A layer can sit above or below any other node, as an overlay or an
  underlay: base64 in a JSON string, JSON inside gzip, a binary record inside
  base64.
- The engine finds layers and explores what they contain on its own, at any
  node and to any depth.

Like every construct, a layer serializes as well as it parses. Decoding
discards things: compression settings, non-canonical base64, the whitespace
and comments of a syntax. Each use of a layer therefore works at one of three
levels:

1. **Exact.** Encoding again with a few recorded parameters gives the
   original bytes: compression level and window, base64 alphabet, padding and
   line width.
2. **Lossless tree.** For a syntax, the tree keeps whitespace, comments and
   the raw text of scalars, so writing it back is exact by construction.
3. **Frozen.** No set of parameters gives the bytes back. The original bytes
   are kept and written back while the content is unchanged; changed content
   is encoded with default parameters. Confidence is capped.

What a layer has to keep is paid for in bits, so the judge prefers the first
level that works. Under a frozen layer, gate 4 compares the decoded content,
not the bytes.

**Where codecs come from.** Decision of the maintainer (2026-12-22): it
depends on the codec. Every codec stands behind one interface, and for each
the implementation is chosen by measure: trame's own when it is the faster,
a proven crate otherwise. Kaitai's `process: zlib` goes through the same
interface. A proven crate is the start; an implementation of trame replaces
it only with the measure that shows it faster, on real data, and the same
bytes out.

The interface is the crate `trame-codec`: a codec is a number, bytes go in,
a buffer of the caller comes out with a bound on what it may hold, and an
error is a kind and a place. The first measure kept a proven crate for each
codec (report of 2026-12-22 on the codecs; section 14, point 47). Both
engines call it to decode the bytes of Kaitai's `process` (section 14,
point 57); layers, which are step 4 of 11.1, are to be decoded the same
way.

### 5.7 Composite nodes

Above the base grammar, composite nodes can be built: named structures made
of base nodes and of other composites, such as a length-prefixed string, a
tag-length-value run or a chunk with its checksum. They are tried on real
data like any other hypothesis.

A composite has parameters. They are values, and types: a
tag-length-value of T, a list of T after its count. Decision of the
maintainer (2026-12-22): types as parameters enter the model before the
engines read composites (step 4 of 11.1), so that the stored form changes
once.

**Reuse.** A sub-structure, a layer or a composite is a named piece of a
structure, identified by its content hash. Search and genetics can reuse it:
refer to it again elsewhere in the same individual, or carry it from one
individual, or from the library, into another (section 8.3). A reuse is a
move: it is verified before it is proposed (8.0). What is used several times
is paid once (6.2).

### 5.8 Execution engine

Structures change at run time, so they cannot be compiled with the program.
They are not walked node by node with name lookups either.

- **Plan.** A structure is lowered to a plan before it runs: names resolved
  to slots, constant sizes folded, runs of fixed-size fields fused under one
  bounds check.
- **A run ends.** Whatever the plan and the bytes, a run takes a bounded
  number of steps and then gives up, with an error of its own: a
  structure that is wrong, or a file made to cost, takes milliseconds
  and not hours. Both engines count the same steps and give up on the
  same plans and bytes. The search runs structures nobody has read on
  files nobody has checked: it needs every one of them to end. As built:
  section 14, point 48.
- **Generated machine code.** The engine compiles a plan to optimised native
  code at run time with Cranelift, a dedicated code-generation crate, rather
  than a generator of our own. Compiled code is cached by node hash.
- **Every construct compiles.** Whatever the grammar can say, from Kaitai or
  from our enrichments, becomes optimised code: base nodes, composites,
  layers above or below any node. A codec the grammar cannot express is a
  call to a kernel. No construct is left to the reference executor alone.
- **Compiled piece by piece.** Code is compiled per piece, not per
  structure. A sub-structure, a layer or a composite is a unit of its own,
  identified by its content hash (5.7), and the program of a structure is
  assembled from the units of its parts. A part that is already compiled,
  in this process or in the shared cache, is not compiled again: its
  intermediate representation or its machine code is reused. The code of a
  unit names nothing outside itself: which units it calls and which fields
  it records are handed to it when a program is put together. So the same
  code serves every structure that holds the part, wherever it stands and
  whatever it is wired to, and a child that differs from its parent by a
  few nodes compiles those nodes only.
- **Compiled by default, in tiers.** Compiled code is how a structure
  normally runs, whatever the size of the corpus. Compiling has a cost,
  which follows the size of the structure, and it is earned back over the
  bytes the structure runs on. So, as a Java virtual machine does, the
  engine may start a structure in the reference executor and compile it
  once the time compiling saves exceeds the time it costs, estimated from
  the size of the structure and from the bytes left to run. A unit found in
  the cache costs nothing to compile and is used at once. No clock is read:
  the reference executor counts what a run asks of it, and constants turn
  those counts and the size of the structure into times, so a structure is
  compiled at the same input on every machine. Both tiers give the same
  result, so the choice changes times and never results (8.4).
- **Native kernels.** Reading, writing and decoding whole columns of each
  primitive are written once, by macro, and compiled ahead of time, so the
  Rust compiler vectorises them. Generated code calls them for bulk work.
  Cranelift does not vectorise by itself, so SIMD comes from these kernels;
  a hand-written vector path is added only on a measured gain.
- **Reference executor.** The same plan also runs in plain Rust, without
  `unsafe`. It is the oracle: generated code must give the same tree, the
  same bytes and the same errors, checked by property tests. It is also the
  first tier, above.
- **Exchange and shared cache.** In a distributed run, compiled programs
  travel between machines, and one compilation cache is shared by all of
  them: what one machine compiled, the others do not compile again. The
  cache is keyed by unit, so machines share the parts that structures have
  in common. What travels is the intermediate representation of the code
  generator. To begin with this is Cranelift's own, CLIF, which Cranelift
  prints and reads back. LLVM IR was the first choice and stays the
  candidate to replace or join it: Cranelift does not emit it, so it needs
  a second code generator.

Both directions are covered: parse and serialize.

**To be studied**, asked by the maintainer (2026-12-24): how functions
prepared on the fly can be transcribed into Cranelift and compiled at run
time. Today a function in Rust, a `process` or an opaque type, is compiled
before trame runs: generated code calls it by its address and knows nothing
of what it does. It is not part of a compiled unit, nor kept, nor sent to
another machine. Code that is already compiled cannot be turned back into
CLIF, so such a function has to come in a form that is read. Three are
known; the order is a proposal to confirm:

1. **As a node of the grammar.** A function on bytes, written with what a
   plan has and what it lacks for this: a loop on bytes, a state, a table, a
   stream that is written. It then has all that a unit has: the reference
   executor beside the compiled code, a hash, a place in the cache, a run
   that ends. The search can make one and change it, such as a checksum or
   a way to decode, and the same form can serve to write files back.
2. **As WebAssembly**, for a function that a person writes in Rust or
   another language: compiled to it, read, and translated to CLIF. The crate
   that did this alone, `cranelift-wasm`, ends at version 0.111 where the
   rest of Cranelift is at 0.139 (crates.io, 2026-12-24); it went on inside
   Wasmtime. The choice is between that dependency and a reader of our own
   for a part of WebAssembly.
3. **As CLIF**, which `cranelift-reader` reads. It is the shortest way and
   the least safe: nothing says that what it does with memory is right, and
   no other engine checks it. It would be for trame's own use.

### 5.9 A parser compiled from a description

Sections 5.2 and 5.8 together give something usable before any inference:
from the description of a known format, an optimised native parser, with no
source to generate and build. It is a secondary product. It comes out of M0,
costs little beyond it, and does not change the order of work.

- **A library first.** Description, structure, plan, program: the program
  is a value in memory that turns bytes into a tree of fields. The plan is
  what is stored and sent (5.8).
- **A command on top.** `trame parse format.ksy file...` prints what the
  file holds as JSON: the tree of fields with the data itself, each number,
  string and run of bytes, not only where it is. The JSON is the same
  whichever engine ran, the reference executor or compiled code. What
  the description computes from the fields is in it too, and an instance
  that cannot be worked out is told on standard error (section 14, point
  86). The command adds no logic of its own.
- **A text in JSON or YAML gives the data itself**: its numbers
  converted and its escapes resolved, as any reader of that syntax gives
  it. A text of another syntax keeps its tree, in which what comes
  several times is an array and not a name that comes back (decision of
  the maintainer, 2026-12-23).
- **Standard output only.** The command writes what it has to say to
  standard output and the reasons of what failed to standard error. It
  has no option that names a file to write: the shell does that.
- **Checking is a command of its own.** Saying only whether a file is what
  the description says builds no data and prints none: it is not an option
  of `parse` (section 14, points 26 and 27).
- **No generated crate.** Rust source generated for each format would be a
  second code generator to keep equal to the engine, and it is what Kaitai's
  own compiler already offers.
- **Open: an object file.** The same code written as an object file with a
  C header would serve other languages without trame at run time (section
  14, point 16).
- **Compared on the values.** The benchmark that the README shows gives
  the actual values, as the parsers beside it do, and not only where they
  are. Writing them as JSON is not in the time (decision of the
  maintainer, 2026-12-23). `cargo bench -p trame-bench --bench values`
  is that benchmark, and
  [`reports/2026-12-24-values.md`](reports/2026-12-24-values.md) its
  report.
- **Measured.** The M0 report says which share of the public descriptions
  compile, ties each failure to a named construct, and gives run times on a
  few formats.

## 6. The judge

Decision of the maintainer (2026-12-24): the judge is the most important
part of the project. Its design is worked out with the maintainer before
any of it is started. What this section says is what that work starts from,
and not a specification to implement. The questions and the proposals are in
[`design/judge.md`](design/judge.md) (section 14, point 110).

One implementation, used by every search. Search code never computes its own
score. The judge is **frozen before any search work starts** (end of M2) and
changes afterwards only through a recorded decision and a re-run of the oracle
test.

### 6.1 Hard gates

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

Gates 2 and 4 need a writer, which comes later (sections 11.1 and 11.3):
what the judge does until then is a reading to confirm (section 14, point
82).

Gates 1 and 2 say what is **possible**. Search never proposes an individual
that fails them (section 8.0); the judge checks them all the same, and a
failure there is a bug in an operator. Gates 3 and 4 catch what is possible
but dishonest: they belong to the judge alone.

### 6.2 Cost in bits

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

### 6.3 Accepting an exact relation

A `Derived` relation found by search is accepted only if it has enough
examples. With `H` candidate expressions tested and a target whose
**empirical** entropy is `h` bits per example, require

`N >= (log2(H) + margin) / h`, with `margin = 4` bits to start.

Use measured entropy, never nominal width: a `u32` that is almost always 0
or 1 supports nothing. Relations on a one-off header rarely pass; they are
kept as low-confidence annotations, not as `Derived` nodes.

### 6.4 Held-out records

Once a `Repeat` or `Chain` yields at least 16 records, a deterministic share
(1 in 5, chosen by hash) is hidden from search. Column models are fitted on
visible records only. The judge reports the cost on hidden records
separately, and the final ranking uses it.

A one-off header has no hidden records. Its confidence is capped and reported
as such.

### 6.5 Confidence

Computed per byte from the weighted agreement of the best individuals, then
calibrated on the benchmark. Never output a raw bit difference as a
probability.

### 6.6 Null inputs

On uniformly random, encrypted or already-compressed input, the expected
answer is a single `Opaque` (or a `Layer` when a standard codec really
decodes it). Any other structure is a false positive.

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

### 8.0 Only the possible is proposed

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

### 8.1 R0 — greedy assembly

Run all engines, keep the consistent set of blocks with the lowest cost,
recurse into the views they create, stop when nothing improves.

### 8.2 R1 — tree search

A beam search over partial structures read left to right, then an MCTS
variant with the judge's cost on a completed rollout as reward. Once a
partial structure has decoded a length, what follows is determined: exploit
that. Expansions are moves (8.0): only legal continuations are generated.
This is the reference that evolution must beat.

Write R1 against a small game interface: a state, its legal moves, applying a
move, and the outcome of a finished game. MCTS runs on it now; a learned
search can run on the same game later (section 12.1).

### 8.3 Evolution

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

### 8.4 Budgets and determinism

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

How this is read, and what it asks for, is in section 14, point 109.

### 8.5 Comparing searches

Always at equal budget, with at least **10 seeds**, on formats unseen during
development, and with a random-restart baseline. Rankings of search
strategies are known to flip with budget and seed count: report several
budgets, never a single run.

## 9. Benchmark first

Nothing in sections 7 and 8 is written before M0 is accepted and the
benchmark exists.

- **Synthetic generator.** Random formats from the language of section 5, with
  controllable difficulty: nesting depth, variable-length fields, pointers,
  checksums, layers (compressed or encoded payloads), tag-dependent variants.
  About 20 families.
  For every sample it emits the bytes, the structure tree, and **per-byte
  labels**: field boundary, field kind, role (magic, length, count, offset,
  checksum, payload, padding) and the list of relations. These labels are the
  future training set of the learned proposer; produce them from day one.
- **Real formats.** About 30 formats with public descriptions and real files
  (for example PNG, GIF, BMP, WAV, ZIP, pcap, game archives). Prefer less
  famous ones. Ground truth comes from the M0 interpreter, cross-checked on a few
  files against the reference Kaitai tools run outside this code base. Record the licence of every description and file.
- **Corpus.** One dataset partitioned by file type, mixing text files, C
  sources, known binary formats, video, borderline cases and invented
  formats. The files live in a store outside git; git holds the manifest:
  for each file its type, the repository and the commit it comes from, its
  path there, the licence its source states, its size and its hash. A
  command fetches the files into the store and checks them against the
  manifest; a file is in the store under its type and its hash.
- **Null inputs.** 1,000 files: uniform random, encrypted, compressed.
- **Regimes.** Each format is run with 1 sample and with 5 samples.
- **Split.** A development set and a sealed test set, split **by format
  family**, not by file. Tuning on the sealed set is forbidden; opening it is
  logged.

Metrics:

- field-boundary precision, recall and F1;
- share of fields recovered exactly;
- relations recovered (lengths, counts, pointers, checksums), and the rate of
  false relations on random fields;
- false structure on null inputs;
- calibration of confidence;
- bytes evaluated to reach the result.

## 10. Workspace

```
crates/
  trame-core        views, structure language (Kaitai's grammar, enriched),
                    parse and serialize, hashing
  trame-jit         plans compiled to machine code: the only crate that
                    generates code and calls it
  trame-ksy         the only crate that knows .ksy: importer, later exporter
  trame-judge       gates, costs, ledger, held-out records, confidence
  trame-engines     exact, statistical and pattern engines
  trame-relations   exact expression search, checksum search
  trame-search      greedy, beam, MCTS, evolution, bandit, islands
  trame-bench       generator, labels, ground truth, metrics, runner
  trame-cli         parse, analyse, bench, explain, export
reports/            one dated Markdown report per milestone, with numbers
```

`trame-core` and `trame-judge` have no dependency on search code.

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

### 11.1 Two phases

Decision of the maintainer (2026-12-22): the representation and its engines
are finished first; discovery comes second.

Decision of the maintainer (2026-12-23): writing files back is not needed
now, nor for discovery. It will be done later. It was step 5 of phase 1: it
then came after phase 2. The decision of the next day puts it after the
optimised cores and before discovery (11.3).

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

### 11.2 A demonstration: a selective reader of Parquet

Decision of the maintainer (2026-12-23): once all of Kaitai is implemented,
trame is used, as a demonstration, to build an extractor of Parquet files
that takes parameters. The name of a column, the index of a column and the
identifier of a row group are each optional, alone or together, and only the
data they select is extracted. It uses the tools that exist as much as
possible.

What this asks of trame, and what is missing, is in section 14, point 83.

### 11.3 What comes first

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
  productive, for an agent in particular. The order of section 14, point
  113, is accepted, these refactorings are done before what follows, and
  the number of tokens is optimised too.

What follows from them, to confirm: the measure of the pass is the time
for the whole batch, compilation included, against the best parser there is
for each format. Of the four formats, the gallery of Kaitai describes JPEG
and the tags of an MP3 file. A description of its frames and one of the
container of Avro are to be written; the records of an Avro file are
described by the schema in its header, so what reads them is made from it.

### 11.4 What is given back to Kaitai

Decision of the maintainer (2026-12-24): once this whole programme is
finished, and the judge built and tested, with real descriptions of Kaitai
for instance, time is taken for a few pull requests to Kaitai. They carry no
annotation of Claude: the maintainer says that it matters.

The faults found so far, how to see each again and what is known upstream
are in `reports/2026-12-24-kaitai-faults.md`. A fault found later is added
there. Nothing is sent before.

## 12. Learned proposer (M10, not before)

Only if M5 and M6 are conclusive, and the benchmark holds at least 200
labelled instances outside the sealed set.

- **Model.** A byte-level tagger: for each byte, boundary / kind / role, plus
  candidate links between a field and the region it describes. Small enough
  to train on one rented GPU. Works on windows; files are longer than any
  context.
- **Training data.** The generator's labelled samples (unlimited), real files
  labelled through public descriptions, and later the structures the search
  itself validated on unlabelled files (self-training: search improves the
  model, the model speeds up search).
- **Use.** It seeds the initial population and proposes mutations, as one more
  engine. Loose coupling: the model proposes, the search then runs on its
  own. Exact relations stay with the exact engines.
- **Never.** It does not rank individuals and does not enter the judge. A
  next-byte model may later replace the order-0 code for `Opaque`, behind a
  flag, only if the oracle test improves with it.
- **Evaluation.** On format families absent from training, never on new files
  of known formats. Report the result with and without the model at equal
  compute.

An LLM as an additional proposer of blocks comes after this, under the same
rules, with every surprising gain audited for evaluator exploitation.

### 12.1 Search in the style of AlphaGo (after M10, to be refined)

The design leaves room for a search of the AlphaGo and AlphaZero family: a
tree search guided by learned functions and trained on its own games. This is
a direction, not yet a specification.

- **The game.** A state is a valid partial structure. The legal moves are the
  verified moves of section 8.0. A finished game is an individual, and its
  outcome is the judge's cost.
- **Policy.** It says which moves to try first. It replaces no check: a move
  is still verified before it is played.
- **Value.** It estimates the final cost of a partial structure and stands in
  for rollouts in the tree search. It steers; it does not judge. Acceptance
  and the final ranking use the judge's real costs.
- **Training.** Self-play on generated formats, then on structures the search
  validated on unlabelled files. The judge stays frozen: it is the rules of
  the game.
- **Needed now.** Nothing learned. Only that R1 is written against the game
  interface of section 8.2.
- **Evaluation.** As in 8.5 and above: equal compute, format families absent
  from training, with and without the networks, surprising gains audited.
  Budgets are counted in bytes evaluated, so the cost of running the networks
  is converted into that unit at a rate fixed before the comparison.

## 13. Engineering rules

- Rust stable, edition 2024, one Cargo workspace. Licence: MIT.
- `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` green on every PR.
- Small PRs, one concern each, conventional commit titles.
- Every parser and engine is tested on real bytes, not only on synthetic ones.
- A test is written with the behaviour it covers; revert the behaviour once to
  watch the test fail.
- Property tests for the round trip, for cache equivalence, for
  "window costs sum to the total" and for closed operators: from random valid
  parents, each operator returns a valid individual or none (8.0).
- No `unsafe` outside a memory-mapped file reader and the crate that runs
  generated machine code (section 5.8).
- Generated machine code is checked against the reference executor on every
  PR that touches either.
- Parallelism with a work-stealing pool, results independent of thread count.
  Work can also be distributed over machines (section 8.4).
- Never report a number without the command, seed and budget that reproduce it.
- Suspiciously good results are audited before being reported: check for
  leaks from hidden records and for structures that game the cost model.
  Keep a small suite of deliberate cheats that the judge must reject.

## 14. Open decisions

Awaiting the maintainer:

1. After the M0 report: the final list of enrichments, and trame's own
   syntax for stored structures.
2. Which store holds the corpus, the list of real formats, and where each
   file and its licence come from.
3. Priority of the `.ksy` export against a native Rust parser generator.
4. Confirmation of the milestone thresholds.

Readings of decisions already taken, to confirm:

5. **Text and layers (5.5, 5.6).** For a JSON or YAML file, inference means
   recognising the layer and then finding the structure of its tree. trame
   does not rediscover the syntax of JSON from bytes.
6. **Composites (5.7).** Reuse by search requires a composite to be data.
   So a composite is written in the structure language itself, with
   parameters, not in Rust, and adding one needs no change to the engine.
   Composites form a library that engines and search draw from. A layer is
   either built in, when the grammar cannot express it (gzip), or a
   composite.
7. **Distribution (8.4).** A unit of work is a pure function of its explicit
   inputs (structure, view, seed, budget), with no global state, so it can
   be cached by content hash and shipped to another thread or machine.
   Results do not depend on how the work was split.

8. **Execution engine (5.8).** The reference executor is written first,
   since generated code is checked against it.
9. **Exchange (5.8).** The plan is the unit that is portable and checked: it
   is what a machine verifies on arrival, and its content hash is the key of
   the shared cache. CLIF and machine code are values of that cache, valid
   for one version of Cranelift and, for machine code, one kind of
   processor; both are part of the key.

Points raised while implementing, to settle:

10. **Additive costs in meiosis (8.3).** Taking the best of `2^q`
    combinations assumes costs add up per zone. Column models fitted over
    all records of a `Repeat`, and shared sub-structures paid once, break
    that.
11. **Anti-passthrough gate (6.1, gate 3).** It depends on a competing
    individual, so it is not a function of the individual alone.
12. **Round-trip criterion of M0.** It is trivially met unless derived fields
    are really recomputed.
13. **Who may write to the shared cache (5.8).** A plan is checked before it
    runs; code generated elsewhere is not, and it runs with the rights of
    the process. Either only trusted machines write to the cache, or a
    machine compiles again what it receives and compares. On disk, as
    built, the directory is trusted as the program is (point 37).
14. **CLIF between versions (5.8).** Cranelift states no compatibility of
    its text format from one version to the next. Machines of one run must
    use the same version, or fall back to the plan. The same holds for
    what generated code reads besides its arguments: it grows only at its
    end, so code made before finds everything where it was, but code made
    after must not be run by a version that came before.
15. **Vectors in generated code (5.8).** Runs of bytes are read sixteen at a
    time by vector instructions that the generated code holds itself, not
    by a kernel: a call to a kernel measured slower on runs of 16 to 100
    bytes, which is what text is made of (report of 2026-12-22 on run
    times). Kernels remain the plan for decoding whole columns. Cranelift
    generates 128-bit vector code only: wider vectors would come from
    kernels or from a second code generator.

Raised by the decisions on the parser product, tiers and units (5.8, 5.9):

16. **Object file (5.9).** For the maintainer: whether the parser of a
    description is also delivered as an object file with a C header.
17. **Comparison with Kaitai's own parsers (5.9, 3).** Timing a parser
    generated by Kaitai's compiler needs that compiler and its runtime on
    the measuring machine. Nothing of them would be committed or linked.
    To confirm against section 3.
18. **Tier rule (5.8).** Reading to confirm: a structure is compiled when
    the bytes it is expected to run on, times the time saved per byte,
    exceed the cost of compiling, estimated from its size. As implemented,
    it is compiled once the time its runs in the reference executor are
    expected to have taken, plus the time the bytes that are announced
    would take there, reaches the time compiling its units that are not
    compiled yet is expected to take; unannounced, that is within twice
    the better choice. The times are computed from counts. The constants
    come from the report of 2026-12-22 on tiers, seven small files on one
    machine, and are to be fitted again on a corpus. The tier is part of no
    cache key and of no result.

    Raised while measuring the checking command: a plan that has not run
    yet has no pace to go on, so its first input is read by the reference
    executor however large it is. To refine: a first pace worked out from
    the size of the plan.
19. **What a unit is (5.8).** Reading to confirm: a unit is a named piece,
    that is a type, a layer or a composite; the nodes inside it are
    compiled in line. As implemented, it is a rule of a plan, and its key
    is the hash of its own body: two rules that differ only by what they
    call and record are one unit. This key is not the content hash of a
    node (5.3), which also covers what the node holds. A call between
    units goes through a record; a small unit used in a hot loop may later
    be copied into its caller, as a further tier.
20. **Freeing compiled units (5.8).** Search creates units without end, and
    machine code is not freed unit by unit. Units need generations, or a
    limit and an eviction rule. Nothing is removed from the store on disk
    either (point 37).

Raised by the model and the importer (5.2):

21. **What the model keeps (5.2).** Reading to confirm: the model keeps
    structure only. Documentation, the descriptive entries of `meta` and
    `to-string` are dropped on import, so an export will not give them
    back. Names of types and enums are kept as written and are resolved
    when a structure is turned into a plan. The 194 descriptions of the
    gallery are imported (report of 2026-12-22 on the import).

Raised by lowering structures to plans (5.8):

22. **Where a plan and Kaitai differ.** Numbers are 64 bits wide and wrap
    (one of eight bytes without a sign is read as such since point 87);
    every round of a repetition takes at least one byte (no longer of
    one with a count: point 48); a division is by
    a constant power of two; a computed instance is a number whatever its
    `if` says; a field that was not read, under a condition that did not
    hold, is 0 where it is named, where Kaitai stops. To settle for each:
    the engine changes, or a description that depends on it is refused.
23. **Instances read at a position.** Kaitai reads them when asked. The
    plan does not read them and says which. A parser that says which field
    covers every byte must read them all: that needs an operation that
    reads elsewhere and comes back, an order to read them in, and a rule
    for bytes that two of them cover.

    The operation exists (`Op::At`): the body is read from a position, in
    a view with an end, both counted from the start of the input, and the
    plan then goes on from where it stood. It is the one operation that
    reads outside the view it is in, as an instance read in the stream of
    the first type must. Reading to confirm: a field found there is inside
    the field that was being read, so the list of spans is the tree of the
    structure and no longer one of bytes that hold each other. The
    lowering uses it for instances (point 36).
24. **A number out of a rule.** An expression that names a field of a
    structure (`header.len`) is what stops most descriptions of the
    gallery: 77 of 194 (report of 2026-12-22 on the lowering). Either the
    type is written inside the rule that asks, or rules give numbers back.
    Taken for now, to confirm: rules give numbers back. A rule says what it
    gives, worked out where it ends, and a call says which slots take it.
    Writing the type inside the rule that asks would make one piece of
    code for each place a type is used, where section 5.8 wants a piece
    compiled once and used again, and would spend the sixteen slots of the
    asking rule on the numbers of the type it holds. What a rule gives is
    part of its key: asking a type for one more number makes another unit.
    The lowering uses it: a rule gives what any field that reads its type
    is asked for, and each call keeps what its own field is asked for.
25. **Bits and spans.** A plan counts in bytes. The span of a bit field is
    the bytes that hold its bits, so two bit fields of one byte have the
    same span, and which bits are whose is not in the plan. To settle when
    fields are printed and when a structure is priced: a table beside the
    plan that gives the bits of each field, or spans that count in bits.
    Bit fields whose place depends on a value (under a condition,
    repeated, chosen by a value) were refused: they need a position in
    bits at run time. They are lowered (point 51).

    Decided (2026-12-22, section 5.2): how bit fields behave is read
    from the code and the tests of Kaitai, and checked on definitions of
    Kaitai for formats that are tested. Done that way (point 51).

    Decided since (2026-12-23, section 5.2): Kaitai's code is read in the
    same way for every construct on which its documentation and its test
    suite are silent. The readings below that say so are to be settled by
    it.

Raised by the decision on what parsing gives (5.9):

26. **What the JSON holds.** Reading to confirm: a structure is an object,
    a repeated field an array, and a field its value: an integer or a
    float as a number, a string decoded as its encoding says, bytes in
    hexadecimal, a value of an enum by its name with its number. Computed
    instances are there, and so are instances read at a position (point
    23). To settle: integers JSON readers do not keep exactly (beyond
    `2^53`), bytes too long to print, and whether each value comes with
    the bytes it was read from. So that no engine can differ from another,
    the values are worked out from what every engine already gives, the
    fields and where they are, with a table the lowering writes beside the
    plan (how the bytes of each field are read, point 25 included), and a
    test compares the JSON of the engines.

    As built, to confirm: one line of JSON for each file, `null` for a
    file that is not what the description says. An integer is written in
    full whatever its size: a reader that keeps numbers as doubles loses
    the last digits beyond `2^53`, and a string in their place would make
    the type of a field depend on its value. Bytes are written whole. No
    value comes with its place. A field of one bit is `true` or `false`.
    A float that is not finite is a string. Text in an encoding other
    than ASCII, UTF-8, UTF-16 and ISO-8859-1, or not valid in its own, is
    given as its bytes with the name of the encoding (the encodings that
    Kaitai knows are text too since point 89). A field that was
    not read is absent. Instances are not written yet.
27. **The checking command.** Reading to confirm: `trame check format.ksy
    file...` says for each file whether it is what the description says,
    and ends in error if one is not. It may run faster than `parse`: it
    need not record where fields are.

    As built, to confirm: one line for each file, `file: ok, N of M bytes`
    or `file: no`, with the reason on standard error. Both commands end
    with 0 when every file is what the description says, 1 when one is
    not or could not be read, 2 when nothing was run. A description that
    stops before the end of a file still reads it: the line says how far,
    and it is not an error, as in Kaitai. The judge is stricter (6.1).
    It runs the plan without its fields (`Plan::bare`), so it records
    nothing however many fields a file has. A field is one level of
    nesting: at the bound on depth a file may be checked and not parsed.
28. **Sizes known before reading.** Reading to confirm: `x._sizeof`,
    `sizeof<type>` and `_sizeof` are numbers the lowering works out, never
    the engine, as Kaitai's compiler does. Only what is always there and
    always as long has a size: not a field under a condition, repeated a
    number of times that is read, ended by a terminator, or of a type that
    a value chooses, even when every case is as long; not a structure that
    ends inside a byte. A size is worked out through 64 types inside one
    another at most. Since then, a field under a condition counts, and so
    does what ends inside a byte (point 93).
29. **Phase 1 (11.1).** Proposed with the plan and awaiting the maintainer:
    the corpus keeps every format of the gallery for which a file that may
    be used freely exists, rather than the forty of section 5.4; the object
    file of point 16 is in phase 1, last. Decided since (2026-12-22, section
    5.6): a codec is trame's own when measured faster, a proven crate
    otherwise, behind one interface.
30. **Divisions.** Readings to confirm. A plan divides as the evaluator of
    expressions does: the quotient rounded down, the remainder of the sign
    of the divisor; the user guide of Kaitai states the second and not
    the first. A number of a plan never fails: by zero it is 0, and the
    lowest number by -1 wraps. The lowering puts a check before each
    division whose divisor may be zero, so that a file on which Kaitai
    would stop with an error does not match. Where Kaitai leaves a side
    alone (`?:`, `and`, `or`, an instance whose `if` does not hold, the
    later values of `any-of`), the plan works it out and drops it, and
    nothing fails there. A divisor that may be zero, in a value given
    back by a structure or handed to one from above, is refused: Kaitai
    works such a value out only if it is used.
31. **Bytes and strings compared.** A plan keeps numbers: every constant
    of a description has a number, and a field that is compared keeps the
    number of the constant it is, or 0. Readings to confirm: the value
    compared is the one the data gives, up to the terminator, or without
    the padding when there is no terminator (point 50; the first reading
    took the padding off first, and Kaitai's suite says otherwise);
    bytes or a string that were not read, their `if` not holding, are
    equal to no constant, not even the empty one; an empty list `[]` is
    not taken as bytes; a constant that holds the character U+FFFD is
    refused, since a decoder gives it for bytes that are no text.
    Raised while implementing, and corrected since (point 50): a string
    in UTF-16 ended by a terminator was ended at the first zero byte,
    where Kaitai (0.11) ends it at a zero of two bytes.
32. **The content hash of a type (5.3).** As built, to confirm. The hash
    covers what a type reads and every name the data or an expression can
    use: its parameters, its sequence and its instances, in order, with
    the names of fields, instances, parameters and enum labels. It does
    not cover the name of the type, the names of types and enums (a
    reference is written as what it refers to), the types and enums that
    nothing refers to, the imports, or the file a type stands in. So two
    types that differ only by their names, or by where they are declared,
    are one node. What a type inherits (byte order, bit order, encoding)
    is written where it is used; a byte order chosen by a value is
    written with how many types outwards it is chosen, and also for the
    type that declares it, whatever that type reads. Types that refer to
    each other are hashed by the shape of their cycle: each one is
    written with the others numbered in the order it reaches them. An
    enum is its values sorted, unless a label names two of them, and
    then its order is kept. In `sizeof<>` and `.as<>` a name of a number,
    of bits or of a built-in kind is that, whatever types there are. A
    name that names nothing is written as it is. The first line of the
    writing is its version: changing the writing changes every hash, and
    what was cached starts again from nothing. This hash is not the key
    of a unit (point 19), which says how a rule is compiled.
33. **The corpus (9).** As built, to confirm. A type of the corpus is, for
    a format of the Kaitai gallery, the path of its description there. A
    file is taken from a public git repository at a commit, and checked
    by its size and its hash before it enters the store. Its licence is
    what the source states for the file where it does, else for the
    repository; that may not cover a file the repository took from
    elsewhere, and `unstated` says that nothing is stated. One source
    waives all rights in the words of CC0 without naming it, and is
    recorded as CC0. The first files are of the formats that were
    lowered when they were gathered: up to three a format, the small
    ones first. Formats with no file that may be fetched this way stay
    out until one is found (point 29). The corpus then grew to 119
    formats of the gallery, whether their description is lowered or
    not, and to six types of text that are no format of the gallery and
    have no description yet: `text/base64`, `text/c`, `text/csv`,
    `text/json`, `text/plain`, `text/yaml`. Of the gallery, 75
    descriptions have no file: some are no file format (a number, a
    date, a body of a protocol), and for the others none was found that
    states its terms. One file is the log of a test machine, among the
    test data of a forensic tool: it is named here, as every file, and
    not copied.
34. **The stored form of the model (11.1).** As built, to confirm. A
    library is stored whole, in the order of the model, with what the hash
    leaves out: after a version line, one byte says what comes, counts and
    lengths are 8 bytes, the values of an enum 16, little endian. A
    library has one writing, and only that writing is read. An expression
    is stored as the text of its storage form, which has a reader of its
    own: that text writes one pair of parentheses for each operation, more
    than the parser of expressions goes through, so a long sum that was
    read once could not be read again. The form now puts a negative number
    in parentheses when something is applied to it. A float is kept to the
    bit by its text; one that is not finite has no text, and neither the
    parser nor the importer gives one. Writing never fails: a model built
    by hand that could not be read back (types nested more than 64 deep,
    arrays of arrays more than 32, a switch as a case of a switch, an
    expression that reads as another tree) is written to bytes that are
    refused, never read as something else. The bytes read are not
    trusted: no room is made from a length they give. The gate of step 1
    holds on the gallery (report of 2026-12-22 on the model stored); a
    list of what each node depends on was still to give: it is point 39.
    The enrichments of 5.2 have changed the writing, and its version line
    with it: point 40.
35. **Reading the corpus (9).** As built, to confirm. `corpus read` reads
    each file with the description of its type by both engines, compares
    their answers, and their data for a file of at most 1 MiB. It ends
    with 0 when both engines read every file and agree, whether or not a
    file matches its description; a description that is missing or
    refused, an engine that gives up, or data that neither engine writes
    ends it with 1. The report holds no time and no path of the machine.
    A type is compiled once and lowered twice, once for each engine: a
    parser cannot yet share its lowering. Raised by the first reading
    (report of 2026-12-22 on the corpus read): a file that does not match
    is told without the place reached, the field or the reason (bytes
    that differ, the end of the input, a `valid`, a repetition that does
    not move); a switch that takes no case and reads nothing is silent; a
    file read in part does not say which field was the last; a file that
    does not match gives no data at all. Each of the ten files that did
    not match took a change to a description to explain. To do with the
    engines: the furthest place reached, with the field and the reason.
    It is point 41.
36. **Instances read at a position, as lowered (5.2, point 23).** Readings
    to confirm. An instance is read once each time its type is read:
    after the sequence, in declared order, or before the field whose
    expressions first name it, even when the `if` of that field does not
    hold. In the data it comes after the fields of the sequence. Its
    position counts from the start of the stream of its type, or of the
    one `io` names; with no `pos` it is left unread (since point 65,
    read where it stands when it takes no byte). Which instances can
    be written is found by trying, so one that nothing needs and that
    would pass a limit of the plan is left unread without a word of why.
    In an instance read in another stream, `_io` was taken to mean that
    stream in its size and arguments, which was refused, and the stream
    of the type in its `pos` and `if`: Kaitai's suite says that it is
    the stream of the type in a size too, and point 65 follows it. A
    computed instance that names the place in the
    stream keeps the value of its first use before a field. An instance
    with the name of a field is read and cannot be named; the data then
    has that name twice.

    Decided (2026-12-22, section 5.2): an instance that cannot be read is
    left out and told, and the file matches. A plan read every instance
    and failed the file: on the first corpus 15 files that matched no
    longer did, each for an instance that truly cannot be read (report of
    2026-12-22 on the corpus read). Done in the lowering, with no change
    to the engines: point 52 says how, and what is left.

    Raised, to do in the engines. A structure that holds itself, as a
    directory its own entry `.`, is followed to the limit of depth and the
    engines give up: reading everything has no end there, and what to
    read once is to be said. A file with no loop, where each structure
    points twice at the next, doubles the work at each step well before
    that limit: 21 bytes take 1.7 s in the reference engine. A run needs a
    bound on its work, the same in both engines. A long list read through
    instances, sound and with no loop, also ends at the limit of depth.
    The bound is there (point 48): those 21 bytes now take milliseconds.
    A structure that holds itself is now read once, and what is too deep
    of a long list is left out: point 104.
37. **Compiled units on disk (5.8, step 6 of 11.1).** As built, to
    confirm. A store is a directory with one file for each unit: its
    machine code and its tables, under a name that is the hash of the key
    of the unit and of all that made the code (the version of Cranelift,
    the kind of machine and what its processor can do, the settings of
    the compiler, the version of what generated code reads, the version
    of the generated code), with a hash of the content. An entry that is
    damaged or made otherwise is left aside and its unit compiled again.
    Machine code is kept, not CLIF: it is what a process on the same kind
    of machine needs, and it has nothing to resolve since a unit names
    nothing outside itself. Cranelift's own cache of compilations was
    left aside: its key needs the function built first, it has no hash of
    the content, and it brings fourteen crates. Readings: the version of
    the generated code is a number raised by hand, and a test that states
    the hash of the code of known and drawn plans says when; a unit in
    the store counts for 20 µs in the rule of tiers, so it is not "used
    at once" as 5.8 says but after a few small files; opening a store is
    a safe function although it runs code read from disk, as learning a
    unit from its text already is; what is learnt from a text is neither
    read from the store nor written to it; a write that fails does not
    fail the compilation; nothing waits for the disk, so an entry cut
    short by a loss of power is damage.

    For the maintainer: where the directory is by default, and whether
    the commands use it without being asked. As built no command does.
    And point 13 as it stands on disk: whoever can write to the directory
    runs code in the process.

    Still to do in step 6: the cache over the network, removing entries
    (point 20), the rule of tiers on a first input (point 18), the object
    file if kept (point 16).
38. **Arrays as values, as lowered (5.2).** Readings to confirm. A plan
    keeps where an array starts and how many elements it has, and reads
    again from its bytes an element that an expression names; the last
    one read and the one before the element being read are not read
    again. An array that is not read, its `if` not holding, has no
    element and its number is 0, where Kaitai stops with an error. In
    `repeat-until` and in a check, the element just read already counts
    in the number and is the last one; in its own size and arguments it
    does not: this was taken from what is remembered of Kaitai's
    generated code, and is to be checked against its documentation. An
    element of an array of the structure above, with an index that is
    not a constant, needs that structure to be of one type. A first, a
    last or a constant element of the array of another structure is
    worked out by that structure each time it is read, used or not. An
    element that is not there fails only where Kaitai looks for it: a
    value handed from one structure to another carries whether it is
    there. An array that is an instance and is named only in a branch
    that is not taken is read all the same, as any instance (point 36).

    Raised. Reading again costs: each element of an array whose elements
    have no one size, named in turn, costs the square of the length, and
    arrays whose elements name each other multiply that; only the case
    with no end is refused. The rule that every round of a repetition
    moves forward stops sound files, an Ogg page with a segment of
    length 0, an `rpm` with empty elements: with a bound on the work of a
    run (point 36), a counted repetition could let a round read nothing.
    It does (point 48).
    One description needs 18 numbers kept where a rule has 16 slots
    (`MAX_SLOTS`; more since point 70). A computed instance that names the place in the stream
    and is an argument of the elements of an array that is an instance
    is worked out again for each element, where Kaitai would keep its
    first value: seen in the code, with no case that fails.
39. **What a type depends on (5.3, step 1 of 11.1).** As built, to
    confirm. For each type: every type and enum it names, resolved, with
    what makes the reference; the names that name nothing; what it takes
    from outside itself; the cycle it is in, if any; all it reaches.
    Readings: a type with parameters is not read alone; `_root` in the
    first type of a description is its own and does not count, `_parent`
    there does; `x._root` counts as `_root`, `x._parent` does not count
    as `_parent`; what is inherited counts only where it is used (a
    number of more than one byte with no order of its own, bits, a
    string with no encoding); a reference made by a byte order chosen by
    value belongs to the type that declares the choice. With the 194
    descriptions of the gallery stored, hashed alike once read back
    (point 34), and no name left that names nothing, the gate of step 1
    holds and its three parts are there. With the enrichments (point 40),
    the settings of a layer and the expressions of a relation are read
    like any other; a composite is a reference to the description that
    has its hash, and one whose hash no description has is listed with
    the names that name nothing.
40. **The enrichments in the model (5.2, step 3 of 11.1).** As built, to
    confirm. Each enrichment of 5.2 is a node of the model, stored and
    hashed. The stored form took the version line `trame model 2`, and
    version 1 was refused by name; it is `trame model 3` since
    composites take types (point 45). A structure that uses no enrichment
    has the hash it had. The lowering refuses each by a name of its own
    (`enrich/relation`, `enrich/checksum`, `enrich/opaque`,
    `enrich/text`, `enrich/layer`, `enrich/composite`): nothing of them
    was read then, which is step 4. Text and composites are read since
    (point 53); the four others are still refused by name. Readings:
    - **Relations and checksums.** A relation stands on the field whose
      value follows from the structure. It says what is measured (the
      length of a region, the count of a repeated field, the offset of a
      field, a checksum over a region) and gives the value as an
      ordinary expression, where `_[i]` is the i-th thing measured. A
      checksum is one more thing measured, so its complement or its low
      bits are said by that expression. Rounding up to a multiple is
      written with the operations expressions have. A region goes from
      the start of one field to the end of another and holds no
      position. A field is named by an expression (`_parent.data`,
      `entries[_index]`). An offset is counted from the start of the
      stream the field stands in, as `pos` is. A checksum over a region
      that holds the checksum itself (IPv4, tar) cannot be said yet.
    - **Opaque.** A kind of content of its own, not a field that holds
      bytes; how far it goes is said by the extent of its field.
    - **Text.** Four nodes and one repetition are added to what a type
      says: the longest run of a class of bytes, the first alternative
      that reads, reading ahead without moving, reading nothing where
      something fails, and as many as read with a minimum. What comes
      one after the other stays a type, and what nests goes through a
      type that refers to itself. An alternative whose `if` does not
      hold is passed over. What is read ahead can be used and is no
      part of the data. In one field text holds text 32 deep at most:
      the store refuses more; the hash and the list of dependencies
      take any depth, and do not recurse as deep.
    - **Layers.** A list on the field, the outer one first, undone
      after Kaitai's `process`, which stays what it is: `process: zlib`
      and a zlib layer hash differently. A layer is a codec and its
      level of round trip: exact with its settings, lossless tree, or
      frozen. A setting has a value the structure states, or is
      recorded with each file. The alphabet of base64 belongs to the
      codec, since decoding needs it; padding and line width are
      settings. Under JSON or YAML, `_io` is the tree and `_io["key"]`
      a leaf with its escapes undone. JSON and YAML as layers name the
      syntax, and do not point to the text structures written in the
      model.
    - **Composites.** A composite is a description of the library, used
      by its content hash: a use hashes as a use of the same type
      written in place does. Only the first type of a description is a
      composite, and it takes nothing from around a use but its
      arguments. Changing a composite changes its hash, so its uses
      must follow.
    - **Evidence.** Support, cost in 1/65 536 of a bit, trials, and a
      confidence in ten-thousandths, absent before it is calibrated. It
      stands on a type, a field, a computed instance, a relation and a
      layer; parameters, enums and what a relation measures carry none.
      It is stored and no hash covers it. The lowering does not refuse
      it, where the plan of the step said each enrichment is refused:
      the plan is the same with or without it.

    Known structures are written in the model beside the plans written
    by hand (`model::known`). JSON, YAML and lines are read, by a small
    reader kept in the tests, to the same fields at the same places as
    those plans read them, or not at all where they do not: on the
    samples, on each of their prefixes, and with each byte replaced by a
    few others. A PNG with its lengths, its checksums and its compressed
    data, base64 inside JSON, a composite used twice and a file known in
    part are written, stored and hashed; they have not been run on
    bytes. Not there, and needed by step 4: a check that a relation, a
    region or a setting makes sense (the fields exist and come in order,
    the setting suits the codec), which is point 43; a way to say that a structure of
    unnamed pieces is one string, as a key of JSON is; a stream made of
    several fields, for compressed data cut over several chunks. For
    step 5: a place for the settings and the frozen bytes recorded with
    each file, and an order in which relations that depend on each other
    are worked out. The model takes its classes of bytes from the plans
    (`plan::ByteSet`), which may belong to neither. The gate of step 3
    holds (report of 2026-12-22 on the enrichments).
41. **Where a run stopped, and why (5.4, 9, point 35).** As built, to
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
42. **Casts, as lowered (5.2).** Readings to confirm. The user guide of
    Kaitai Struct says that a cast enforces the type of an expression
    that cannot be inferred, and that a wrong one is an error in most
    languages; it says nothing of numbers.
    - A number cast to an integer type keeps its value. When the type
      cannot hold it (`256.as<u1>`, `-1.as<u4>`) there is no match, only
      where the value is looked for: it is neither cut to the size of the
      type nor kept as it is. Set aside: cutting it, which is what a cast
      does in C and what a reader may expect.
    - `.as<u8>` and `.as<s8>` keep the 64 bits: a plan has numbers of 64
      bits, and a negative one seen as `u8` is the number of the same
      bits. It is compared as that number since point 87.
    - A member asked through a cast of a field that read another type,
      that was left as bytes, or that was not read, is no match, only
      where the member is looked for. This is stricter than a plain
      field that was not read, which is 0.
    - A cast to the only type a field has changes nothing: what was not
      read is 0, as without the cast.
    - A condition or an enum cast to an integer is its number. Refusing
      it would take expressions that know their type.
    - `_parent.as<t>` where several types read this one is lowered: a
      caller of another type says the value is not there. Where no
      reader is a `t`, it is lowered too and fails wherever it is used.

    Refused by name: a cast to `bool`, bits, a float, a string, bytes,
    `struct`, `io`, `any`, an array, a type that is not found, a type
    that the field never reads, and a cast in a computed instance that
    depends on where the stream is.

    Raised. Each choice of types seen through a cast costs a rule one of
    its 16 slots, and one more for each value asked: three descriptions
    of the gallery now stop at that limit, one alone. `java_class` reads
    its constant pool again from the start for each name it looks up: no
    time was measured on a large class. A `long` of that pool is followed
    by an entry of no byte, which the rule of point 38 stops.
43. **What cannot mean anything in the enrichments (5.2, 8.0, point
    40).** As built, to confirm. `model::check` lists, from the structure
    alone, every enrichment that cannot mean anything, with its type,
    its place and what is wrong; a library with none is one an engine
    may be asked to read and a search may propose. Readings:
    - what nests deeper than the stored form keeps is a fault, and then
      the only kind listed for the library: what lies under it shows
      once it is cut;
    - a field that a relation measures is named as `a`, `a[i]`, `a.b`
      through one type or one composite, after `_parent` any number of
      times, or after `_root`. A cast, what a switch or a text holds,
      and a type read with `parent` set are not followed, which is a
      fault of its own. The id of an alternative is no field of the
      type;
    - with `_parent`, every type that reads this one must have the
      field. Set aside: one of them;
    - a region whose ends are named from two bases is a fault even when
      both name one field: it can be written from one base. The order of
      two elements picked by values of the file is not judged;
    - a whole number is a number that is no float, a bit field, even of
      one bit, or a switch whose cases all are. A number written as text, as the
      octal sizes of tar are, is not one: it cannot carry a relation
      yet;
    - an alternative is never reached after one that always reads,
      followed through types, after the same alternative, or when its
      fixed bytes start with those of an earlier one. Classes of bytes
      that overlap are not judged;
    - a repetition to the end of the stream, or as many as read, of what
      never moves forward is a fault. With the depth, it is the one rule
      that touches plain Kaitai;
    - what each codec can be told is one table: padding, line width and
      line end for base64; line width, line end and case for hex;
      effort 0 to 9, memory 1 to 9, strategy 0 to 4 and a window of 9 to
      15 bits for deflate, gzip and zlib, 8 for zlib alone; effort to 12
      for LZ4; effort -131072 to 22 and a window of 10 to 31 bits for
      Zstandard; none for JSON and YAML. The bounds of zlib were tried
      against zlib; those of LZ4 and Zstandard are from their
      documentation as remembered;
    - under a syntax a field holds a type, a composite, or a switch of
      these, with no sequence and no instance but through `io`: bytes or
      an opaque region there are faults, and an empty type says "JSON,
      nothing known inside". A layer over a tree is a fault;
    - a composite may not take `_parent`, a byte order or an encoding
      from around its use: a number or a string in it with none said is
      a fault, listed at each use.

    Left out, each for its reason: something measured and not used, or a
    value that uses nothing measured, which means something and is for
    the judge to price; checksums that depend on each other in a circle
    (the order of relations is step 5); the kind of a value, which needs
    expressions that know their type; `_io["key"]` where the stream is
    no tree; names of types that name nothing, which `model::deps` lists.

    Raised. `Library::define` does not keep a composite equal to a
    description already there: when the first description is a
    placeholder replaced later, as `model::known` writes its structures,
    a composite equal to the placeholder is lost and its use names
    nothing. No known structure is affected; defining should not depend
    on what stands first.
44. **Kaitai's repositories as the ground truth (5.2, step 2 of 11.1).**
    Decided (2026-12-22): they are submodules, and every definition is to
    be parsed. Readings to confirm:
    - "parsed" is read at three levels: the description is imported into
      the model; it is lowered to a plan that both engines run; and the
      values the test suite states for it are found. The first measure
      on the test suite is the report of 2026-12-22 on Kaitai's tests:
      337 of 339 imported, 333 read with their imports, 257 lowered. The
      second: all 339 imported and read with their imports, 263 lowered
      (point 49). The third: 271 lowered (point 50). The fourth: 277
      lowered (point 51), and 178 of the 194 of the gallery; and of the
      320 specifications of the suite 253 pass (point 46). The fifth:
      297 lowered, 180 of the gallery, and 271 specifications pass
      (point 57). The sixth: 303 lowered, 181 of the gallery, and 277
      specifications pass (point 58). With the judge of the suite
      asking from around the description, 280 pass (point 62). The
      seventh: 304 lowered, 181 of the gallery of which 160 leave
      nothing unread, and 282 specifications pass (point 65). The
      eighth: 169 of the gallery leave nothing unread, and 283
      specifications pass (point 66). The ninth: 183 of the gallery
      are lowered, of which 175 leave nothing unread (point 70). The
      tenth: 305 lowered, and 286 specifications pass (point 71). The
      eleventh: 184 of the gallery and 318 lowered, and 300
      specifications pass (point 73). The twelfth: 189 of the
      gallery and 321 lowered, and 304 specifications pass (point
      75);
    - of the test repository, trame's commands use the descriptions, the
      files of bytes and the specifications of expected values. The rest
      is tests written for each language and code of Kaitai's tools:
      read for bit fields as 5.2 says, never run by trame;
    - the submodules are pinned at the revisions the reports used; moving
      one is a change of its own, with the reports made again.

    Raised. Eight descriptions of the suite need what no description
    holds: four name a `process` written outside (code that Kaitai's
    users write in the language they generate), four a type that no
    description defines (`ks-opaque-types`). To settle: such a `process`
    could be a codec the caller gives by name (5.6), and such a type a
    description found by its name; or they are listed and not counted.
    The suite holds 156 descriptions that a parser must refuse. A first
    look: the importer refuses 43 and accepts 113, of which 100 state an
    error, most of a kind trame does not look for: the type of an
    expression (38), a name that names nothing (24), an identifier
    misspelt or given twice (18). To settle: whether refusing them is
    asked of trame, which reads descriptions and does not write them
    (done since, point 94). An import that starts with `/` was looked for
    in one directory, where the suite needs several: done (point 49).
45. **Composites that take types (5.7).** Decided (2026-12-22): types as
    parameters, in the model before the engines read composites. As
    built, to confirm. A composite, the first type of its description,
    declares type parameters by name beside its values; a field of it or
    of a type nested in it holds one (`What::TypeParam`); a use gives one
    thing for each, in order. The stored form is `trame model 3`, and
    versions 1 and 2 are refused by name. A structure without type
    parameters has the hash and the bytes it had, the version line
    aside: the 2 155 types of the gallery keep their hashes. Readings:
    - what may be given is what reads by itself: a type by its name with
      its arguments, a composite by its hash, a number, or a type
      parameter of the composite the use stands in, passed on. Bytes, a
      string, an opaque region, a constant, bits, a switch and text may
      not: a field says how far they go or what they are. Each can be
      given as a type with one field. The model holds anything there,
      and `model::check` refuses the rest;
    - a body names its parameter, and a type of the same name is another
      thing: neither is taken for the other. The hash covers how many
      type parameters a composite has and the place of each use among
      them, not their names, as for the names of types (point 32);
    - what is given is written in the hash as a field would hold it: a
      type counts by its content, under whatever name. Names, byte order
      and expressions in it are those of the type that writes the use. A
      type given may not go past itself by `_parent`: its parent is then
      the composite;
    - a composite with type parameters is not used by its name, even by
      itself: recursion goes through a type nested in it, which sees the
      same parameters. A type may hold itself through a composite it is
      given to (a node that holds a list of nodes): an ordinary cycle. A
      composite cannot be given its own hash, which would change it;
    - an extent, a layer or a `process` on a field that holds a type
      parameter gives the bytes it is read in, a number included;
    - inside a body nothing is known of a type parameter: a relation on
      such a field is not over a whole number, and a name is not
      followed through it. The body is not judged again at each use;
    - composites given types nest to 32 in one field
      (`MAX_TYPE_ARG_DEPTH`): beyond it the store refuses, the check
      says so, and the hash still covers everything, without recursion.

    Left out: a repetition to the end of the stream of a type parameter
    that is given what never moves forward is not seen; `sizeof<T>`,
    `.as<T>` and a value parameter of type T cannot be said. The trap of
    `Library::define` (point 43) is still there. No engine read a
    composite then; the lowering writes them as plans since (point 53).
46. **What Kaitai's test suite says (step 2 of 11.1, point 44).** The
    `suite` command reads each of the 320 specifications with both
    engines and judges its asserts (report of 2026-12-22 on the suite):
    253 pass, 53 are refused by the lowering, 11 are not fully judged,
    3 contradict trame, and the engines never disagree. As built, to
    confirm:
    - what is judged is the data trame writes, the JSON, walked beside
      the model. A computed value was not in it then (point 86): the
      evaluator works it out, and the engines are asked by lowering
      the description again with a field that matches only when the two
      sides are equal, where that can be lowered (120 asserts of 285);
    - an error expected passes when both engines say no match: the
      reason is printed, not compared with the name of Kaitai's error;
    - the command ends with 0 only when nothing trame read is
      contradicted. A refusal and an assert that cannot be judged do not
      count: they are work left to do;
    - a float held in four bytes is compared as four bytes; bytes that
      are not text in the encoding said count as a value found.

    A fault of trame that the suite showed, fixed: an instance of the
    type's own type was read without end (points 36 and 104). Three
    others are fixed: the padding of bytes and strings was cut before
    the terminator was looked for, where Kaitai looks for the terminator
    first, and a string in UTF-16 ended at one zero byte, not at two
    (point 50); a repetition whose element takes no byte was refused
    where Kaitai reads it (point 48). A reading to change: `_root`, in a
    first type that reads itself, is the outermost structure, where for
    trame each is its own root.

    Readings the suite confirms: division rounds down and the remainder
    has the sign of the divisor, by any divisor (point 30); a bit field
    is never signed. Readings it contradicts without a failure: a
    computed instance whose `if` does not hold is nothing for Kaitai,
    and a number for trame (point 22). On a number cast to a type that
    cannot hold it (point 42) the suite is silent.
47. **Codecs (5.6).** Decided (2026-12-22): one interface, trame's own
    codec where it is measured faster, a proven crate otherwise. As
    built in `trame-codec`, to confirm:
    - the crates kept: `base64` (its engine with vector instructions)
      and `faster-hex` for the texts, `zlib-rs` for deflate, zlib and
      gzip, `lz4_flex` for the frames of LZ4, `ruzstd` for Zstandard.
      All are Rust alone, with no C to build; several hold `unsafe` of
      their own, and `trame-codec` itself forbids it. `base64-simd` and
      `hex-simd` were often measured faster still: they are not kept,
      their last release being of December 2022;
    - base64 and hex written by trame are slower than the crates from
      256 bytes on, and as fast or faster on 16 and 57 bytes. They stay
      with the bench and with tests that they give the same bytes. To
      settle: whether texts that short are worth a second path, which
      the decision would call for; the measure was made on a busy
      machine, where a few nanoseconds are not a result;
    - one call reads one stream: a member of gzip, a frame of LZ4 or of
      Zstandard. Bytes after its end are not an error: the count of
      bytes taken is given, and the caller reads on. A frame that says
      it is to be skipped is taken and gives nothing;
    - base64 is decoded with its padding whole or absent, and with bits
      left over that are not zero; line breaks are carriage returns and
      line feeds, anywhere, and an encoder takes no other end of line,
      where the model allows any bytes;
    - no data may come out longer than the bound the caller gives: more
      is an error found before room is made for it;
    - two holes of the crates are closed in `trame-codec`: the checksum
      of Zstandard is compared, and a frame of LZ4 cut between two
      blocks is truncated.

    What the exact level of the round trip (5.6) can and cannot have.
    Base64 and hex are written again the same by any encoder once the
    settings are known. Deflate is written again the same only by the
    encoder that wrote it: `zlib-rs` gave the bytes of zlib 1.3 at
    levels 1 to 9 with the strategies 2 and 3 and at level 0, and those
    of zlib-ng 2.3 at levels 2 to 4 and 7 to 9, on the inputs tried;
    with the default strategy of zlib it does not. LZ4 and Zstandard
    are written again only as this version of their crate writes them,
    and take no setting: the model allows them an effort and a window,
    which their encoders refuse by name. So most compressed layers of
    real files will be frozen, until an encoder that writes as zlib
    does is there. Missing in the model: a line end after the last
    line, which the `base64` command writes, and the name and the date
    of a gzip header.
48. **The work of a run (5.8, points 36 and 38).** As built, to confirm:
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
49. **Every description of the suite, imported (5.2, point 44).** As
    built, to confirm. Kaitai's user guide gives what is followed; where
    it is silent the stricter reading is taken, or the suite decides:
    - **Escapes** of a string in double quotes are those of the guide
      (section 6.1): eight letters, the two quotes, the backslash, a
      number in octal of one to three digits, `\u` with four hexadecimal
      digits exactly. Silent, and refused: an octal number above
      `\177`, a `\u` that is half of a surrogate pair, any other
      escape;
    - **A string with values inside it**, `f"abc={x}"`. The guide says
      nothing of it; the suite expects seven values, which the
      evaluator gives. It is a node of the expression tree, its parts in
      order. Chosen: only `f` against a double quote starts one; a value
      written as a literal string is text, so that a string has one
      tree; a brace of the text is written as an escape; an integer is
      put in as decimal and a string as it is, anything else is an error
      of type. The lowering refuses it by name: no engine works one out
      yet;
    - **Directories of imports.** An import that starts with `/` is
      looked for in several directories: those given with `-I`, the
      option the guide names for Kaitai's compiler, once for each, in
      the order given, then the one that is read. The commands of
      `trame-ksy`, `trame parse`, `trame check` and `suite` take it. The
      variable `KSPATH` of the guide is not read: what a command prints
      follows from its arguments alone. `corpus read` takes the option
      since point 63;
    - **The stored form** keeps the text of an expression, and so gains
      the writing `f"..."`. Nothing stored before changes and the
      version line stays `trame model 3`; a reader from before refuses
      such a text as an expression it cannot read.
50. **Terminators and padding (5.2, points 31 and 46).** As built, to
    confirm. Kaitai's compiler was not read for this: the user guide,
    the notes of release 0.11 and the suite are what is followed.
    - **The order.** The first terminator is looked for among all the
      bytes of a field, and the value ends there, with it or without.
      The padding is taken off only when no terminator is found. The
      guide is silent; the suite decides (`bytes_pad_term_equal`);
    - **The zero that ends a string in UTF-16 or UTF-32** is a whole
      code unit, two bytes or four, looked for at the multiples of that
      width from the start of the string. The notes of release 0.11 say
      so; the suite shows it for UTF-16LE alone, and has no string in
      UTF-32. Such a string can now be compared with a constant, in
      UTF-16;
    - **A structure** read up to a terminator, or in counted bytes that
      a terminator or padding cuts, is read in the bytes of that value:
      they are its stream, `_io` and the places inside count from their
      start, and the structure need not fill them. The end of the value
      is found by looking ahead and kept, then the structure is read.
    - Chosen where nothing public settles it, and only Kaitai's code
      would: `type: str` with `terminator: 0` ends at a wide zero as
      `strz` does; a terminator other than zero is one byte in any
      encoding; the encodings taken as wide are UTF-16LE, UTF-16BE,
      UTF-32LE and UTF-32BE, in any case of letters, and no other name;
      where a string of no stated size ends with its stream inside a
      code unit and that is no error, the bytes left are part of the
      value; a terminator that is kept and not consumed stays refused,
      for a structure as for bytes (read since, point 99); the field of a structure in counted
      bytes spans all of them, and up to a terminator spans the value.
    - Raised: each type of a choice read in cut bytes keeps the end of
      its value on its own, so a choice of sixteen types or more with a
      terminator or padding is refused (`type/more than 16 values
      kept`; 32 since point 70). No description of the gallery or of
      the suite has one.
51. **Bit fields wherever they stand (5.2, point 25).** As built, to
    confirm. Read for it, as decided, and neither copied nor ported:
    Kaitai's compiler (`kaitai_struct_compiler` at `469a5bcb`: its
    release notes, the types of data, the attributes, what it writes to
    read a field), its runtimes for Python (`54076c90`) and Java
    (`24cb8f84`), the suite and the user guide of 0.11. No operation was
    added to the plan and no engine changes.
    - **The rule.** Kaitai keeps the bits left of a byte with the
      stream. The lowering follows, for each field of a sequence, how
      many bits of a byte may be taken where it starts; where several
      counts can be, one slot of the rule says which, and the bit field
      is written once for each under a choice. What reads whole bytes
      passes the byte begun first, and only when it is read: a field
      whose condition does not hold, or a choice with no case, drops
      nothing, and the next bit field goes on in the byte. That last
      part is in the code alone; the documentation is silent;
    - `_io.pos` counts the byte begun, `_io.eof` does not hold while
      bits of the last byte are left, and a repetition to the end of the
      stream goes on while bits are left: code and suite. A bit field of
      64 bits that starts inside a byte is read from nine: suite and
      code. Repeated bit fields are packed with nothing between them;
    - **Where trame differs, by choice.** A rule is entered at a whole
      byte and ends past its last byte, where Kaitai carries the bits
      into a structure that shares the stream and out of it. So a
      structure that may start with bits after a byte begun, or end
      inside a byte before more bits, is no match when that happens, and
      refused by name when it always would. Once a byte begun is
      passed, a structure or an element that asks `_io.eof` before it
      reads is told yes where Kaitai says no, when that byte was the
      last. No description of the gallery or of the suite meets either
      (point 100 replaces this: the bits are carried);
    - **Still refused, by name**: two orders of bits in one byte (the
      documentation calls it undefined), a size on a bit field, bits in
      a choice inside another or in a repeated choice that starts inside
      a byte, bits before an instance that an expression needs, an
      element of repeated bits read again from a place a value decides.
      Nothing in either repository needs them;
    - Noticed and left: a number that is one case of a choice with a
      size is read inside the size, and the rest passed; Kaitai's code
      ignores the size for a case that is a number or bits.
52. **Instances left out of a file (5.2, point 36).** The decision is
    that an instance that cannot be read is left out and told, and that
    the file matches. As built, to confirm; Kaitai's guide says nothing
    of what is left of an instance whose reading failed.
    - **Asked or tried.** An instance that an expression names where the
      sequence is read (a size, a condition, a count, the end of a
      repetition, a choice of type, `valid`, the position or the value of
      another instance that is asked) is read as before: where it cannot
      be, the file does not match. Any other is tried: the plan reads
      it, or finds in its place a field that covers no byte and says
      why. An instance named only by one that may itself be left out is
      tried too;
    - **Who names an instance left out.** A computed instance is then
      nothing, and is not listed. An instance placed by it is left out
      too. A field of the sequence makes it asked;
    - **Whole, not in part.** What was read of an instance before it
      failed is dropped with it: a structure with fields missing would
      look like a complete one;
    - **Why, as far as a plan can tell**: its position cannot be worked
      out; its position is not in its stream; the bytes at its position
      do not match. The last also covers a length that names an instance
      left out. Saying more needs the engines to say where an
      alternative that was caught stopped;
    - **How it is told.** The data does not hold the instance, and the
      JSON says nothing of it. The library gives, beside the data, the
      list for this file: where each would be in the data, its type and
      name, and why. `trame parse` and `trame check` write one line for
      each on standard error, and end as for a file that matches. The
      corpus read counts them for each file and tells apart a file read
      with none. To settle: whether the JSON should say it too;
    - **Checking** recorded no field. It now runs a plan that keeps the
      fields that say where an instance was left out, and no other. That
      plan may be deeper than the one with no field: where an engine
      gives up on it, the file is checked by the plan with no field, as
      before, and the command says that what was left out is not told.
      One file of the corpus did, the journal of systemd, until point
      104;
    - **Chosen.** A repeated instance whose elements an expression names
      is asked, whoever names it. A description with no sequence, whose
      instances nothing asks for, matches any file and reads no byte of
      it, as Kaitai's reading on demand has it
      (`gpt_partition_table`). A refusal by name was added, `instance/read
      in a way that cannot be left out`: no description of the gallery or
      of the suite meets it;
    - **Left as it was.** An instance that reads itself (`cast_to_top`
      in the suite, `iso9660` in the corpus) took the engines to their
      limit of depth: it is now found to be what is being read, and one
      that passes a bound is left out (point 104). An instance with no
      position (13 in the gallery, none in the suite) was read in no file:
      point 65 has them now;
    - **Not held by a test.** The corpus read compares what checking
      left out with what writing the data left out. No input was found
      on which they differ, so nothing shows that the comparison is
      made.
53. **Text and composites, read (step 4 of 11.1, points 40 and 45).** As
    built, to confirm. The lowering writes text (a run of a class of
    bytes, a choice, what is read ahead or must not be there, as many of
    a field as read) and composites, type parameters included, with the
    operations a plan had: no engine changes.

    **Half of the gate of step 4 holds.** JSON, YAML and lines lowered
    from `model::known` match the same inputs as the plans written by
    hand, stop at the same byte and find the fields of those plans at
    the same places: on the inputs of the tests of the plans, on files
    written for it and on texts made from a seed, each as it is, cut at
    every byte, and with each byte taken out or replaced by a few
    others. `cargo test -p trame-core --test lower_text` (seeds 1, 2 and
    3; 300, 100 and 300 texts): for JSON 22 895 inputs match and 65 682
    do not, for YAML 35 078 and 31 179, for lines 20 234 and 8 707. JSON
    written with a composite for what an object and an array hold reads
    the same (`--test lower_composites`). Both engines give the same
    answer, the same fields and the same data (`cargo test -p trame-jit
    --test lowered_text`, seeds 11, 12 and 13). No difference was found,
    so no fault of either set of structures. The other half of the gate,
    a PNG with its checksums and its compressed data, waits for
    relations, checksums and layers.

    Readings of text:
    - a round of "as many as read" that reads and does not move forward
      ends the rounds and is not counted, neither toward the least nor
      as an element. Where the check of the model knows that a
      repetition never moves, the description is refused by name;
    - what fails leaves the position and the fields as they were, and
      not the numbers kept: so no expression names what an alternative
      holds;
    - `_parent`, in a type that a text reads, is the type that holds the
      text, when no other type reads it; with two readers an element of
      the parent's array is refused. Before this a type read once by
      name and once from a text took the first for its parent, and read
      the other's array in silence;
    - refused by name: a run whose most is under its least, a count of
      more than 32 bits, an alternative that is repeated, text in bytes
      that are counted or ended, text nested more than 32 deep, `valid`
      on text or on an alternative, text compared with a constant.

    **The data of text**, which touches what `trame parse` prints (5.9).
    What shows is what has a name. A type is text when its sequence
    reads nothing but text, fixed bytes and types that are text. In such
    a type a piece without a name is no field, and what it holds that
    has a name is a member of the structure around it; a choice is an
    object with one member, the alternative read; as many as read is an
    array; a field in which nothing has a name is one string, the bytes
    it read. Three things followed, that point 102
    settles for JSON and YAML, and for names that come several times:
    - a name can come several times in one object, in the order of the
      file: YAML `a: 1` then `b: 2` gives `{"map":{"key":"a","value":"1",
      "key":"b",...}}`, since `model::known` names `key` and `value`
      under pieces without a name. RFC 8259 allows it and many readers
      keep the last. Either the structures of `known` name the pair, or
      the rule makes an array of a repeated piece that holds names;
    - an empty array of JSON shows as `{"array":{"items":"]"}}`: the
      field holds no name there, so it is the text it read;
    - a type that is text, and whose only name is an instance that the
      file is without, shows `{}`.

    Readings of composites:
    - every use is found before the first rule is written: a composite
      and the list of what it is given. Its types are written again as
      types of their own, named after both (`list_after_count<u4be>`,
      `tag_length_value<records::point>`). The same composite given the
      same things is one use, and its rules are called again;
    - what is given is settled where the use is written: a number with
      the byte order of the type that writes the use, a type by what its
      name means there with arguments that are constants, another
      composite as the use it is, a type parameter as what the use
      around was given;
    - a composite takes nothing else from around it: `_parent` is
      refused in its first type, `_root` is its own, and it starts at a
      whole byte. In a type that is given, `_parent` is the use that
      reads it;
    - bounds, each an error by name and not a crash: composites given to
      one another 32 deep in a field, 1 024 uses in a library;
    - not done, refused by name: a value of what a composite holds, its
      size, an element of an array of them, a type parameter that is a
      number as a value. `known::lists()`, `records()` and `names()` are
      now refused for their relations only.

    Cost, measured by the worker with a program that is not in the
    repository: compiled, the plans from the model take 1.2 to 3 times
    as long as those by hand on the same files, most on YAML and on
    compact JSON. One rule and one call for each type of the model, and
    nearly three times the fields. `corpus read` reads the three text
    types with the structures of `model::known` since point 63.
54. **Rules of arrays that tests now hold (point 22).** The mutation run
    over the lowering of arrays left 49 breaks that no test caught.
    Made again by hand where the code now stands: 42 fail a new test, 3
    fail a test written since, and 4 change nothing that can be seen,
    each with the reason and what was tried. No fault was found. Four
    readings follow from what was built and are now stated by a test,
    to confirm:
    - the `if` of a computed instance is not worked out when its value
      neither divides nor takes an element. Kaitai would stop on an
      `if` that takes an element past the end of an array; trame reads
      the file;
    - an element of an array of another structure (`header.a[n]`),
      where that structure computes its byte order, is refused by name;
      the size of the array (`header.a.size`) is lowered;
    - a type read by one type directly and by another through a choice
      has no one type above it: an element of an array of `_parent` is
      refused there;
    - an element written out in an element written out
      (`_parent.rows[1].cells[0]`) is handed down by each type above;
      one whose place is worked out (`rows[1].cells[1 - 1]`) is refused.
55. **Rules of the model and of the explanation that tests now hold
    (points 40 and 41).** The mutation runs over the enrichments of
    the model and over what says why a file does not match left 17
    breaks that no test caught or that ran out of time. Made again by
    hand where the code now stands: 14 fail a new test, 1 fails tests
    written since, and 2 change nothing that can be seen, each with the
    reason and what was tried. No fault was found. What the new tests
    state, and was written nowhere but in the code, to confirm:
    - several reads by position that fail at one place are told in the
      order they were met, 8 at most (`TRIES`), and the same failure
      from several of them is told once;
    - a class of bytes is told by the bytes it holds when it holds half
      of them or fewer (128), and by those it leaves out past that;
    - a place that ends past the file is said by where it ends when it
      starts at the first byte or holds no byte;
    - text nested past its bound (32) is written in the hash where the
      bound is met and after the type that holds it beyond; the store
      refuses it by naming the first text that is one too deep. The
      tests look at where the writing puts it, and pin no hash: an exact
      hash of such a type would hold it from outside, and none is
      frozen.

    A break of the walk that finds the way to a field
    (`Parsed::path`) never gives a wrong answer: it does not end. A new
    test bounds the walk over four real files at 30 seconds; a unit
    test of `path` has no bound, so a mutation run still counts the two
    breaks as hangs.
56. **Why an instance is unread (step 2 of 11.1, point 36).** As built,
    to confirm. The gate of step 2 asks that nothing be left unread, and
    nothing said what kept an instance out. The lowering now keeps, for
    each instance it leaves unread, what was refused when the plan was
    written with that instance added, alone, to those that are read
    (`Lowered::why_unread`, beside `unread` and in its order). The
    lowering report names those constructs in the row of the
    description, and counts them in a table of its own, "What keeps
    instances unread". The plans, the fields and the data are as they
    were. Readings:
    - a refusal is found where its construct is, which is often not in
      the instance: in a type that the instance reads, or in a rule that
      has one number too many to keep once the instance is read with the
      others;
    - an instance that is unread only because it needs another one that
      cannot be written has the refusals of that other, and is counted
      under its construct;
    - two of the lines are limits of a plan and not constructs of the
      grammar (16 numbers kept by a rule, 32 levels of nesting): which
      instance meets the first depends on the order in which they are
      tried. Point 70 moves both;
    - in the table an instance counts once for each construct that keeps
      it, a description counts as stopped by one construct alone when
      every unread instance of it has that construct and no other, and
      an instance of an imported description is counted in each
      description that reads it;
    - nothing of this is told by `trame parse` or by the library of the
      command yet: only the report says it.
57. **Bytes decoded before they are read: `process` (5.2, 5.6, 5.8, step
    2 of 11.1).** As built, to confirm. A plan has one more operation,
    `Decode`: the bytes left in its view are decoded into a stream of
    their own, and its body must match exactly that stream. It decodes
    by xor with a number, with constant bytes or with bytes read
    before, by a rotation of each byte, or with a codec of
    `trame-codec`, every one of them: what layers need is there. Both
    engines decode in one place (`plan::stream`), so that they give the
    same bytes, take the same steps and give up at the same point;
    compiled code calls it through the context of its run and holds no
    address, so a unit that decodes is stored and taken up as any
    other. The lowering writes Kaitai's `xor`, `rol`, `ror` and `zlib`
    with it. Readings:
    - **one space of addresses for a run.** The input has the addresses
      from 0 to its length; each stream starts one past the end of what
      came before. A span says by itself which stream its field is in,
      and `Parsed::streams` holds the bytes. No operation, slot or span
      grew;
    - **nothing is read across streams.** A place is a place of the
      stream being read. What a description would need across (an
      instance with the `io` of another stream, an array read again
      across) is refused by name, and left unread when nothing needs
      it. Two specifications of the suite are judged in part for it;
    - the streams of what failed later are kept and counted against the
      bound: an address never names two things;
    - **bounds**, each an error and not a crash, in both engines at the
      same point: decoding costs a step for the stream, one for each 16
      bytes read and one for each 16 written; the streams of a run hold
      16 times the input and 4 MiB more, all together
      (`most_decoded`), or what the caller says; a few bytes that stand
      for a gibibyte end the run; a stream in a stream is one operation
      deeper; a constant key holds 256 bytes at most (`MAX_KEY`). The
      figures are a choice;
    - a codec does not say how much it will write: it is given 16 bytes
      for each byte it reads, then 16 times more each time it needs
      more, and decodes again from the start. `trame-codec` cannot go
      on from where it stopped, nor say how much is needed;
    - terminator and padding are looked for in the bytes as they stand,
      and what is left is decoded: the suite says so. A decoded field
      starts at a whole byte;
    - an instance that cannot be decoded, when nothing asks for it, is
      left out and told (point 52);
    - `process` on a piece of text is refused; a composite and the type
      a use gives are read in decoded bytes as any type is; in text, an
      alternative with a `process` stays refused;
    - a routine that Kaitai does not define was refused here, as
      `process/custom`: it is a function given in Rust since (point 84).

    Where Kaitai's guide and its suite are both silent, what was
    chosen, each with its test. Its code would settle them, if it is
    read for more than bit fields (an open question to the maintainer):
    a number as a key of xor is its low eight bits; a rotation is taken
    modulo 8, and a negative one turns the other way; bytes that follow
    a zlib stream inside the field are not read, and are no error; a
    key that is bytes not read, their condition not holding, is no
    match; a key that depends on the position is worked out past a
    terminator that is consumed; what a type is handed is worked out
    where the bytes start, as without `process` (past them since, point
    99); with a choice of types
    where no case is taken, the field is the decoded bytes; `process`
    on a string, a number or `contents` is refused, as are bytes with
    `process` that are compared with a constant or have `valid`.

    Cost where nothing is decoded, counted in instructions with
    cachegrind by the worker, the timing of this machine being too
    noisy to tell: nothing for each byte or operation. The reference
    engine takes 52 to 63 instructions more for a run of a binary plan
    and none for text; compiled code takes 50 more for a run, whatever
    the plan: 9 % of the shortest run measured (a WAV of 44 bytes, 545
    instructions), 0.4 % of a JSON file. A second entry for programs
    that decode nothing would take it away; it is not written.

    Measured (reports of 2026-12-22 on the suite, the descriptions and
    the corpus): 297 of the 339 descriptions of the suite are lowered,
    where 277 were, and 271 specifications pass, where 253 did; 180 of
    the 194 of the gallery, where 178 were; in the corpus six files
    more are read, three XAR archives whose table of contents is
    compressed and three SWF files, and both engines give the same
    data for the 221 files that match.
58. **Navigation, the parent key, more of `valid`, and two refusals less
    (5.2, step 2 of 11.1).** As built, to confirm. Kaitai's guide says
    little of these, and its suite less: each reading below is trame's
    unless said, and Kaitai's code would settle several if it is read
    for more than bit fields, which is an open question to the
    maintainer. The first one to confirm is the fourth.
    - **`_root` in a first type that reads itself.** The guide says
      `_root` is "the very top-level type". A first type that a field
      reads again, from its own description, has the outermost
      structure as its root, not itself: it is lowered twice, the
      second time as a rule named `t@again`. A first type read from
      another description is a root of its own, as before;
    - **the `parent` key** is read: an expression names the structure
      that is the parent of what the field reads, and `parent: false`
      says there is none. A structure that has no parent is read as
      long as it asks nothing of it; what it would ask is refused by
      name. The array or the fields of a parent are named only when
      every parent is of one known type. In text and in a composite
      the key stays refused;
    - **`valid` on a structure** holds its `expr` form only, with `_`
      as the structure: the field the check is on can be named in it.
      A structure compared as a whole (`eq`, `min`, `max`, `any-of`,
      `in-enum`) stays refused, `valid/on a structure`;
    - **a structure named through the field that holds it, while it is
      read** (`_root.tag.header.size` inside what `tag` reads). The
      guide is silent, and a parser that sets a field once its
      structure is read whole has nothing there yet. trame gives what
      is read so far, and only when one field, of one sequence, reads
      the type, once. One description of the gallery asks for it,
      `id3v2_4`, which is lowered for it; in the one file of the corpus
      that has padding the size it works out is -10, by the
      description's own sum, and the file does not match. To confirm
      before anything is built on it;
    - **`min` and `max` on bytes and strings.** The order is that of
      the first byte that differs, and what starts another is less
      than it: the suite agrees ("PA" is at least "P", and fails a
      `max` of "P1"). What is ordered is the value without its
      terminator and its padding. A string is ordered against
      constants written in ASCII, in an encoding that writes ASCII as
      itself (ASCII, UTF-8, and every encoding since point 89): any
      other is refused, `valid/min or max
      on a string that is not ASCII`. A bound holds 64 bytes at most,
      refused beyond, `valid/min or max of more than 64 bytes`;
    - **`valid` on a float**, all its forms but `in-enum`: a float that
      is not a number is in no range and equal to nothing; the two
      zeros are equal; a float of 4 bytes is compared as the number it
      is, so a bound that no such float is stands between two of them;
      bounds are numbers written out, and a whole number beyond 2^53
      is refused by name;
    - **an element of a list written out** (`[a, b, c][i]`): every
      element is worked out, so a division by zero in any of them is
      no match; a place below zero or past the end is no match where
      the element is used. A list of bytes written out stays
      `expr/element of bytes`;
    - left refused, by name, until point 66: a division handed to
      another structure (`expr/division handed to another structure`),
      which needs the divisor checked where the structure is read;
    - **the judge of the suite copies the first type as another
      description** to ask the engines for a computed value, which
      makes that copy a root of its own: the lowering gives the
      outermost root, its tests hold it, and `nav_root_recursive`
      still fails in the suite's table. With the copy nested in the
      first type instead, tried and not kept, it passes and
      `nav_parent_recursive` fails on a cast. The judge needs another
      way; it is not changed here.

    Measured (reports of 2026-12-22 on the suite, the descriptions and
    the corpus): 303 of the 339 descriptions of the suite are lowered,
    where 297 were, and 277 specifications pass, where 271 did; 181 of
    the 194 of the gallery, where 180 were, 154 with nothing left
    unread, where 152 were; in the corpus the three files of
    `id3v2_4` are read, two in part and one that does not match, and
    both engines give the same data for the 223 files that match.
59. **Rules of casts that tests now hold (point 42).** The mutation run
    over the lowering of casts left 18 breaks that no test caught. Four
    were closed by the tests of point 54. Of the other fourteen, made
    again by hand where the code now stands, 12 fail a new test and 2
    change nothing that can be seen, each with the reason and what was
    tried. No fault was found in what is read. Readings that follow
    from what was built and are now stated by a test, to confirm:
    - an instance whose value is a cast gives, for an element of an
      array of the type it sees, the plan of the cast written out;
    - a number reached through a cast to a type is cast to an integer
      type like any other: 257 as `u1` is no match;
    - a cast in a computed instance names its type from the type that
      declares the instance: a name that only the type using the
      instance knows is not found;
    - `_root.as<one>` in a first type that is no `one` is a cast that
      may fail. Point 42 says it of `_parent` only;
    - in an instance that depends on where the stream is, what may be
      no match is refused as a cast when a cast is among what may fail;
      a cast that always holds and a size are worked out;
    - an element of what is no array (`kind[0]`) is refused as an
      element of an array, whatever it is seen as and whatever follows.

    Two names of refusals disagree with their neighbours and are held
    by no test: an element of an array behind a cast of an element
    (`items[0].as<two>.list[kind]`) is refused as an element of an
    array where a number or a size there is refused as a cast to a
    type that is never read; and a type not found through an instance
    is refused as an element of an array for `[0]`, as a cast to a
    type that is not found for `.last` and `.size`. What is refused is
    the same; only the name differs.
60. **The bound on what is given to a composite, held by tests (point
    45).** The mutation run over the model left five breaks of that
    bound that no test caught: the comparison with it where the hash
    and the stored form are written, and the count taken back after
    what a use is given, in the hash and in the reader. Each now fails
    a new test. No fault was found. What the tests state, and that was
    written only in the code, to confirm:
    - the hash writes what 32 uses inside one another are given where
      it stands; the 33rd is put aside, written after the type, in the
      order met. The bound is counted for each field: the next field
      starts again;
    - a use stored one level past the bound is its tag and nothing
      more, whatever it is given: libraries that differ only there
      have one writing, and reading it is refused at that byte;
    - more uses side by side than the bound is deep are accepted: the
      bound is on what is inside, not on how many.

    The hash is compared there with a writing made by hand, as the
    tests of the enrichments do: a change to how the hash is written
    changes these tests with it.
61. **Rules of the check of the model that tests now hold (points 40
    and 43).** The mutation run over the check of the model left nine
    breaks: seven that no test caught and two that ran out of time.
    Made again by hand where the code now stands: three fail a new
    test; four change nothing that can be seen, each with the reason
    and a probe over 600 000 libraries drawn that never fired; the two
    out of time are hangs, a loop that never ends and takes no memory,
    and one new test fails under both. Readings that follow from what
    was built and are now stated by a test, to confirm:
    - `a[i][j]` is not followed, for an offset, a count and either end
      of a region;
    - an index that needs nothing of the file is worked out before two
      elements are ordered: the same element written in two ways
      (`a[1]`, `a[2 - 1]`) is a region with no fault;
    - after `_root` or `_parent`, `_io` is a name of the language and
      is not looked up as a field;
    - what is known of two types that read each other (always reads,
      never moves) does not depend on the order they are written in.

    Found on the way, and not changed then; point 67 answers the
    first and the third, point 68 the second:
    - **the check takes cubic time on a ring of types written against
      their order**: one type is learnt at each pass. 400 types take
      0.7 s and 1 600 take 47 s, where the same ring written with the
      order takes 0.1 s (one run each, a test build, a loaded
      machine). It ends, and nothing bounds it: a library is
      untrusted input, so the number of passes or of types wants a
      bound that is an error;
    - `_root._parent.data` in the value of a relation has no fault,
      where `_parent.data` in the first type is refused for having no
      parent: the name after `_root._parent` is never looked up;
    - the tests of the check, of the known structures and of text and
      composites that go through `Reads::of` have no limit of their
      own: they end because that loop ends.
62. **The judge of the suite asks from around the description (point
    46).** As built in `trame-bench`, to confirm. To have the engines
    work a computed value out, the judge added a field at the end of
    the first type, in a copy of the description. That changed what it
    judged in two ways: the copy was a root of its own, so `_root` and
    `_parent` in a first type that is read again were not what the
    description says; and the first type had no fixed size any more,
    so `_sizeof` of it was refused. The judge now leaves the
    description as it is and puts one more around it: a type that
    reads the first structure, then the field. Every
    name of the question is written as a member of that structure;
    `_io` stays; an enum or a type is named from the root of its
    description. Neither the type nor its field has a name that a
    description can write. Readings to confirm:
    - the field at the end of the first type was kept as a second way,
      tried only when the lowering refused the first and nothing read
      the first type again: from around, a division is a value handed
      to another structure, which the lowering refuses where it may be
      by zero. On the suite as it is, the second way changes no line
      of the output (measured by the worker); it goes when that
      refusal goes. The refusal went with point 66, and the second way
      went after point 70: with the first way alone the suite gives
      the same bytes, and the judge asks from around and nowhere else;
    - when both ways were refused, the refusal told was that of the
      last tried. It is now that of the one way.

    Measured, by the command of the report on the suite: 280
    specifications pass, where 277 did; none fails, where
    `nav_root_recursive` did; 11 are not judged, where 13 were, the two
    of `_sizeof` now passing; 1 269 of the 1 303 asserts hold; the
    engines confirm 126 of the 310 asserts that the data alone does not
    settle. `nav_parent_recursive` no longer rests on the evaluator
    alone. No other line moves, and two runs give the same bytes.
63. **The corpus reads the text the model knows, and takes `-I` (points
    35, 49, 53).** As built in `trame-bench`, to confirm.

    **Text.** A type with no description is read with the
    structure the model holds for it, when it is text that the model
    knows: `text/json` with `json`, `text/yaml` with `yaml`,
    `text/plain` with `lines`. A description of that name in the
    directory comes first. The files stand in the same tables and
    counts as the others, and the output names the types read so.
    Measured, by the command of the report on the corpus: of the 12
    files, 6 are read whole and 6 do not match; both engines agree on
    all 12, and give the same data for the 6. So 268 files are read by
    both engines, where 256 were, and 14 have no description, where 26
    had: `text/base64`, `text/c` and `text/csv`, for which the model
    holds no structure. What stops the six:
    - two files named `.json` are not JSON as RFC 8259 has it: a comma
      before the end of an array, and one value on each line. Python's
      reader refuses both;
    - two plain texts are UTF-8, and `lines` is printable ASCII;
    - two files are YAML that `known::yaml()` does not read: a block
      scalar (`|`), and a sequence written in the flow style (`[...]`)
      in a file of several documents.

    The last two are what the structures of `known` lack on real
    files: they are written by hand, and what they are to read is for
    the maintainer to say (point 53).

    **Imports.** `corpus read` takes `-I`, as the other commands do
    (point 49): the directories given come first, in their order, then
    the directory of the descriptions. `fetch`, `check` and `list`
    refuse it. No description of the gallery that the corpus names
    needs it today: the output is the same bytes with `-I
    kaitai/formats` and without.

    Readings to confirm:
    - a test that needs the files of the corpus reads the place of the
      store from the variable `TRAME_CORPUS_STORE`, and says that it is
      skipped without it; the tests that need a submodule say so too.
      The commands read no variable (point 49);
    - a file of a directory given with `-I` is named in the output by
      its name alone, as `suite` does.
64. **Rules of the judge of the suite that tests now hold (points 46
    and 62).** The mutation run over the judge left 14 breaks that no
    test caught. Made again by hand where the code now stands: two
    fail a test written since, with the judge that asks from around;
    twelve fail a new test each; none is left that cannot be seen. On
    the real suite, nine of the fourteen change no byte of the output:
    for those the tests are the only guard. Readings that follow from
    what was built and are now stated by a test, to confirm:
    - a float is not seen as a whole number: `as<u1>`, `as<s4>` or
      `as<u8>` on a float is an error of the value, also when the
      float is whole (`2.0.as<s4>`). The other way holds: `3.as<f8>`
      is `3.0`;
    - in an expression of a description `null` is a name as another: a
      field may be called so;
    - when the evaluator cannot follow a choice, the reason names the
      value first, then the key of the case;
    - what holds for one value holds for each element of a list: an
      `f4` is compared as four bytes, an enum value with no name
      equals its number, and a list of another length fails;
    - `_sizeof` that no engine gives, as a name or as a member, leaves
      the assert not judged, for the reason `size of a type`;
    - a cast to a number of several bytes keeps a value within the
      bounds of the type, both included, and is an error one beyond;
    - a bit that is 0 is `false` in the data.

    Seen on the way, and not changed:
    - a choice on an enum or on a bit, with numbers as keys, is
      lowered and read by the engines, while the evaluator says that
      `==` does not apply to an enum and a number: such an assert is
      settled by the engines alone. What Kaitai says of the
      comparison was not looked up;
    - a specification cannot name a field called `null` directly:
      `null == 5` finds `null`, where `_root.null == 5` holds;
    - an instance whose value names what the description does not have
      does not get the description refused: its assert is not judged.
65. **Instances with no position, and more of their streams (5.2,
    points 36 and 58).** As built in the lowering, with no change to a
    plan or to an engine. Kaitai's behaviour is taken from the guide
    (4.13, 4.14, 5.4, 5.5) and the suite; where both are silent the
    worker chose, and each choice is a reading to confirm.

    **An instance with no `pos`.** The guide shows instances with
    `pos` or `value` only, and says that an instance is read when it
    is first asked for; the suite has none that is read without `pos`.
    Chosen: it is read where its stream stands when it is asked for. A
    plan does not know that moment, so such an instance is lowered
    only where the place cannot matter, when it takes no byte: a size
    of 0, a type whose sequence is empty, a choice of such types, once
    or a number of times. That is what the six descriptions of the
    gallery that write one mean by it. With `io`, the structure read
    stands at the start of that stream, which is its own. One that
    would take bytes stays refused (`instance/with no position`; read
    since where its place is known, point 93), and
    one repeated to the end of its stream or until a condition is
    refused by a name of its own. A count of nothing that no byte
    bounds ends at the bound on the work of a run, tested with every
    engine.

    **The stream of an instance.** `io` may be the stream of a
    structure however the structure is named, an element of an array
    included; one of two streams, by a condition; or a computed
    instance that stands for one. A stream that is a parameter is
    refused by a name of its own: streams are not handed as values.

    **`_io` inside an instance read in another stream** is the stream
    of the type that has the instance. The suite says so for a size
    (`instance_io_user_earlier`: `_io.pos != 0x0e ? 4 : 0` is 0 for
    the one structure whose own stream stands at 14), which
    contradicts what point 36 had taken. Chosen: the same for every
    key worked out in the other stream, the arguments of a type, the
    number of times, a terminator. Its value is worked out before the
    plan goes to the other stream, and kept. An element of such an
    instance that is read again, to find a value an expression names,
    has nothing kept: what it asks of the stream of its type stays
    refused.

    **An instance asked for while it is read.** Three things were
    refused as `instance/defined by itself`:
    - one whose own keys ask for it: it stays refused under that name;
    - one that only looked so: inside the type that the instance `x`
      reads, `_root.x.y` is that type's own `y`. It is lowered: a
      structure is named through the instance that reads it as through
      the field that holds it (point 58), and that reading, extended,
      is to confirm with it;
    - one that Kaitai reads and a plan cannot: an instance of a
      structure read inside `x` asks for `x`. Kaitai reads an instance
      when it is asked for, so it reads `x` whole first; a plan reads
      the instances of a structure with the structure. Refused by a
      name of its own, `instance/asked for by what is read in it`:
      `elf` has one. Since point 66 it is read, and the name stays for
      a sequence that asks.

    **A member of one of two things**, `(c ? a : b).x`, is `c ? a.x :
    b.x` wherever a number is written, not for streams alone.

    Readings to confirm, besides those above:
    - the position and the end of the stream of the type, asked inside
      an instance read elsewhere, are those when the plan reads the
      instance: before the field that first names it, or after the
      sequence. Kaitai's moment is when the instance is asked for,
      which can be later;
    - when `io` names the very stream the type is read in, the value
      is still the one before going there.

    Four cases of one existing test counted on refusals that are
    lifted, and now expect a plan.

    Measured, by the commands of the reports, at the head of the
    branch: of the gallery, 160 descriptions are lowered with nothing
    left unread, where 154 were, and 21 leave 31 instances unread,
    where 27 left 46; none more is lowered, 181. Of the descriptions
    of the suite 304 are lowered, where 303 were, and 282
    specifications pass, where 280 did: `instance_io_user_earlier`,
    16 asserts of 16, and `expr_io_ternary`, 3 of 3. Of the corpus,
    the same files are read and the engines agree on all 268; 129 give
    every byte to a field, where 128 did, and four files give 250
    bytes more. No line moves the wrong way.

    Left, with what each would take: decoded bytes read from outside
    the structure that decodes them (a plan that goes to a place in
    another stream of the run, in both engines: done, point 92); an
    instance asked for
    by what is read in it (instances read after the structure that
    holds them is whole: done, point 66); an instance with no position
    that takes
    bytes (when it is read is to be said; none is left in the
    gallery); a stream as a parameter (streams as values).

66. **Values handed between structures (5.2, points 36, 58 and 65).**
    As built in the lowering, with no change to a plan or to an
    engine. Kaitai's behaviour is taken from the guide and the suite;
    where both are silent the worker chose, and each choice is a
    reading to confirm. Four refusals are lifted or narrowed.

    **A division handed to another structure**
    (`expr/division handed to another structure`, gone). Where a value
    is handed to a structure or given back by one, a divisor that may
    be zero is made 1 where it is zero, and the value is told as not
    there: what uses it does not match, and what does not use it reads
    on. Chosen: a quotient by zero that nothing asks for is nothing,
    as an instance that is never asked for.

    **The size of what an instance reads** (`expr/_sizeof of what has
    no fixed size`, kept for the rest). The guide says nothing of
    `_sizeof`; the suite gives it for a number, for bytes of a
    constant size, and for a structure as the sum of its fields.
    Chosen: an instance read at a position, or a field of what it
    reads, has the size its description says, as a field of a sequence
    has; and a field under a condition leaves its type a size when it
    takes no byte where it is there (a size of 0, a count of 0),
    except where it would end a byte that bit fields began (every
    field counts since, point 93). Still
    refused under the same name: a field under a condition that takes
    bytes, one read to the end of its stream or to a terminator, a
    count that is not constant, a computed instance, a choice of
    types, a type inside itself.

    **A field that is read later** (`expr/field that is not read
    yet`, kept for a sequence that asks). Kaitai reads an instance
    when it is asked for. Chosen: an instance that nothing names where
    sequences are read is asked for once the file is read. What it
    asks of the structures above it is handed to its structure once
    they are read to their end: a field that comes after the
    structure, something of a structure or of an array read after it,
    the size of an array of which a part was read, which is then the
    size it has in the end, or an instance that itself waits. The rule
    that hands such a value reads itself ahead first, for its values
    alone, then reads for good: its bytes are read twice. What is not
    known in the run ahead is not read there. How far the lowering
    looks through instances that wait has a bound, 16, tested; beyond
    it the value is refused as `instance/defined by itself`. A type
    that holds itself and would read itself ahead is refused by a name
    of its own, `expr/field that is read later, in a structure inside
    itself`.

    This lifts what point 65 left: an instance of a structure read
    inside the instance `x`, that asks for `x`, is read.
    `instance/asked for by what is read in it` stays for a sequence
    that asks, which Kaitai cannot read either.

    **An element read again inside itself** (`expr/element read again
    inside itself`, kept where the reading would not end). An element
    of an array that is read again to find a value is read for the
    values it gives back alone, and reads no further. So an element
    may ask for the one after it, or for the last, once the array is
    read.

    Readings to confirm, besides those above:
    - the moment an instance is asked for is decided by what names it:
      the data of a file is what a parser gives when every instance
      that no sequence needs is asked for after the file is read. An
      instance that a sequence names is read when that sequence is, as
      before;
    - a value that is not there, a quotient by zero or a field under a
      condition that does not hold, stops what uses it and nothing
      else.

    Five existing tests counted on refusals that are lifted and now
    expect a plan or its data: three of the lowering, one of instances
    asked for from inside (point 65), and the test of the judge's
    second way (point 62), whose division is now asked from around.

    Measured, by the commands of the reports, at the head of the
    branch: of the gallery, 169 descriptions are lowered with nothing
    left unread, where 160 were, and 12 leave 20 instances unread,
    where 21 left 31; none more is lowered, 181, and `gguf` is refused
    for one construct where it was for two. Of the descriptions of the
    suite 304 are lowered, 301 with nothing left unread, where 300
    were, and 283 specifications pass, where 282 did:
    `instance_io_user`, 4 asserts of 4. Of the corpus, the same files
    are read and the engines agree on all 268; 132 give every byte to
    a field, where 129 did, the three of `chrome_pak`, and six files
    give 3 265 bytes more. Three lines move the wrong way, each for
    more being read: the plan of `elf` leaves 6 instances unread where
    it left 2, and two files have instances left out that had none,
    557 in `gcc-amd64-mingw-exec` and 1 in `fat12.raw`. The reports
    say why for each; a parser that reads on demand fails on those 558
    too when they are asked for.

    Raised:
    - **the limit of 16 numbers kept by a rule is now the first thing
      in the way**: it refuses 3 descriptions of the gallery and keeps
      11 instances unread in 5 others, `elf` among them (point 56).
      Point 70 answers it;
    - **a computed instance is written out at each place that names
      it**, so the lowering grows as a power: a chain of values that
      each name the next five times takes about five times longer for
      each value added. Measured with `trame check`, built for
      release, on a file of one byte and a description of one field
      `a`, of n computed instances that are each the next added to
      itself five times, the last being `a` so added, and of one
      instance read at 0 whose size names the first: 0.5 s for 8
      values, 2.7 s for 9, 16.5 s for 10, on the machine of the
      reports while it was busy. The fault was there before this
      change: 2.5 s and 12.1 s for 9 and 10 at the branch below. No
      description of the gallery or of the suite is near, but one that
      a search writes could be, and a search has a limit (CLAUDE.md):
      the lowering needs a bound, or to keep what it wrote;
    - a rule that hands a late value reads its bytes twice: the cost
      is not measured on long files;
    - the importer accepts a field and an instance of one name (point
      36), which this change meets again.

    Left, with what each would take: decoded bytes read from outside
    the structure that decodes them (done since, point 92), an instance
    with no position that takes bytes and a stream as a parameter, as in
    point 65; a
    sequence that asks for what is read later, which no reading order
    gives.

67. **The check of the model has a bound on its work (points 40, 43
    and 61).** As built in `model/check.rs`, to confirm. It answers
    the first and the third of the things point 61 found.

    **The work.** What is known of the types without a file, that one
    always reads or never moves forward, was found by going over the
    types that read each other until nothing changed. Each rule now
    gives a formula over what is asked of other types, all of them or
    any of them, and one loop finds the least that holds: what is
    found to hold is told once to what waits for it. Chosen by the
    worker over a list of types to look at again, which stays cubic
    when one type reads every type of a ring.

    **The bound.** A step takes one thing found to hold, and each is
    found once: there are no more steps than the sequences hold parts,
    two for each type and one for each choice or switch in it. The
    loop takes that many at most. `faults_bounded(tree, steps)` lets a
    caller allow fewer, as `plan::run_bounded` does for a run; where
    they are not enough the library has one fault, `TooManySteps`, on
    a type that was being looked at, and no other is listed, as
    `TooDeep` stops the check. `faults` allows any number: with it the
    fault is reached only if the code is wrong. Tested: every
    allowance under the least gives that one fault and nothing else;
    the least is the same in four orders and grows by the same number
    for each hundred types; a ring of 4 000 types written against its
    order, and a type that reads every type of such a ring, are each
    checked within 60 s, a limit the test holds itself.

    Measured by the worker, one run each, a test build, a busy
    machine, with a harness kept out of the repository: the ring of
    1 600 written against its order, 34.3 s before and 80 ms after;
    that of 4 000, 703 s and 0.46 s; a type that reads every type of a
    ring of 1 600, 60.6 s and 150 ms. What reproduces it here is the
    test of 4 000 types: `cargo test -p trame-core --test check_bound
    in_time`.

    **The tests with no limit of their own.** With each of two changes
    that keep the new loop supplied without end, every test program
    ended, by the fault or by a wrong answer, and none by time. No
    test that existed was changed.

    **The same answers.** While the work was done, the check as it was
    ran beside the new one and the two lists of faults were compared:
    the same on the 533 descriptions of the two repositories, on every
    library the tests of the workspace build, and on 842 000 libraries
    drawn. That probe is not committed. The four measures of the
    reports are the same bytes before and after.

    Raised, not changed:
    - `Tree::find_type` looks a name up among the types beside it one
      by one, so with n types beside each other the check still grows
      as the square, and `Deps::of` and the lowering pay it too: it
      wants an index in `model/tree.rs` (point 72 gives it one;
      the lowering has a lookup of its own, not changed);
    - the lowering of text asks `faults` for `NeverMoves` alone: if
      the check gave up it would see none;
    - `Library::define` with a placeholder first (point 43) was met
      again in the libraries drawn.

68. **`_root._parent` is looked up (points 43 and 61).** As built in
    `model/check.rs`, to confirm. It answers the second of the things
    point 61 found: the name after `_root._parent` was never looked
    up, and what is measured through it was refused whatever it was.

    `_root._parent` is `_parent` as the first type of the description
    has it, one type more outwards for each `_parent` after it, in
    every place a name is looked up: what is measured, the value of a
    relation, an element picked, what a layer is told, what a
    composite takes. It is `NoParent` when that first type is the
    first of the library or nothing reads it, `NotFollowed` when a use
    sets the parent, and `NoField` when a type around has no such
    field: every type that reads the first type is looked at.

    Kaitai's guide leaves its sections on `_root` and `_parent` to be
    written, and no description of the two repositories writes
    `_root._parent`. Chosen, to confirm:
    - for the first type of another description that a type reads, it
      is followed to that reader, which goes further than the first
      type of the library that point 61 named;
    - in a composite it counts from the first type of the description
      of the type that writes it, and only when that first type is
      read under the composite. Elsewhere it takes nothing, as
      `_root.x` does;
    - `_parent._root` is left as it was: it does not check that there
      is a parent, and takes the first type of the description of the
      type that writes it, not of the parent's.

    No description is affected: a `.ksy` carries no relation, layer or
    composite. The check before and after this change gave the same
    faults on 130 000 libraries drawn and on every test that existed,
    by a probe that is not committed, and the measures of the reports
    are the same bytes.

69. **Rules of the codecs that tests now hold (point 47).** The
    mutation run over `trame-codec` left 18 breaks: 13 that no test
    caught and 5 that ran out of time. Made again by hand: ten of the
    13 fail a new test; three change nothing that can be seen, each
    with the reason and a probe that never fired; the 5 out of time
    are hangs, loops that never end and take no memory, each run for
    1 800 s, and two new tests with a limit of 20 s of their own fail
    under them. They still show as out of time in a mutation run: the
    tests that hang first have no limit of their own.

    The three that cannot be seen:
    - `all << 8 | byte` with `^`: the low eight bits are zero after the
      shift, so both give the same number;
    - the guard on the kind of an error of LZ4 made always true: with
      the reader the crate uses, every such error is of that kind (the
      guard does nothing; whether it goes is not decided);
    - `digits % 4 + pads > 4` with `*`: for the counts that reach it,
      the sum and the product pass 4 together.

    Readings that follow from what was built and are now stated by a
    test, to confirm:
    - a refusal of a setting is written `this encoder has no setting
      <setting>` or `this encoder does not take this value of
      <setting>`;
    - a frame of Zstandard whose dictionary field is 0 is read as one
      with no dictionary (RFC 8878, section 5);
    - the decoder of Zstandard keeps a window of the smallest power of
      two that holds the bound on what comes out, 128 KiB at least,
      whatever window the frame states: a bomb is stopped at the first
      block that neither takes. Where it is stopped follows from how
      the crate used keeps its window, and would move with it;
    - the bytes deflate writes at effort 6 for one file of the tests
      are held by their length and a hash, at two settings of memory;
    - a stream of deflate that holds hundreds of times its size is
      read in less than four times the time of one turn. This one is
      held by the clock alone, the shortest of 25 calls of each: the
      break it catches changes no result, only the time.

    Found on the way, and not changed:
    - **at efforts 5 and 6 the bytes the encoder of deflate writes
      follow the room it makes**: for one file of the tests, 5 818
      bytes where one call with room for all writes 5 817. The
      encoder used keeps a match it has seen in a variable that is
      lost when a block finds no room. The documentation of the
      setting claims the bytes of zlib-ng at efforts 2 to 4 and 7 to 9
      only, so nothing stated is broken; whether room is made for all
      at these efforts is not decided;
    - at effort 0 with gzip, the room made first counts the wrapper of
      zlib and may not hold everything: no difference was seen on 114
      calls, a third of them gzip.

70. **The limits of a plan (5.8, points 56 and 66).** As built, to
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

71. **Text in more encodings (5.2, 5.9, points 26, 31 and 46).** As
    built, to confirm (point 89 has gone further: the other encodings,
    `UTF-16` with no order, constants written in several ways). The data gave text as text in ASCII, UTF-8,
    UTF-16 in either order and ISO-8859-1; in any other encoding it
    was an object with its bytes. The descriptions of the gallery and
    of the suite name four more, counted by the worker: code page 437
    (`IBM437` four times in the suite, `CP437` once in the gallery),
    Shift_JIS (`SJIS`, four times in the suite), Windows-1251
    (`CP1251`, once in the gallery) and Windows-1252 (once). In these
    four:
    - text is given as text. One module holds what a name means, the
      text that bytes are and the bytes of a text
      (`trame_core::encoding`), for the JSON, for the judge of the
      suite and for the lowering;
    - a constant string is compared with a field (`valid`, `==`, a
      choice of types), where the lowering refused it by the name of
      the encoding.

    Chosen by the worker where the user guide is silent: it says only
    that a string has an encoding, and lists no name. To confirm:
    - **the names**, matched whole and whatever their case: those
      above, and `WINDOWS-1251`, `CP1252` and `SHIFT_JIS`, which no
      description uses. `UTF-16` with no order stays bytes, nothing
      saying which order it is in; so do four names that the suite
      makes up to be unknown;
    - **what a code page is**: the table Microsoft registered with
      Unicode (`CP437.TXT`, `CP1251.TXT`, `CP1252.TXT`, `CP932.TXT`).
      `SJIS` is code page 932 and not JIS X 0208 proper: 0x5C is a
      backslash;
    - **a byte that the table leaves undefined is not text**, and the
      value is then given as bytes with its encoding, as any text
      that is not text in its own: 0x98 in Windows-1251, five bytes
      of Windows-1252, and in code page 932 the bytes 0x80, 0xA0 and
      0xFD to 0xFF and the pairs left to each user. The Encoding
      Standard, which browsers follow, decodes most of these;
    - **the three pages of one byte are tables of trame's own**, 128
      numbers each, and **Shift_JIS is decoded by a crate**,
      `encoding_rs` 0.8.44, with a filter for what the table leaves
      undefined. Its licence is (Apache-2.0 OR MIT) AND BSD-3-Clause,
      and three crates come with it into the lock file. The other
      way is a table of 7 724 pairs written here. The two were not
      measured against one another;
    - the decoders are a module of `trame-core` and not codecs behind
      the interface of point 47: no engine decodes text;
    - **a constant is compared as bytes, so it is written only when
      one run of bytes and no other is that text.** Code page 932
      has 396 characters at two or three places of its table: a
      constant that holds one is refused (`encoding/cannot write a
      constant`), as is one that its code page does not have;
    - ISO-8859-1 is still refused in a comparison: it was not asked;
    - `min` and `max` against bounds in ASCII (point 58) are accepted
      on a string in one of the four: a byte from 0x80 on is, or
      starts, a character above ASCII, so bytes are ordered there as
      characters are.

    **Checked**: every byte of the three pages and all 65 536 pairs
    of code page 932 against the four tables, by a test that is
    ignored unless the tables are given, since they are not in the
    repository. Run by the worker and by the integrator: it passes.

    **Measured**: of Kaitai's tests, 305 descriptions are lowered,
    where 304 were, `valid_eq_str_encodings`. Of the suite, 286
    specifications pass, where 283 did: `str_encodings`,
    `str_encodings_default` and `valid_eq_str_encodings`; 1 299
    asserts of 1 319 hold, where 1 291 did; 20 asserts in 7
    specifications are not judged, where 28 in 9 were. The outputs
    for the gallery and for the corpus are the same bytes. In the
    data of two files of the corpus, a label in code page 437 is now
    text (seen by the worker with `trame parse`).

    Raised:
    - Shift_JIS read as text does not give its bytes back for those
      396 characters. The JSON already drops padding and terminators;
      step 5, data that loses nothing, will meet it;
    - one assert of `expr_str_encodings` is still not judged: the
      evaluator makes no text from a list of numbers, and decodes
      ASCII and UTF-8 only;
    - the judge tells a string with no encoding as "text in null".

72. **A type is found among those beside it by halving (points 61
    and 67).** As built in `model/tree.rs` and `model/check.rs`, to
    confirm. It answers the first thing point 67 raised.

    **The lookup.** `Tree::find_type` compared the name it was given
    with each type nested in a type, one by one, and made the list of
    the imports again at each call. The tree now keeps, for each
    type, the types nested in it sorted by name, and for each
    description the first types of those it imports, sorted the same
    way: a name is found by halving. The rules are those the lookup
    had, each held by a test against the lookup as it was, which is
    kept in the test file: from a type outwards, the nearest wins;
    the first type of a description is known by its own name in all
    of the description, after the types nested in it; then come the
    imports of the description the name is written in, and only
    those; the further names of a path go inwards only; a type hides
    those of its name further out, and what they hold with them.

    Chosen by the worker, to confirm:
    - of two types of one name beside each other, the first written
      is found and the second cannot be named; of two descriptions
      imported under one name, the first imported. It is what the
      lookup did, and a stable sort keeps it. Whether a description
      can hold two such types at all was not looked into;
    - sorted lists and halving, not a hash map: the count of
      comparisons is then exact, and the same at every run;
    - the work is counted, not timed. `Tree::new_counted` and
      `Tree::find_type_counted` give the comparisons made: they are
      public, two more names on the surface of the model, so that a
      test from outside the crate sees them;
    - the lists are made for every type when the tree is made,
      whether a name is looked up or not.

    **The bound.** Among k types beside each other, a lookup compares
    two names more, at most, than k has bits: tested for k up to
    100 000, and for up to 20 000 imports. Sorting k names compares
    no more than 2 k times the bits of k. A lookup still grows with
    how deep the type is nested, which the stored form bounds at 64,
    and with the length of the path.

    **What a composite reads as a tree.** For each use of a
    composite, the check went over every field of the description of
    that composite to see whether a type parameter is read as the
    tree of a syntax. It now looks at the fields of every description
    once, when it starts.

    **Measured** by the worker, a release build, a busy machine, one
    run each, by measures that are in the test file and are not run
    with the tests (`cargo test --release -p trame-core --test
    tree_index -- --ignored --nocapture times_`); "before" is the
    same measure with the two files as they were. With 25 600 types
    beside each other, each reading the last: what the types depend
    on, 6 384 ms before and 17 after; their hashes, 6 466 and 36; the
    check, 35 572 and 76. The check of 102 400 uses of a composite:
    23 154 ms and 535. Making the tree of those 25 600 types takes
    3.5 to 4.7 ms where it took 1.1 to 1.6. Two tests hold a time
    themselves, 60 s: 60 000 types beside each other, and 120 000
    uses of a composite; the worker saw each fail on the code as it
    was.

    **The same answers.** While the work was done, the lookup as it
    was ran beside the new one, and the two answers were compared:
    the same on the 533 descriptions of the two repositories (14 945
    lookups), on every library the tests of the workspace build
    (3 814 671), and on 200 000 libraries drawn (194 691 618). That
    probe is not committed; a test draws 1 000 libraries and holds
    the tree to the lookup as it was. The measures of the reports
    are the same bytes before and after.

    Raised, not changed:
    - the lowering has a lookup of its own (`lower/names.rs`), still
      one by one: lowering 25 600 types that each read the last takes
      about a minute, before and after. The few lookups counted on
      the 533 descriptions are for that reason;
    - the check compares the alternatives of a choice two by two
      (`reads_first`): one choice of 12 800 alternatives that are
      types takes 39 s to check. A measure is committed, no change;
    - the hash of a ring of types writes the whole ring once for
      each of its members: 24 s for a ring of 25 600;
    - `Tree::find_enum` goes over the enums of a type one by one, and
      the check over the fields of a type to find one by its name:
      3.3 s for 25 600 enums in one type, 9.9 s for 25 600 fields
      that each name the last.

73. **A structure, a stream or an array handed to a type (5.2, points
    38, 65, 66 and 70).** As built in `lower/params.rs`, to confirm.

    **What is handed.** A rule takes numbers and keeps numbers:
    nothing of it holds a structure. A parameter that is a user type,
    `struct`, `io` or an array is handed whole: its slot holds
    nothing, and the argument is worked out nowhere. What its type
    asks of it (`header.len`, `stream.size`, `blocks[0].foo`) is a
    number that the rule takes after its parameters, as it takes what
    it asks of the structures above it (point 66), and whoever reads
    the type works that number out with the argument in place of the
    name of the parameter. So a parameter handed on to a third type,
    a member that is a structure, an instance or a cast, and
    `_io.size` are what they are of the argument. A stream that is
    handed is where it starts and how many bytes it has, and an
    instance may be read in it (`io: stream`). An array is its size
    and those of its elements that are named by a place written out;
    of a list written out, the element is the one written there.

    **Where a stream stands** (`x._io.pos`, `x._io.eof`) is told in
    two cases: of a structure read in bytes of its own, it is what
    its rule gives back when its sequence ends; of a structure with
    no bytes of its own, asked where the one that holds it is read,
    it is the place there.

    **What it costs.** One slot for the parameter, one for each
    number asked of it, one more for a number that may fail to be
    worked out. A member of a parameter is asked through 32 names at
    most (`lower::MAX_NAMES`, which is `MAX_KEPT`): a type that hands
    itself a member of its own parameter asks for one name more each
    time everything is written. Beyond, it is refused by name, with
    a test.

    Chosen by the worker where the user guide and the suite are
    silent, to confirm:
    - the argument of a parameter handed whole is worked out nowhere:
      a fault in it is seen only if something is asked of it;
    - what a parameter declares is not compared with what it is
      handed;
    - a parameter of type `any` is not taken as a structure, and
      stays refused;
    - where a stream stands that the structure which hands it, or
      one above, still reads, is refused to the type that is handed
      it, and not told as it stood at the call (`expr/place in a
      stream that is still read, asked from another structure`);
    - a structure with no bytes of its own asked for `_io.pos` from
      another structure is refused too, even where its holder has
      bytes of its own and the answer would be exact;
    - one type of a choice with no bytes of its own is refused
      (`expr/stream of one type of a choice, with no bytes of its
      own`): nothing it gives back says which type was read;
    - a cast of a structure that is handed, to a type it never is,
      is `expr/cast to a type that is never read there`;
    - the bound of 32 names.

    **Not done.** `expr/a float as a value`, one description of the
    gallery (`avantes_roh60`, `f4.to_i`): it wants the bits of a
    float kept where the field is read, and a reading of what is no
    number, of the infinities and of what does not fit. An element
    of an array of streams as the `io` of an instance; an index that
    is worked out on an array that is handed; a parameter of type
    `any`.

    **Measured** by the integrator at the head of the code: the
    gallery, 184 lowered and 178 with nothing left unread, where 183
    and 175; Kaitai's tests, 318 and 316, where 305 and 302; the
    suite, 300 specifications pass where 286 did, 1 345 asserts of
    1 364 hold, and no specification that passed stops passing; the
    corpus, the engines agree on 276 files of 276, where 273. Three
    of the fourteen specifications pass on the evaluator alone:
    every assert of `params_pass_array_int`, `_str` and `_struct` is
    on an element or on the size of an array, which no engine works
    out yet. Two lines of the corpus move the wrong way and are
    explained in its report: two files of `fasttracker_xm_module`
    that were not run do not match, for a table the description
    reads at a size the file does not have; two files of `sqlite3`
    have instances left out, of an instance that was not read
    before. Lowering the gallery takes what it took.

    Tests that existed were changed where they counted on a refusal
    that is lifted: three cases taken out of a list of refusals in
    `lower.rs`, two in `lower_instances_streams.rs`; in
    `lower_casts.rs` one refusal has its narrower name, and the test
    that a cast of a parameter is refused now holds that it is read.

    Raised by the worker in what was there, not changed:
    - `_parent._io.pos` is told as the stream of the parent stood
      when the child was called (where it stands since, point 100);
    - an argument such as `child(_io.pos)`, on a field that has a
      size, is worked out before the bytes of that size are taken;
      the sample of the guide suggests after, and the suite does not
      settle it (after since, point 99);
    - a computed instance `value: _io.pos` of a structure with no
      bytes of its own, asked from another structure, is worked out
      where the rule of that structure ends: a probe gave 4 where
      Kaitai, which works it out when it is first asked, would give
      6. It is not in the list of where a plan and Kaitai differ;
    - a parameter with no type is bytes in the guide, and an integer
      for the lowering.

74. **The lowering has a bound on its work (5.2, 13, points 66 and
    70).** As built in `lower/work.rs` and `lower/once.rs`, to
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
    eighth of that (`lower::MAX_TRY`). A try that would pass a bound
    is given up as one that meets a construct no plan can say: the
    instances it added are left unread, or tried again by halves,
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
    `cargo test --release -p trame-ksy --test lower_work_steps -- --ignored --nocapture`:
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

75. **What bytes and strings are asked for (5.2, points 31, 38, 46
    and 71).** As built in `lower/strings.rs`, to confirm.

    **A number, kept where the field is read.** A plan keeps
    integers only. What an expression asks of bytes or of a string is
    an integer: how long they are (`size`, `length`), one of their
    bytes at a place that is written (`x[0]`, `first`, `last`), the
    least and the greatest (`min`, `max`), the number a string writes
    (`to_i`, in a radix that is written, from 2 to 36). It is worked
    out once, where the field that holds the value is read, in a view
    that is the value and nothing else, what Kaitai holds: up to the
    terminator, without the padding. It is kept in a slot of the
    rule, one for each thing asked of a field, and every use reads
    the slot. What is asked of a value that another structure holds
    is asked of that structure, as any value of it (point 66). What a
    description writes out is asked without reading.

    **A string that an expression makes** is made by the plan when it
    is asked anything else (point 103), which was refused here. When it
    is only compared with constants, which constant it is is
    known from what it is made of: bytes read as text (`to_s`) are a
    constant when they are its bytes in that encoding; a string
    reversed, when the string is the constant reversed; a string
    joined to a constant, when the string is the rest of it; a part
    of a string (`substring`) between two places that are written is
    looked at where the string is read, one slot for each part. A
    constant that an instance names (`ack` for `[65, 67, 75]`) is
    that constant where it is compared, through 8 instances at most.

    **What has no answer** is a file that does not match, only where
    the value is looked for, as for a division by zero: the first
    byte of no bytes, a string that writes no number, a part that the
    string does not have.

    **Refused by name** at this point, and read since point 103 but for
    a radix that is worked out: a place, a radix or the places of a part
    that are worked out; the length of a string in an encoding that is
    not known (`encoding/{name} for a string that is measured`; `to_i`
    and a part in UTF-16 or UTF-32 are read since point 89); a number
    written as text (`n.to_s == "5"`); a made string asked anything
    but which constant it is; bytes behind `process` asked anything;
    and two values that are both read, compared, ordered or joined,
    whichever structure holds them: a plan has no memory for the
    bytes of one while it looks at the other.

    **The cost.** One kept slot for each thing asked of a field, and
    one borrowed where the value is cut inside counted bytes or
    ended by a terminator, against the 32 of a rule (point 70): 33
    things asked of one type are refused by name, with a test.
    `image/png`, 169 rules, fits. Every loop over a value is over
    its bytes, within the bound on the work of a run: twenty
    radixes asked of 300 000 digits is an error, by a test.

    Chosen by the worker where the user guide and the suite are
    silent, to confirm:
    - the length of a string is its characters, whether its bytes
      are well formed or not: in UTF-8 the bytes that do not
      continue a character, in UTF-16 the code units that are not
      the second half of a pair, in UTF-32 a quarter of the bytes;
      one byte each in ASCII, ISO-8859-*, the WINDOWS-125* and
      CP125* pages, CP437, CP866 and KOI8-R;
    - a string writes a number when it is a `-` or a `+` or neither,
      then digits of the radix and nothing else, at least one,
      letters in either case; a number too large wraps at 64 bits.
      The suite says only that text after the digits is an error:
      the `+`, the wrapping and the empty string are the worker's;
    - what no number is, in the slot, is the lowest number of 64
      bits: a string that writes exactly that number is taken as
      writing none;
    - a field that is not read, under a condition that does not
      hold, answers 0 to what is asked of it;
    - `size` and `length` are both taken on bytes;
    - `last` of the type's own repeated bytes is that of the last
      element, and not while the elements are read again;
    - the places of a part are counted in characters; a part the
      string does not have whole, or places out of order, is no
      match where it is looked for;
    - a string reversed is its code points in the other order;
    - a made string joined to a constant that the constant compared
      never starts or ends with is never that constant, and what it
      is joined to is then not asked;
    - the bound of 8 instances through which a constant is named.

    **Measured** by the integrator at the head of the code: the
    gallery, 189 lowered of 194 and 186 with nothing left unread,
    where 184 and 178: `png`, `nitf`, `zchunk`, `uf2` and
    `php_serialized_value` are lowered; Kaitai's tests, 321 and
    319, where 318 and 316; the suite, 304 specifications pass
    where 300 did, 1 356 asserts of 1 372 hold, the engines confirm
    212 of the 331 asserts that the data does not settle, where
    154, and no specification that passed stops passing; the
    corpus, the engines agree on 286 files of 286, where 276, the
    three files of `png` are read whole with the description of the
    gallery, and 61.2 % of the bytes counted are given to a field,
    where 60.4 %. One line of the corpus moves the wrong way and is
    explained in its report: two files of `nitf` that were not run
    do not match, one that is not NITF and one for a field the
    description reads whatever the compression is. Lowering the
    gallery takes 744 672 steps where it took 672 934 (point 74),
    and 0.35 s where 0.32 s.

    Tests that existed were changed where they counted on a refusal
    that is lifted, each given another refusal to count on: the
    example of a description that gives no parser, in the tests of
    `trame-cli` (`src/lib.rs` and `tests/trame.rs`), is a `to_i` in
    UTF-16 where it was one in ASCII; eleven cases of
    `trame-ksy/tests/lower.rs`, three of `lower_arrays.rs`, one each
    of `lower_casts.rs` and `lower_instances.rs`; three lines taken
    out of `lower_lists.rs`, whose case is in the worker's file.

    By the integrator, on the rebase: one case of the worker's tests
    counted on Shift_JIS being unknown to `to_s`, which it no longer
    is since point 71; it counts on KOI8-R. And the list of the
    encodings of one byte for each character, above, is the
    worker's, written before `trame_core::encoding` was below: the
    two are not one list yet.

    **Not done.**
    - Bytes compared with bytes that are both read
      (`_ == records.last`): it would take a loop over two kept
      places, within one stream only. It keeps
      `repeat_until_term_bytes` and `repeat_until_term_struct`
      refused, which would then meet the first fault below;
    - an order between bytes or between strings, which keeps
      `archive/nix_nar` refused, the one description of the gallery
      that a construct of bytes still stops;
    - a number written as text: the worker wrote it, and left it
      out because four tests of `trame-bench` use `n.to_s + "!"` as
      their example of a value no engine confirms. The patch is in
      the worker's notes, outside the repository;
    - a place, a radix or the places of a part that are worked out
      (`to_i` and a part in UTF-16 or UTF-32: point 89); two made strings
      joined to each other; strings with `{}` inside.

    Raised by the worker, not changed:
    - a repetition whose round takes no byte ends (a limit of plans
      that was there): with `terminator: 0x55, consume: false` and
      `repeat: until`, the elements after the first are empty, and
      on a file of the suite one element is read where Kaitai
      expects two. Such descriptions are lowered now, so the limit
      is met one more way; no specification that passes is
      concerned;
    - `switch_else_only`, a choice on bytes whose only case is `_`,
      is worked out as a number (`lower/choices.rs`) and refused;
    - a method with arguments on a value reached through `_parent`
      or `_root` (`_parent.name.substring(0, 1)`) is refused
      `expr/method`; without arguments it is lowered;
    - `strings.rs` has a sum of its own that `lists.rs` has too;
    - the evaluator of the suite does not order bytes against a
      list: 5 asserts of `expr_bytes_cmp` stay not judged.
76. **What an array is asked for as a whole (5.2, points 63, 73 and
    75).** As built in `lower/array_values.rs`, to confirm.

    **Lowered.** The least and the greatest element of an array of
    integers (`min`, `max`), kept in a slot as the array is read. A list
    that an expression writes out, or a computed instance that is one,
    asked how many elements it has, for its first, its last, its least,
    its greatest or the one at a written place, seen as it stands or as
    an array of a type or as bytes. An element that is bytes or a string,
    at a written place of an array that is read, compared with constants:
    which constant it is is kept in one slot for each such place. An
    element of the array of a structure that a field holds.

    **Refused by name**: the least or the greatest of strings, of bytes,
    of floats and of structures (`expr/array: min of strings`); an array
    as a number; the last element of an array of strings, in what says
    how an element of it is read.

    Chosen by the worker where the user guide and the suite are silent,
    to confirm:
    - an array with no element has no least, no greatest, no first and
      no last: no match, only where one is looked for;
    - while the array is read, the least and the greatest are those of
      the elements read so far, the one just read included in
      `repeat-until` and in `valid`;
    - numbers are compared as signed, 64 bits wide (point 22; no longer
      those of eight bytes without a sign: point 87);
    - a list seen as an array of a type has each element cast to it;
    - every number of a list is worked out whatever is asked of it, and
      one that cannot be is no match.

    Two commits of this change hold a panic that the third one after
    them takes out: they are not to be used alone.

    Raised, not changed: `params.rs` works out what is asked of a list
    that is handed to a type without working out its other elements.
77. **A value read later, compared with a constant (points 66 and
    75).** A fault, found on the way and corrected in
    `lower/later.rs`. A structure may ask for bytes or a string that the
    structure above reads after it. The constants that the value is
    compared with were not handed on to the field that reads it: the
    value was then never one of them, and the data was wrong without a
    word. A number asked for the same way and compared with bytes gave
    false, or stopped the lowering with a panic. The constants are now
    handed on, by one line. With the line taken out, three of its four
    tests fail; the fourth holds what was right before.
78. **Bytes and strings that are read, compared with each other
    (5.2, points 31, 46, 71 and 75).** As built in `lower/compared.rs`,
    `made.rs`, `carried.rs` and `until.rs`, to confirm.

    **Two values that are read** are compared, or put in order, where the
    comparison is written: a field keeps where its value starts and how
    long it is, two slots, and a loop walks along the two, one step of
    the run for each byte they share. That holds within one stream. The
    element before the one being read is compared the same way
    (`_ == records.last`, `entries[_index - 1].name`): what is asked of
    it is kept from one round to the next. A byte at a place that is
    worked out (`raw[n]`) is looked at once the place is known.

    **A string that is made** is compared with constants, as before
    (point 75), and more of them are: two strings joined, a string with
    values inside, a number written as text. What is made of constants
    alone is a constant.

    **Rounds that end on an element of no byte.** The last element of a
    `repeat: until` may take no byte. A plan does not keep the fields of
    such a round, so the element is read once more after the rounds.

    **Refused by name**: strings in two encodings; an order in UTF-16 and
    Shift_JIS, where bytes do not say the order of characters; decoded
    bytes compared; a string made of what is read and compared with
    another one that is read; more than 64 pieces in a joined string
    (`MAX_PIECES`), or constants cut in more than 256 ways (`MAX_CUTS`).

    Chosen by the worker where the user guide and the suite are silent,
    to confirm:
    - a value that was not read equals nothing, itself included: only
      `!=` holds of it;
    - strings are ordered by the numbers of their characters in Unicode;
      a byte that is no character stands at its own number;
    - in a joined string, a value inside that is not a string is written
      as `to_s` writes it, a boolean as 0 or 1, an enum as its number;
    - a number written as text is its decimal writing and no other: `05`
      is not 5;
    - a choice whose only case is `_` does not work out what it is made
      on;
    - a place that the bytes do not have is no match where it is looked
      for;
    - a method with arguments is asked of a structure above, or of one
      that is handed, only when its arguments are written out.

    By the integrator: an element that is read once more was compared
    with itself instead of with the one before it, when `valid` names
    both. A file that matches was refused. It is corrected, with a test.

    **Not done**: `(a + b).length`, `n.to_s.length`, and any other
    question asked of a made string; two arrays compared; a comparison
    across encodings.

    Raised, not changed: the last element of an array of strings, asked
    its size in the size of the next one, answers 0; a round of no byte
    whose condition does not hold still ends the rounds, a limit of plans
    (point 75).
79. **Floats in a plan (5.8, points 22 and 30).** As built, to confirm.
    A plan has no type for a float: a number may hold the 64 bits of a
    float of eight bytes. Eleven operations read their numbers so: the
    four of arithmetic, four comparisons (`>` and `>=` are `<` and `<=`
    turned round), and three that change one number into another, an
    integer to a float, a float of four bytes to one of eight, a float to
    an integer. `NumOp::apply` stays the one definition; compiled code
    uses the instructions of the machine and gives the same bits, checked
    by property tests.

    To confirm:
    - what is not a number has one writing after an operation,
      `7ff8000000000000`, in both engines: machines do not agree on one;
    - no operation fails: a division by zero is an infinity, and the
      integer of a float that 64 bits do not hold is the nearest one;
    - the versions of the store do not change: the key and the code of a
      unit without floats are what they were.
80. **Floats as values (5.2, points 22 and 79).** As built in
    `lower/floats.rs`, to confirm. Lowered: a float written out, a field,
    a parameter or an element of an array that is one, `+ - * /`, the
    comparisons with floats and with integers, `to_i`, a choice between
    two numbers, a float handed to a structure or given back by one.
    Nothing in a slot says that it holds a float: the lowering tells it
    from the description, and lets a float through only where what takes
    it knows that it is one.

    **Refused by name**: a float where an integer is wanted (a size, a
    count, a place, a condition); an integer handed to a parameter that
    is a float, and the other way; the remainder of a float (since then,
    point 90); a float in
    an operation on bits or on conditions; a cast of a float; any method
    of a float but `to_i`; `_` for a float that has no name; the least
    and the greatest of floats.

    To confirm:
    - an integer that meets a float becomes the nearest float;
    - `to_i` cuts toward zero, and a float that no integer of 64 bits
      holds, or that is no number, is no match where it is looked for;
    - a division by zero is an infinity, not an error.

    Raised, not changed: the walks that tell what an expression is are
    not counted in the work of a lowering (point 74). Their length is
    bounded by the depth of an expression, and they are only done for a
    description that has floats.
81. **What is left of Kaitai to read (11.1, step 2).** Looked for on
    2026-12-23 with one small description for each construct of the user
    guide, on top of what the two repositories say. Writing is not in
    the list (point 82).

    **The data is wrong**: a `u8` of 2^63 and more is compared, divided
    and written as text as a negative number (point 22): `a > 5` is false
    of 18446744073709551615, though the data shows the right number
    (done since, point 87).

    **Not in the data, or not whole:**
    - a computed instance (`value:`), whatever its type. Expressions use
      it and the data does not have it: the gallery has 819 of them
      (done since, point 86);
    - an instance read in the stream of bytes that were decoded, asked
      from outside (`io: a._io` where `a` has a `process`): left unread;
    - a string in an encoding other than the nine that are known: its
      bytes are given, with the name of the encoding (point 89 reads all
      those of Kaitai);
    - 7 instances of `elf` and `rpm`, 6 of them because a rule keeps 32
      values (read since, point 105).

    **Refused:**
    - `params` on the first type: nothing gives them a value (done since,
      point 85);
    - a `process` that calls code outside the description (done since,
      point 84), and an opaque type (`ks-opaque-types`; done since, point
      95);
    - a string or bytes handed to a type as a parameter;
    - `valid` on a string or on bytes, with other than a constant;
    - a question asked of a value that is made: `(a + b).length`,
      `n.to_s.length`; a float written as text; an array compared with a
      list; a string compared with bytes read as text.

    **The run gives up**: an instance of the first type that is of the
    first type (`cast_to_top`). Every instance is read, where Kaitai
    reads one when it is asked for (point 36).

    Order proposed, awaiting the maintainer: computed instances in the
    data and the `u8`, which are about the data being right; then the
    parameters of the first type, which the demonstration of 11.2 needs;
    the functions of `process` (point 84); instances read when asked for;
    then the strings.
82. **Without writing, until it comes (6.1, 8.0 and 11.1).** The
    maintainer decided on 2026-12-23 that writing comes after discovery.
    On 2026-12-24 the maintainer put it right after the optimised cores
    (11.3), before discovery: what follows then stands only until the
    writer is there.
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
83. **The demonstration on Parquet (11.2).** Readings of the decision of
    2026-12-23, to confirm:
    - all of Kaitai is implemented, for this purpose, when it can be
      read: writing comes later (point 82);
    - the name of a column, its index and the row group are parameters of
      the first type, given when the file is parsed. That makes the
      parameters of the first type part of trame, not of the extractor.

    Looked for in the repository: no description of Parquet or of the
    compact protocol of Thrift, which its metadata are written in; the
    gallery has the variable-length integers (`vlq_base128_le`); no
    Parquet file in the corpus. `trame-codec` has gzip, Zstandard and
    LZ4, and no Snappy; a codec chosen by a value of the file is not
    possible yet: it is step 4 of 11.1.
84. **A `process` written outside the description (5.2, points 44 and
    57).** Decision of the maintainer (2026-12-23): such a function is
    accepted in Rust, the language of trame.

    What Kaitai says: a function is made with the arguments that
    `process` gives, and has a `decode` that takes bytes and gives bytes,
    as many or not (user guide, "Custom processing routines"). Its test
    suite has the functions of four specifications in Rust.

    As built: `Parser::new_with` and `Parser::load_with` take functions,
    each a value under the name that the description uses. A plan names a
    function and never holds it, and compiled code holds the name and no
    address, so that the key of a unit, the cache and what is exchanged
    are those of any plan. Both engines call it in the one place where
    they call a codec. trame starts no program and loads no code.

    Readings, to confirm:
    - a function that is missing is told by name, with every field that
      uses it, before anything is read; one that only an instance calls
      is missing too;
    - a function that says it failed, or that refuses its arguments, is
      no match with its reason, as for a codec, and what it gives counts
      in the bounds of a run;
    - a function that panics ends the run with an error that names it, in
      both engines: no choice goes on past it, and an instance is not
      left out for it;
    - it is made and called anew for each field, and may be called again
      for the same bytes. The time and the memory it uses inside are not
      bounded, nor counted;
    - it is handed integers of 64 bits with a sign, floats, booleans,
      and strings or bytes that the description writes. An enum is its
      number. Bytes or a string of the file, a structure and an array are
      refused by name (`process/argument that is ...`), as are more than
      16 arguments;
    - `_io.pos` in an argument is the position after the bytes of the
      field, as for a key;
    - on a piece of text, a function is refused as any `process` is.

    Of the four specifications, three pass and the fourth holds as far as
    it is judged: it asks for an instance read in decoded bytes from
    outside (point 81; read since, point 92).

    An opaque type (`ks-opaque-types`), a type that a description names
    and does not define, is given in the same way: a function in Rust that
    reads the stream (decision of the maintainer, 2026-12-23; done since,
    point 95).

    Open: how the command `trame parse` is given such a function, since
    it takes no code: it says which are missing and that the library takes
    them.
85. **Values for the parameters of the first type (11.2, points 81 and
    83).** A type with parameters cannot be read from a file directly:
    something must supply them (user guide, 7.10). For the first type it
    is whoever makes the parser: `Parser::with_params` in the library,
    `--param name=value` in the command. The values are constants of the
    lowering: the plan is written for them, and no engine changed.

    Readings, to confirm:
    - every parameter is given a value, exactly one. Kaitai has no
      optional parameter: the demonstration of 11.2, where each is
      optional, needs a boolean beside each, or a rule of trame's own;
    - an integer is one that its declared type holds; a float of 4 bytes
      is the nearest there is; infinity and what is not a number are out
      of range; `bool`, and `b1` without an enum, are `true` or `false`
      and nothing else;
    - an enum takes one of its names, or any number its type holds, named
      or not, as a field does. Of a name written twice in the enum, it is
      the first value;
    - bytes, which are also what a parameter with no type is, are written
      in hexadecimal, two digits for each and nothing between them;
    - a structure, a stream, an array and `any` cannot be given from
      outside, and are refused by the name of the parameter;
    - a parameter that has the name of another, of a field or of an
      instance of its type is refused: which of the two an expression
      names is not said;
    - every fault is told at once, before a file is read, and the command
      ends with 2;
    - a first type that is read again inside a file is handed its
      parameters by the field that reads it, and has nothing of what was
      given from outside. `_root` is still the outermost structure there.

    `_parent.name` finds a parameter of the first type as a computed
    instance: that does for a number and for an enum, and is refused by
    name for a string that is compared and for a case. `_root.name` works
    in both.

    The report on a set of descriptions has no value to give. It counts
    apart the descriptions that need values, neither lowered nor refused:
    3 in the gallery, 7 in the test suite. With values, four of them are
    lowered: `bcd`, `protocol_body`, `params_def`, and
    `params_def_enum_imported`, which has no field to read. The six
    others take a structure or an array.

    Left: a string or bytes handed as a parameter to a type that is not
    the first. It needs a copy of the type for each constant, and no
    description of the two repositories asks for it.
86. **What a description computes, in the data (5.9, point 81).** A
    computed instance (`value:`) is a member of its structure in the
    JSON, among the other instances and in the order they are declared.
    It is worked out by the evaluator of expressions once the fields are
    found, in `trame_core::computed`: no engine has a part in it, and the
    judge of the test suite uses the same code. The judge also holds
    trame to what is written: an assert fails when the data says
    something else than the evaluator. `trame check` computes nothing.

    Readings, to confirm:
    - a structure as a value is written where it is,
      `{"path":"entries/2"}`, and not a second time. The first structure
      is `{"path":""}`;
    - a list written out whose items are numbers that a byte holds is
      bytes, in hexadecimal; any other list, and `[]`, is an array;
    - integers are exact, past 64 bits too, where a plan counts on 64
      bits. A value that is a field of 4 bytes has its digits; any other
      float has those of 8 bytes;
    - an instance whose `if` does not hold is not there, and neither is
      one that is only another name of a field that was not read. One
      that needs such a field is told;
    - what cannot be worked out is not in the data and is told, on
      standard error for the command (`not computed: ...`) and in
      `Data::uncomputed` for the library: once for each structure when a
      value of the file is why, such as a division by zero; once for
      each instance, with how many others are like it, when trame does
      not know how;
    - `_io.pos` and `_io.eof` depend on when they are asked, and Kaitai
      works an instance out when it is first asked for. They are given
      when that moment is known, and told otherwise. A stream as a value
      is told;
    - the steps are bounded: four million, and 256 for each byte and each
      field. Past that the file has no data and an error says so, rather
      than data with holes;
    - a parameter of the first type (point 85) is no field of the file
      and is not in the data; what is computed from it is.

    To settle: the evaluator is exact where a plan wraps, so that a
    product of two `u4` past 2^63 is one number in the data and another in
    a condition. Kaitai leaves both to the language it writes.
87. **Numbers of eight bytes without a sign (5.8, points 22, 42 and
    81).** A `u8` or a `b64` of 2^63 and more was a negative number
    wherever an expression looked at it as a whole: `a > 5` did not hold,
    `a / 2`, `a % 10` and `a.to_s` were wrong, and `valid` and
    `switch-on` took one number for another.

    A plan still keeps 64 bits and says nothing of their sign. The
    lowering tells from the description the least and the greatest number
    that an expression may be. Where both sides are held with a sign it
    writes what it always wrote; where both are held without one, one of
    seven operations that read 64 bits so; otherwise it works them out in
    128 bits. The plan of a description without such a number is what it
    was: of 533 descriptions of the two repositories, 9 changed.

    Readings, to confirm:
    - numbers of any two types compare as the numbers that are written: a
      `u8` of 2^64 - 1 is not equal to an `s8` of -1;
    - an expression in which no such number has a part wraps at 64 bits,
      as before: the product of two `u4` past 2^63 is negative in a
      condition, and `a.as<u8> * b` is exact. The data has the exact
      number in both (point 86);
    - past 64 bits a number is compared as what it is; it is no match
      where it is divided or made a float, or past 128 bits;
    - `.as<u8>` and `.as<s8>` keep the 64 low bits and read them without
      a sign or with one, in a plan and in the data: -1 as `u8` is
      2^64 - 1;
    - a parameter that is a `u8` holds no negative number, and any other,
      or one with no type, no number of 2^63 and more: no match;
    - a field that is `u8` or `s8` by a value of the file keeps which it
      was. An array of both does not, and is refused by name where that
      matters;
    - a value of an enum has the name of the number that the field reads:
      2^64 - 1 and -1 are two names;
    - a function of `process` is handed the 64 bits as they are, as an
      `i64`: `as u64` gives a key of eight bytes back.

    Refused where it was accepted: an instance that depends on `_io.pos`
    and has to check 128 bits (`a * a / 3 - _io.pos`), and an expression
    that needs more than the 32 values a rule keeps. No description of
    the two repositories is among them.

    Left: `to_i` of a string of the file that writes 2^63 or more wraps
    (point 75), so that it is not equal to a `u8` of the same number; a
    float between 2^63 and 2^64 is no integer (`to_i`); a shift by 64 and
    more uses six bits of its count; a size past 2^64 is what is left of
    it.
88. **Every construct of Kaitai, tried (5.2, point 81).** The grammar that
    the compiler of Kaitai accepts was read on 2026-12-23 (revision
    `469a5bcb` of `kaitai_struct_compiler`): the keys of a description,
    its types, the operators and the methods of its expressions, its
    special names, its 35 encodings. Each construct is a small
    description of `crates/trame-cli/tests/constructs.rs`, over the same
    bytes, with the value it gives. An expression is tried twice: in the
    data, and where a plan decides with it.

    Of 598 cases, 472 hold. The 126 others are the list `GAPS` of that
    file, by name, and the test fails when the list says more or less than
    what is missing. No case gives a wrong value: each gap is refused by
    name, or told. They are few families:
    - **a string or bytes as a value** in a plan: given to a type as a
      parameter, made and then asked something, chosen by a condition,
      the least and the greatest of strings, a case or a `valid` that is
      not a constant. A plan keeps numbers only;
    - **encodings**: 26 of the 35 of Kaitai's list, and four outside it
      that its languages read (done since, point 89);
    - **methods and syntax that the user guide does not have**: `to_b`,
      `index_of`, the remainder of a float (done since, point 90), two
      strings side by side, `.5`, `_on`, `ks-zero-copy-substream` (done
      since, point 93, but for `to_b` and `index_of` in a plan);
    - **the stream of another structure**: an instance that reads bytes
      decoded for it (done since, point 92), `_io.pos` and `_io.eof` in
      the data (done since, point 93).

    What these cases do not show, known from the test suite and the
    gallery: an instance read when it is asked for (point 36), opaque
    types (point 84, done since, point 95), a rule that keeps more than 32
    values, and the descriptions that Kaitai refuses and trame accepts
    (point 44, done since, point 94).
89. **Every encoding that Kaitai knows (5.2, points 71 and 88).** As
    built in `trame_core::encoding`, to confirm. The 35 encodings of the
    list of its compiler are read, by all the names it gives them, with
    UTF-16 and UTF-32 whose name says no order, Windows-31J, EUC-JP,
    GB2312, GBK, GB18030 and KOI8-R, which a description hands to its
    language as named. In all of them a string is given as text, compared
    with a constant, ordered against ASCII (point 58), measured, cut and
    read as a number (point 75), and ended by a terminator. This takes the
    place of what points 26, 71, 75 and 78 say of the encodings that are not
    known. Text by any other name is still given as its bytes, with the
    name.

    **A constant is looked for in every way it can be written.** Code page
    932 and Big5 have characters at two places or three, and a text with no
    order said may start with a mark: a plan tries each writing, 64 at most
    (`lower::MAX_WRITINGS`), and refuses the constant by name beyond.

    **The tables.** Those of one byte are trame's own, taken from Python
    and checked against what Perl gives for every byte. Those of several
    bytes are the tables of `encoding_rs`, which follow the Encoding
    Standard, corrected where Python and Java both say otherwise; a test
    compares a digest of every unit with that of Python, and of Java for
    GB18030.

    Chosen by the worker, who asked Python, Java, Ruby, Perl, the C library
    of GNU and JavaScript where Kaitai leaves a name to the language, and
    found that they do not agree. To confirm:
    - **UTF-16 and UTF-32 with no order**: a mark at the start says it and
      is not part of the text; without one the high byte comes first, as
      in Java and Perl. Python takes the order of the machine, Ruby
      refuses. `strz` ends there with one zero byte, as the compiler of
      Kaitai has it;
    - in `UTF-32LE` and `UTF-32BE` a mark is a character, as in Python and
      Perl; Java takes it off;
    - **Shift_JIS stays code page 932** (point 71), as in JavaScript and
      Rust. Python, Java, Ruby and Perl read JIS X 0208 alone by that
      name: five marks are other characters there;
    - GB2312 is that standard and no more, as in Python and Java;
    - GB18030 is its edition of 2022, as in Java and the C library: 19
      units are other characters in Python and Ruby;
    - in bytes that are not text, a character is as long as its first byte
      says, or one byte when the rest is missing.

    **Refused by name**: two strings that are read, compared with each
    other in an encoding that writes a character in two ways, or put in
    order in UTF-16, UTF-32LE or an encoding of several bytes; strings in
    two encodings; `min` and `max` against a bound that is not ASCII.

    Differences from Kaitai that were found, to be taken away since the aim
    is what Kaitai does (5.2): `type: str` with `terminator: 0` in UTF-16 is
    ended by one zero byte there and by two here, as `strz` is;
    `pad-right: 0` is not taken off a wide `strz` there; a constant that the
    encoding cannot write is refused here. All three are taken away since
    (points 99 and 100).
90. **The remainder of a float (5.2, points 22 and 79).** As built, to
    confirm. `NumOp::FRem` has one definition, `plan::float_remainder`,
    for both engines and for the data; compiled code calls it, since
    Cranelift has no instruction for it. The user guide says it of
    integers (`-5 % 3` is 1) and leaves a divisor below zero undefined;
    the compiler of Kaitai hands `%` on floats to each language, and they
    do not agree: Python and Ruby round down, Java and JavaScript cut
    toward zero, C++ has none. Chosen: rounded down, 0 or of the sign of
    the divisor, as for integers. By zero or of an infinity it is not a
    number, and no error.
91. **A plan makes bytes and text (5.2, 5.8, points 75, 78 and 88).** As
    built in `plan/make.rs`, to confirm. A plan kept numbers only, so a
    string that is made, joined or cut had no place to stand: this is what
    most of the gaps of point 88 come from. `Op::Make` joins pieces
    (constant bytes, bytes of the run wherever they stand, one byte that
    is a number, a number in decimal), then changes the whole (from an
    encoding to another, its characters in the other order, some of its
    characters), and keeps the result as a stream of the run. Two slots
    take its address and its length: from there on it is read as any bytes
    are. Text that is made is UTF-8, so two texts are the same when their
    bytes are, and stand in the order of their characters.

    Both engines make them in one place, `Streams::make`. It costs one
    step, one for each 16 bytes joined and one for each 16 bytes that a
    change gives, within the bounds on steps and on decoded bytes.

    **Measured by the worker** on a machine shared with others (release,
    best of 9, `cargo test --release -p trame-jit --lib made::one --
    --ignored --nocapture`): four bytes of the input kept as a stream take
    60 ns compiled and 74 ns by the reference; two pieces and a dash 80 and
    88; the same to UTF-16, 254 and 217. Four bytes that a `process` xors
    take 49 and 79.

    Chosen by the worker, to confirm:
    - a made stream says that it was decoded from no byte
      (`Stream::is_made`), and a field found there ends nowhere in the
      file;
    - an operation has 64 pieces and 16 changes at most; what needs more
      joins streams that were made before;
    - it fails, as a check that does not hold, for a number that is not a
      byte, a piece that is not whole in one stream, bytes that are not
      text, a text that the encoding cannot write or writes in two ways,
      characters that the text does not have;
    - an encoding is its first name in the keys of units and in stored
      code: that name does not change.

    The lowering does not use it yet: that is the next step.
92. **Reading from one stream to another (5.2, points 48, 65, 66 and
    88).** As built, to confirm. An address says its stream, since no two
    bytes of a run have the same one: `Op::At` reads in the stream that
    its two addresses are of, the input, bytes that were decoded or bytes
    that were made, whichever is being read, and the run is back where it
    was after it. So an instance is read in decoded bytes from outside them
    (`io: body._io`) and in what holds them from inside (`io: _root._io`),
    a stream is handed across, and decoded bytes are asked what any bytes
    are: how many, one of them, the least, the greatest, equal to others.

    A plan whose rules neither decode nor make bytes has the code it had.
    In the others, a rule that holds an `Op::At` is another unit, with
    another key, which asks the host for the stream when the addresses are
    not of the one being read.

    Chosen by the worker, to confirm:
    - going from one stream to another takes no step of the budget;
    - an element that an index chooses is decoded again, and what is read
      there is told as being in the one stream: `_io.pos` counts in the
      copy. Bytes that were made are a copy of nothing;
    - `Reason::OutsideAnother` tells a place in the stream where it was
      looked for;
    - a rule keeps no number for an element that is always there, by the
      description alone, and lends again the slots of a key: it is what
      `process_repeat_usertype_dynarg_rotate` needed to stay within 32.

    **Measured by the worker**: 315 of the 320 specifications of the suite
    pass, where 312 did (the three `process_repeat_usertype_dynarg`), and
    1 is not judged; 328 of Kaitai's test descriptions have nothing unread,
    where 325 had. The gallery and the corpus are read as before. The
    lowering of Kaitai's tests takes 12 914 steps, where it took 18 329.
    `compare` in eight pairs of runs shows no line slower by more than 4 %,
    on a machine shared with others.

    Still refused by name: a comparison with a constant and `valid` on
    bytes to be decoded, which look before the bytes are;
    `_io.pos` and `_io.eof` of an element that an index chooses. Raised: an
    instance that an expression names is read even where the expression
    would not reach it (`flag == 1 and far.a == 2`): Kaitai reads the file
    when `far` is outside it and `flag` is 0, trame does not.
93. **Expressions and keys as the compiler of Kaitai has them (5.2, points
    28, 65, 86 and 88).** As built, to confirm. What the user guide does not
    say was read in the compiler (`469a5bcb`), and nothing copied. The list
    `GAPS` of point 88 goes from 93 lines to 67: one was added on the way, a
    number among the types of a choice that has a `size`, which takes all of
    the size here and its own bytes in Kaitai.

    **Expressions** are read by Kaitai's grammar: strings side by side are
    one, `.5` and `5.` are floats, `007` is refused, a word may touch a
    number (`1or 2`), `not`, `and` and `or` are names where no operator may
    stand, a name that starts with `::` is looked for from the first type.
    In the data, a string has `to_b`, bytes have `index_of`, and a list of
    numbers that bytes hold is asked what bytes are. Bounds of trame's own:
    128 bits for a whole number, a finite `f64` for a float, no half of a
    surrogate pair.

    **The stream of another structure** (`part._io.pos`) stands, in the
    data, where the sequence of `part` ended.

    **Keys.** The importer passes over a key that says nothing where it
    stands (`ks-zero-copy-substream`, a terminator on a number, a size
    beside `contents`), and reads the others as the compiler does: `_on`,
    `imports` as one string, a parameter with no name, the booleans and the
    octal numbers of YAML 1.1.

    **Sizes** (`_sizeof`, `sizeof<>`), which replaces what points 28 and 65
    say of a field under a condition: every field counts, there or not, and
    a size in bytes is rounded up. The place of an element in an array still
    takes only what every file takes.

    **An instance with neither `pos` nor `io`** that takes bytes, which
    point 65 left refused, is read where its stream stands when it is first
    asked for, and leaves the stream where it ends: before the field that
    asks for it, when that field asks whatever the file says, or after the
    sequence, in the order of the description, when the structure has a
    stream of its own. Any other is refused by a name that says what is not
    known: a stream shared with what holds it, part of a byte, a field that
    may not ask. Where a stream stands is no longer told in the data when
    such an instance may have moved it.

    Chosen by the worker, to confirm:
    - `index_of` a number that no byte holds is -1; `to_b` of a character
      that the encoding lacks is an error;
    - `_sizeof` of a repeated field is that of all its elements (Kaitai's
      compiler fails on it);
    - what is not bits starts on a byte in a size as it does when it is
      read: `b4`, `u1`, `b4` are 3 bytes, and 2 for Kaitai's compiler (2
      here too since, point 99);
    - two instances with no position that one field asks for are refused
      (read in turn since, point 100).

    **Measured by the worker**: the reports on Kaitai's tests, the gallery,
    the suite and the 303 files of the corpus are the same, byte for byte,
    and so are the steps of the lowering.

    Left, known and different from Kaitai: the arguments of a type with a
    size that name `_io.pos` are worked out before its bytes are taken, and
    after in Kaitai; a list of fields of one byte (`[n, m]`) is a list in the
    data and bytes in Kaitai; `['65']` in `contents` is text here and a byte
    there; `any-of` with one value and `xor` with no parentheses are
    refused. Since then those about arguments, `contents` and `xor` are
    taken away (points 98 and 99).
94. **Descriptions that Kaitai refuses (5.2, points 44 and 88).** As built
    in `trame_core::typing` and `trame_ksy::check`, to confirm. Of the 156
    descriptions of the suite, 43 were refused. Now 144 are, each at the
    place that its file states, in words of trame; 10 are read with a
    warning, as Kaitai's compiler does (the usual name of an encoding,
    `len_` and `num_` before the name of what they measure); 2 have nothing
    wrong, and are only imported by some that have. None of the gallery nor
    of the rest of the suite is refused.

    **What is looked at**: the text of each file (keys, ids, bytes,
    versions, a key written twice), then what the importer says, then what
    each expression is and what its place wants, over all the files. All the
    faults found are told at once, one line for each. A library that no file
    holds is looked at in the same way when a parser is made of it. A type
    that is not found is a fault, but in a description that sets
    `ks-opaque-types`.

    Chosen by the worker, to confirm:
    - the command tells the warnings with `--warnings` only, and the library
      with `Parser::warnings`;
    - some of what Kaitai refuses is taken: a whole number for a parameter
      that is a float (point 80), `contents` with `valid`, several keys of
      `valid` together, `valid: {}`, `zlib(...)`;
    - a parameter with no type is bytes here, as the user guide says, and a
      whole number in the lowering (point 73);
    - an expression, with the values it names, is followed through 256
      levels at once; a chain of instances has no bound;
    - `ks-version` is taken from 0.6 to 0.12;
    - what composites, type parameters and layers hold has no kind: nothing
      is told of it.

    **Measured by the worker**: the reports on the gallery, the suite and
    the corpus are the same but for one line, the description
    `imports_params_def_enum_imported`, of which the refused expressions
    are named otherwise. The check of the whole gallery takes 38 ms, beside
    64 ms to read it.
95. **A type read by a function that is given (5.2, 5.9, points 84 and
    88).** As built, to confirm. A description that sets `ks-opaque-types`
    may name types that nothing defines. What reads one is given to the
    library by the name of the type, as a function of `process` is (point
    84): `Functions::with_type`, with something written in Rust that is
    shown the bytes from where the type stands to the end of what it stands
    in, and says how many it read and what it found
    (`trame_core::plan::Reader`, `trame_core::found::Found`). The parser of
    another description is one (`Parser::into_type`, `Parser::type_of`).
    Both engines run them, and those that are missing are told, by name and
    place, before anything is read.

    The four descriptions of the suite that name such types are lowered,
    and the suite is refused none: 332 of 332. Two more specifications pass.

    Chosen by the worker, to confirm:
    - the name is the whole path as it is written, `a::b`; a type that the
      description defines or imports comes first; what the first type of a
      description says holds for all of that description;
    - such a type is handed neither `_root` nor `_parent`, as in Kaitai; a
      parser given as a type keeps its own `_root`;
    - a plan may ask what was found for numbers only (whole numbers of 64
      bits with a sign, booleans, `size`, `length`, `first`, `last`, `min`,
      `max`, `to_i`). A member that was not found is no match where it is
      needed. The rest is refused by name: an element by its number, a
      stream, text to compare. What is computed for the data sees all of
      it but the stream;
    - it takes steps as what is decoded does, for the bytes it read and
      those it found; what nests more than 1024 deep ends the run;
    - a parser as a type takes its steps from those of the file, and nests
      as if it were read there. For each list of arguments one is made, for
      1024 steps, and 64 are kept from one run to the next. Past 256 levels
      it reads on a thread of its own;
    - arguments that do not fit the parameters are no match, since the file
      may say them;
    - the stored form of a library stays at version 3, with one tag more.

    **Not done**: strings and bytes that a plan asks of such a type; what a
    parser given as a type leaves out or cannot compute is not told; a type
    with arguments inside another that is repeated takes 1024 steps each
    time, so many small records may use up the steps of the file; `trame
    parse` cannot be given a function (point 84).

    **Measured by the worker**: the reports on the gallery and on the
    corpus are the same. 1395 asserts of the suite hold, of 1407 judged,
    where 1393 of 1405 did.
96. **Floats, lists, choices and cases that are worked out, in a plan (5.2,
    point 88).** As built, to confirm. The 17 constructs of this group that
    a plan did not say are said, with no change to an engine: elements,
    `min` and `max` of floats, read or written in a list; a choice made on a
    float; a case that is any expression; two lists compared or put in
    order; `index_of`; anything asked of one of two arrays, structures or
    streams; a key of `xor` that is a list worked out, or one of two.

    One behaviour was not that of Kaitai and now is: a number or bits among
    the cases of a field that has a size, a terminator or a `process` is
    read as if the field had none.

    Chosen by the worker, to confirm:
    - with something that is not a number among several floats there is no
      `min` and no `max`: no match where one is asked for. One float alone
      is its own, whatever it is;
    - a whole number beside a float in a list is a float, in the data too;
    - cases are tried in the order of the description, where Kaitai sorts
      them by their text: it matters only when two are the same;
    - two lists of numbers larger than bytes are compared as bytes are,
      where Kaitai compares no arrays;
    - `index_of` a number that no byte holds is -1; of bytes that were not
      read, no match. A list whose items may not fit a byte has none;
    - a list with an item that may not fit a byte is a key of `xor`, and no
      match where one does not.

    **Left**: a whole list handed to a type; a whole array that is read, as
    a value; the fields that a choice makes of floats and that an array of
    such fields holds; an alias of a structure under an `if`, which is
    followed without it; in the data, `(c ? 3 : 2.5) / 2` divides whole
    numbers where the first side is taken, and Kaitai divides floats.
97. **What an expression does not reach is not asked for (5.2).** As built,
    to confirm. Kaitai reads an instance when something asks for it. Past an
    `and` or an `or` that is settled, in the side of a `?:` that is not
    taken, in a later case, under an `if` that says no, by an array with no
    element, nothing asks. A plan now tries such an instance: one that
    cannot be read is left out, and there is no match only where something
    reaches it. An array that is an instance is no longer needed because it
    is named.

    Chosen by the worker, to confirm:
    - a computed instance whose `if` says no is 0 in a plan when its value
      names an instance that may not be there;
    - an instance that depends on where the stream is, first named where it
      may not be reached, is refused to the fields that follow and name it:
      where it is read depends on the file. Neither the gallery nor the
      suite has one.

    **Measured by the worker**, for this point and the one before: the
    reports on the gallery and on the corpus are the same; the engines
    confirm 312 asserts of the suite, where they did 306. Lowering the
    gallery takes 829248 steps, where it took 746215, almost all of them
    more for `elf`, and 10 % more instructions.
98. **A description says what the compiler of Kaitai reads in it (5.2,
    points 93 and 94).** As built, to confirm. The importer was read again
    beside the compiler, key by key, and what differed is taken away:
    - in a list of `contents`, a text that is a number and nothing else is
      that byte: `['65', '0x42']` is `AB`. Numbers are those of YAML 1.1;
    - `off`, `no`, `yes` and `on` are booleans before a key asks for
      anything, so `0: off` names a value `false`; `.5` is a number; a key
      with nothing after it is refused, not an empty text;
    - `xor`, `rol` and `ror` with no parentheses, and `zlib` with some, are
      functions of these names; `()` with nothing inside is refused; a comma
      may stand after the last argument of a type, not of a process;
    - refused by name, as there: an encoding on what is no string; an enum
      on what is no integer; `valid` said in several ways, in none, or
      beside `contents`; `process` or `parent` where nothing takes them;
      `process` on a structure with no size; `doc` in a choice.

    **Left**: an alias of YAML, `process` beside `contents` or `valid`, and
    `process` on a string among the cases of a choice are refused, and
    Kaitai reads them; `id: on` names a field `on`, and `true` in Kaitai;
    what is imported is looked for among the descriptions that a file
    imports itself, and Kaitai looks among all that are loaded.
99. **Paths, terminators, sizes and arguments as in Kaitai (5.2, points 89
    and 93).** As built, to confirm; no engine changed. Each of these gave
    another value than Kaitai, or was refused:
    - each name of a path of types is looked for outwards, from the type
      that the name before it found;
    - `include: true` with `consume: false`: the value has its terminator,
      and what follows is read from the terminator on;
    - a `terminator` that is written is one byte in any encoding; only a
      `strz` that says nothing ends at a zero as wide as its characters;
    - `_sizeof` and `sizeof<>` add up bits with nothing between: `b4`, `u1`
      and `b4` are 2 bytes, though reading them takes 3;
    - what a type is handed is worked out once its bytes are read, when they
      have a size or a terminator: `_io.pos` is past them. So it is for a
      type that a function reads (point 95).

    Chosen by the worker, to confirm:
    - padding with the byte that ends a string is not taken off, as there;
    - a field that keeps its terminator and leaves it, repeated to the end
      of the stream, never ends in Kaitai, and is no match here;
    - an instance that depends on where the stream is, and that these
      arguments may be the first to ask for, is refused by name where it is
      not known which of two moments comes first.
100. **Bits, streams and instances with no position, from one structure to
    the other (5.2, points 51, 65 and 93).** As built, to confirm; no engine
    changed.
    - The bits left of a byte stay with the stream, as in Kaitai: a
      structure that shares it starts with them, and leaves its own. The
      rule of a type is written once for each count of bits taken where it
      starts. This replaces what point 51 says of where trame differs.
    - An instance with neither `pos` nor `io` is read where Kaitai reads it
      in more cases: several that one field asks for, in the order in which
      its expressions do; beside part of a byte that it passes; in a
      structure that is the last thing read of the stream it shares.
    - `_parent._io.pos` and `_root._io.eof`, asked by a structure that reads
      from the same stream, say where it is then: they said where it was
      when the structure began. `xs[i]._io.pos` is told.
    - A choice with a size and no case for the value is all the bytes
      counted, its terminator and its padding too; with a terminator and no
      size it reads nothing.
    - A string is never a constant that its encoding cannot write, where the
      description was refused.

    Chosen by the worker, to confirm: an element that is not there is no
    match, whichever stream it reads from; `_parent._io.pos` in a type read
    in the same stream under a `parent` key is refused.

    **Still refused, by name**: `repeat-until` over structures that may take
    less than a byte; an element read again that shares a byte with the one
    before; `_io.pos` once an instance has moved the stream; an instance
    with no position that starts with bits after part of a byte, that a
    field which may not ask asks for, or of a structure that is repeated or
    has others after it; the stream of one type of a choice with no bytes of
    its own; where a stream above stands, in a type that is read both in
    that stream and in bytes of its own; an order against a constant that
    the encoding cannot write.

    **Left, a wrong value**: a computed instance `_io.pos` of a structure
    with no size, first asked for by a field of another structure once more
    was read, is in a plan where its structure ended, and in Kaitai where
    the stream is. The data says that it is not known.

    **Measured by the worker**, for this point and the two before: all 1405
    asserts of the suite hold, where 1402 did, and 316 specifications pass,
    where 315 did; the report on the corpus is the same.
101. **What a file holds, in memory (5.9).** As built, to confirm. The
    library gives the values themselves (`Parser::values`), and the JSON
    of `trame parse` is what they print: one walk makes both, and what a
    type read by a function found is there too. Text and bytes are
    borrowed from the file, or from what its bytes decode to, wherever
    nothing had to change.
    - A name that comes twice in a structure or a map is there twice, and
      a look by name gives the last.
    - A whole number is there whatever its size, a float of four bytes is
      told from one of eight, and a structure that stands elsewhere is
      its path.
    - What holding a found value takes is counted before it is made, at
      most: a small file that says the same bytes many times is stopped
      before they are written.
102. **JSON and YAML as the data they write (5.9, points 40 and 53).**
    The decision is the maintainer's; how it is done is to confirm. A
    piece of a text may say what it is worth (`Meaning`): a constant, a
    number in a base, a text some pieces of which stand for something
    else, a character by its number, a list, a map. A structure that
    holds one value without a name is that value, so a file of JSON is
    its tree. A name that may come several times in a text is an array
    where the first one stands, and is absent when there is none. The
    stored form of the model is at version 4.

    **Held against others**: JSON against `serde_json`, tree by tree and
    to the bit, on the examples of the RFC, on texts made from a seed and
    on what cuts and alters them; YAML against `saphyr`, in the same way.

    Chosen by the worker, to confirm:
    - a whole number that 64 bits do not hold is the nearest float, and
      `-0` is the float that keeps its sign;
    - what JSON has no value for has no data: `1e999`, half a character
      of UTF-16, bytes that are not UTF-8. The library says where and
      why; a check alone still answers that the file matches;
    - a key that comes twice is there twice, in both syntaxes;
    - the scalars of YAML are those of its core schema, its keys too;
    - a type read by a function is a value of the text that holds it,
      with a name or without.

    **Not read, of YAML**: the flow style (`[a, b]`, `{a: 1}`), anchors
    and aliases, tags, block scalars (`|`, `>`), a scalar on several
    lines, several documents in a file. Such a file is not one that the
    structure of the model matches.

    **Refused, by name**: a meaning on a piece that may be missing, in a
    type that is not text, or in another encoding than ASCII and UTF-8.

    The two syntaxes are structures of the model (`model::known`), read
    through the library: a `.ksy` has no way to say what a text is worth,
    and `trame parse` takes a `.ksy` only.

    A pass writes the small rules of a text where they are read, and
    makes a choice whose alternatives start with different bytes a switch
    on the next one: the same files are read and the same fields found,
    and JSON nests 168 deep before it is an error, where it did 113.
103. **Bytes and strings as values of a plan (5.2, points 31, 50, 75 and
    98).** As built in `lower/values.rs` and `lower/elements.rs`, to
    confirm. A value that is bytes or a string is two numbers: where it
    starts and how many bytes it is. What a field reads has them already.
    What an expression makes (strings joined, reversed, cut, a number
    written as text, bytes read as text) is written by the plan in a
    stream of its own, and asked and compared there as what is read is.
    A string that is made is in UTF-8.

    So bytes and strings are compared with each other and put in order,
    whatever their encodings; handed to a type; what `valid` says of a
    field; the key of `process: xor`; what a choice is made on, and its
    cases; an element of an array or of a list, at a place that is worked
    out, the least and the greatest included. The list of constructions
    of Kaitai that were tried and did not work
    (`trame-cli/tests/constructs.rs`) was then empty. It was a list of
    what was thought of: point 106 fills it again from what the lowering
    refuses.

    Chosen by the worker, to confirm:
    - a value that was not read, its `if` not holding, can be part of
      nothing that is made, which is no match. Of one that is compared,
      only `!=` holds; a choice made on it takes its default; it may
      stand in a list, which then has no least and no greatest;
    - strings in two encodings are compared as text, in UTF-8; bytes that
      are not text in their encoding are no match there;
    - text that is made of bytes and compared with a constant is not
      checked to be text: `b.to_s("UTF-16LE") == "a"` is false on bytes
      that are no text, where the evaluator has an error;
    - a field in ASCII compared with one in UTF-8 is compared as its
      bytes stand;
    - Kaitai builds a list before it asks anything of it: every value of
      it is made, and one that cannot be is no match;
    - a parameter that declares no type takes bytes, as the guide of
      Kaitai says: a description that hands it a number or a string is an
      error, told as it is read. A library of the model that was not read
      from a description may hand it a string or a number;
    - a key of `xor` of no byte is no match;
    - the cases of a choice are looked at in the order they are written;
    - an instance that asks where the stream stands is worked out once,
      where it is first asked for, as Kaitai does. One whose `if` did not
      hold has no value yet, and is asked again;
    - an order against a constant that the encoding of a field cannot
      write is answered, in UTF-8; `==` with it is false.

    **Refused, by name**: an instance that is a list, or one of two arrays
    or structures, and that asks where the stream stands; a list with an
    item that is worked out, compared with bytes (`[n, 3] == b`); an
    element of an array that a type is handed, where something is read;
    more than 32 values kept in one type. Kaitai reads all of these. A
    radix that is worked out, and bytes or a string handed to a function
    given to the library, were refused too and are read since (point 106).
104. **Instances without end, and what passes a bound of a run (5.2, 5.6,
    points 36, 48 and 52).** As built in `plan/same.rs`, `plan/bound.rs`,
    `lower/again.rs` and `lower/endless.rs`, to confirm. Kaitai reads an
    instance when it is asked for; trame reads them all, so a structure
    that holds itself had no end, and a long list ended the run.

    - **A structure that is being read is not read again.** An instance
      whose type may lead back to itself first asks whether what it would
      read is being read around it: the same type, in the same byte order,
      at the same place of the same stream, in a view of the same size,
      handed the same values. It then reads nothing, an expression that
      asks something of it asks that structure, and the data has the way
      to it: `{"path":"node/then"}`.
    - **An instance that passes a bound is left out**, and why is told: it
      is nested too deep, reading it takes too many steps, decodes too
      many bytes, or what reads its type gave up. The file matches. Where
      something that the file needs passes a bound, it is still an error.
    - **What is tried has steps and room of its own**, as many as the rest
      of the file: it takes nothing from what the file needs, and a run
      takes at most twice what it took. Once they are spent, each
      instance that comes after and asks for a step is left out.
    - Checking and parsing leave out the same instances, in both engines.

    So a list of 5000 nodes, each an instance of the one before, is not
    read whole: 145 nodes are, and the next is left out.

    Chosen by the worker, to confirm:
    - `_parent` does not tell two structures apart, unless a value of it
      is asked for;
    - the outermost structure is known to be the same as one that reads
      its type again only when it knows, where it starts, all that this
      one would be handed. Otherwise it is read once more, and what is
      inside that one is found;
    - a structure that is found and is not what `valid` wants of the
      instance is no match, and is not read again;
    - an instance with no position that follows one that was found is left
      out: where the stream would stand is not known;
    - the ways written in the data take 4 MiB, and 256 bytes for each byte
      and each field of the file, at most: past that the data is an error.

    **Not found to be the same**, and so read until a bound: a repeated
    instance, as where its elements end is not known before they are read;
    one in decoded bytes, or handed bytes or a string that are made, as
    each time makes a stream of its own; a type that comes back to itself
    through another description that reads it as an opaque type.
105. **Every description of the gallery read whole (5.2, points 38, 56, 70,
    74 and 75).** As built in `lower/{later,scope,arrays,paths}.rs`, to
    confirm. Two descriptions still left instances unread, `elf` and `rpm`,
    as a rule would have kept more than 32 numbers. The bound has not
    moved: fewer numbers are kept.
    - A slot is used again once its number is of no use: those handed to a
      structure once it is called, those that say where an element is once
      it is read.
    - An element read again is handed only what the values asked of it
      need, and leaves unread the instances that need the rest. A structure
      that is read for good is not handed what only an element read again
      uses.
    - An element of an array of one steady size, as the section headers of
      `elf`, is found by its place: those before it are not read again.
    - A value of `_root` has one name however far it is asked from, where
      it had one for each way to it.

    The 191 descriptions of the gallery that need no values for their
    parameters are now read with no instance left unread
    (`trame-ksy/tests/lower_gallery_whole.rs`, where the submodules are).
    The most numbers kept by a rule are 30, in `gguf`.

    Chosen by the worker, to confirm: a bound of its own on the elements
    read again for one element, `MAX_AGAIN`, 32. The slots are used again,
    so the bound on numbers no longer stops an array whose elements each
    ask for two of another.

    **Corrected on the way**, three wrong readings that were there before:
    - a type of a choice could be asked for a value after it was written,
      and did not give it;
    - a computed instance kept for several uses was handed 0 for what it
      needs, when the first use was one that could wait. What a kept
      instance needs is now needed as soon as anything that names it
      needs it;
    - two values that are one number, one needed at once and one later,
      were taken for each other. A number that was handed is now used
      again only by what needs it no sooner.

    **What it costs**, by the worker, medians of five runs built for
    release on a machine that did other work, one description and one
    file each time; the program that measures is not kept:

    | File | Compiled, before | after | Reference, before | after |
    |---|---:|---:|---:|---:|
    | `libc.so.6`, 2.1 MB | 178 µs | 348 µs | 2.19 ms | 2.80 ms |
    | `libz.so`, 113 KB | 16.1 µs | 20.2 µs | 232 µs | 197 µs |
    | `/bin/ls`, 142 KB | 43.0 µs | 23.4 µs | 307 µs | 225 µs |

    A library takes longer because more of it is read: the instances that
    were left out. That `libc.so.6` takes twice as long is for the pass
    over the compiled engine to look at.
106. **What a function is handed, and what is left of Kaitai (5.2, points
    84, 88, 95 and 103).** As built in `plan/function.rs` and
    `lower/lists_handed.rs`, to confirm. A function of `process`, and one
    that reads a type the description does not define, are handed what the
    run holds: a string or bytes that are read or made, and lists, of
    numbers, conditions, floats, strings, bytes or other lists, as
    `Arg::List`. What a list is made of is told from the description, as
    Kaitai does: one whose items are all numbers of one byte is bytes.
    What is handed is looked for where the function is called, once for
    both engines, and costs steps; what is not there is no match. The
    radix of `to_i` may be worked out.

    Chosen by the worker, to confirm:
    - an array is handed as far as it was read, to its own elements too;
      one of no element is an empty list, one that was not read is no
      match;
    - `[]` alone is refused, as nothing says what it is a list of; cast to
      an array or to bytes, it is handed;
    - a list of integers and floats is a list of floats; an enum is handed
      as its number, and a `u8` as 64 bits with a sign;
    - a string declared ASCII is handed when its bytes are UTF-8;
    - 16 lists hold one another at most, and 16 384 expressions at most
      are looked at to say what a list is made of;
    - an element that is handed costs a step, and so do 16 bytes of text;
      making the record of an element costs 2 steps and 24 bytes;
    - a type given by another parser (`Parser::into_type`) takes no list.

    **What is left.** The list of point 88 was empty, and the lowering
    still refused by name much that Kaitai reads. Each name that it can
    refuse with was tried with a description that gives it. Those to which
    Kaitai gives a value are in `trame-cli/tests/constructs.rs` again, 92
    of them, each with an example that is run and the name by which trame
    refuses it: the test fails when one starts to be read, or is refused
    by another name.

    | What it is about | Constructions |
    |---|---:|
    | bits | 5 |
    | an element of a list that is computed | 8 |
    | an array asked while it is read, or read again | 10 |
    | a choice of types as a value | 13 |
    | casts, and parameters of any type | 10 |
    | values compared | 13 |
    | where a stream stands | 11 |
    | instances with no position | 12 |
    | `process`, and what a function is handed | 6 |

    The other four are worked out by a plan and not in the data.

    **Checked with Kaitai itself**, by the integrator, outside this
    repository: each description of `constructs.rs` was compiled by the
    compiler of Kaitai (the package `kaitai-struct-compiler` of npm,
    0.12.0-SNAPSHOT20261126.191537.469a5bc) to Python and run on the same
    bytes.
    - Of the 92, 85 give the value that is written there. One more is
      compiled for Nim and Perl alone. Six are refused by the compiler for
      every language (`to_b`, which its check of expressions lacks though
      Python and Java have it, and lists that are not constant compared
      with bytes): they are not left to do, and leave the list with the
      work on their theme.
    - Of the 809 cases that trame reads already (what functions are
      handed is not among them), 750 give the same. For the 59 others:
      trame writes otherwise an enum, a structure that is named twice and
      a text that is none; it takes what the compiler refuses for Python
      (`index_of` and `to_b`, two lists compared, two conditions put in
      order, `to_s` of a list, `_on` beside a choice, a list as a key of
      `xor`); a choice made on a condition is misread by the Python that
      is generated; a remainder by zero is an error in Python; and Python
      reads `UTF-16` and `SJIS` as point 89 says, and does not know two
      names of encodings that the compiler lets through.

    **Decision of the maintainer (2026-12-24)**: a function in Rust is
    handed a structure as its data, the tree that the JSON writes; an
    array of structures as the list of these trees; a stream as its bytes
    and the current position. Kaitai hands the objects they are. Three of
    the 92 waited for it.
107. **Fewer elements than none (5.2, point 48).** Kaitai counts from zero
    up to the number: a count below zero is an empty array, in every
    language it writes. trame gave up on the file. The lowering now makes
    such a count zero, and the operation of a plan is as it was. A count
    without a sign that is 2^63 or more is not below zero: no stream
    holds as many elements, and the file does not match.

    Found by reading files broken at random with both programs, eight of
    9 500 made from the corpus: a model of Quake and a shapefile, whose
    counts are read with a sign.
108. **A position past the end of its stream (5.2, points 36 and 48).**
    Kaitai goes there without a word, and what reads no byte is read:
    bytes of size 0 or to the end of the stream, an array of no element,
    a structure that has only computed instances. trame left such an
    instance out, as if it were not there. An `Op::At` whose position is
    past its end now reads as at its end, where nothing is left, in both
    engines. A position before the start of the stream still is no place.

    An instance that asks for one byte there is left out as before, and
    the reason is the same: its position is not in its stream.

    Readings to confirm:
    - it is what the runtimes in Python, JavaScript, Ruby and C# do, and
      the one in Java over a file; over bytes in memory, that one
      refuses the position;
    - `_io.pos` asked there is refused by name, as everywhere where it
      depends on when it is asked. Where it can be told, in a stream of
      its own, it is that of the end, and in Kaitai too: the structure
      then has a stream of no byte.
109. **Many files over many machines (5.8, 8.4 and 11.3).** Readings of the
    decisions of 2026-12-24, to confirm:
    - one unit of work, whatever carries it: a format named by the hash of
      its plan, and a file, or a part of one. What it gives depends on
      nothing else, so it may run anywhere, run twice, and its results are
      put back in the order of the files. The same unit serves the threads
      of one process, the processes of one host and several hosts;
    - a compiled format goes to a host once: the host asks for it by its
      hash, keeps it, and compiles it from the plan when nobody has it. A
      file is not sent through the one who shares the work out when the
      hosts can read it where it is;
    - the order: the cores of one machine with the pass over the engine
      (11.3), which settles what a unit is; writing; then processes and
      hosts, before discovery, whose populations and evaluations are units
      of the same kind;
    - the operator comes last, and is thin: it starts and stops workers
      that also run without it. What it runs, a batch to read or a search
      to come, is described by a resource of its own;
    - points 13 (who may write to the shared cache) and 14 (one version of
      Cranelift for one run) are to be settled before a compiled format
      goes from one host to another.
110. **The design of the judge (6, 9 and 11).** For the maintainer. The
    questions, a proposal for each and what a study of the literature and
    of the tools of section 2 says of them are in
    [`design/judge.md`](design/judge.md). Nothing there is decided, and
    section 6 stands as it is until it is. What is agreed is written in
    section 6, and answers points 10 and 11.
111. **An instance that another one asks for, and that other is not there
    (5.2, points 48 and 108).** Found by reading files broken at random
    with trame and with the compiler of Kaitai: an instance that stands at
    a place of its own was lost with the first one that asked for it, when
    what is read in that one takes a size or ends with a terminator. It is
    read by itself now, as anywhere else.

    Two differences found with it are Kaitai's in Python, and are not
    followed, to confirm:
    - a list that fails at one of its elements is kept in part, so whoever
      asks for it a second time is given the elements read until then.
      trame says that the list was left out (`section_names` of an ELF
      file, `type_name` of a DEX file);
    - `x.as<t>` is not checked, and a member that two types have by the
      same name is read from the other one. trame says what the structure
      is and that it is no `t` (`name_as_str` of a Java class).
112. **When an instance is asked for, and what is read as Kaitai reads it
    (5.2, points 78, 103 and 106).** What was left of the differences found
    by comparing trame with the compiler of Kaitai, as built, to confirm.

    Read since: aliases of YAML, and keys merged under `<<`; `contents`
    with a `process`; a name of a type looked up among all the
    descriptions that are loaded; a string of a choice whose bytes are
    decoded; an integer where a float is taken; what an instance kept, told
    in the data whoever asked for it first. The place where a stream stands
    is that of the first who asks, within one structure. Three of the 92
    constructs of point 106 are read with them: a choice of floats that is
    compared, `contents` with a `process`, a string of a choice with one.

    Refused by name, where trame would give another value than Kaitai:
    - an instance that depends on where the stream stands, asked for by
      another structure once the stream has moved (what point 103 said was
      wrong is this one), or by a field that is begun, or by a field
      before it and after;
    - what is handed to an element of an array, and that this element may
      not ask for;
    - lists of lists of floats; an item at a place that is worked out of a
      parameter that is a list; a list that says `_io.pos` itself.

    Chosen, to confirm:
    - an instance whose `if` says no is no match for whoever needs it.
      Bytes and strings under such an `if` are equal to nothing, and a
      computed number is a number whatever its `if`;
    - an integer handed to a parameter that is a float, or in a list
      handed to `f8[]`, is a float; a choice between numbers with no case
      that holds is 0.0 where a float is asked;
    - the aliases of a file stand for 2^20 nodes at most, and what an alias
      gives has the lines of its anchor;
    - an argument that cannot be worked out and that nothing uses is no
      error;
    - a name is looked up among the imports of the description, then in the
      order the descriptions were loaded; Kaitai has the second rule only;
    - `contents` with a `process` is bytes of that size and a `valid`;
    - who asks first is looked for 32 structures deep.

    More lenient than Kaitai: a condition between lists of different types
    is read, and the explicit tags of YAML are passed over.
113. **The repository before writing (11.3, 13).** For the step that the
    maintainer asks for before files are written back: what stands in the
    way today, and what is done about it. The order below is accepted by
    the maintainer (2026-12-24), who adds that the refactorings come before
    what follows, and that the number of tokens is to be optimised too.

    What is seen, on this commit:
    - the tests have more lines than the code: 98,699 in `crates/*/tests`,
      85,451 in `crates/*/src` (`find ... -name '*.rs' | xargs cat |
      wc -l`), in 156 programs that are each linked
      (`ls crates/*/tests/*.rs | wc -l`);
    - they write the same helpers again: `fn refused` is in 43 places,
      `fn library` in 39, `fn read` in 34
      (`grep -rhE '^(pub )?fn refused\(' crates/*/tests | wc -l`);
    - `trame-cli/tests/constructs.rs` holds every construct and the list of
      those that are missing: each branch that adds one meets the others
      there;
    - this section is 3,900 lines of a brief of 4,900: what is decided,
      what was built and what is open are read together, by whoever starts.
      It is 230 kB of the 290 kB of the brief, which `CLAUDE.md` asked to
      read first (`wc -c BRIEF.md`);
    - nothing runs the checks but whoever works: there is no `.github`;
    - what serves to integrate is not in the repository: the tests run side
      by side, the checks commit by commit, the comparison with Kaitai's
      compiler, the measures of coverage. It is lost with the machine.

    In this order:
    1. a crate for the tests alone, with one way to say a description, the
       bytes and what is expected, by both engines; then fewer and larger
       test programs, by theme;
    2. the constructs as one small file each, the missing ones included, so
       that a branch adds a file and touches no list;
    3. the tools of integration in the repository, as commands with a name
       (`cargo xtask`): check, measure, compare with Kaitai, break;
    4. the checks run by GitHub for each pull request;
    5. what is settled moves from this section to the ones it is about, or
       to a page for each part of the engine; here stays what is open;
    6. in the code, what is written twice: the lowering of numbers, floats,
       strings and lists, which follow the same expressions, and the data
       worked out apart from the plan. It is the largest and the least
       sure: to be looked at before it is promised, with writing in mind,
       which needs the same walk the other way.

    For an agent, what counts is what it must read before it starts, what
    it must run to know that it is right, and what it shares with another
    one at work: 5 shortens the first, 1, 3 and 4 the second, 2 the third.
    All three are tokens. To judge the step, they are measured before and
    after, in bytes, which anyone can count again: the documents read at
    the start, the file opened to add one construct, and what the checks
    print when all is well.

    To confirm: the lots of Kaitai that are being written are finished and
    integrated first, since moving files under them would cost more than it
    saves; what touches none of their files starts at once.

## 15. References

The research behind this brief is summarised in
[`docs/research/final-research-report-2026-12-22.pdf`](docs/research/final-research-report-2026-12-22.pdf).

- BinaryInferno, NDSS 2023:
  https://www.ndss-symposium.org/wp-content/uploads/2023-131-paper.pdf
- BitInfer, IEEE COMPSAC 2025:
  https://ieeexplore.ieee.org/document/11126590/
- PVParser, ACM CCS 2026: https://arxiv.org/abs/2608.16403
- NEMESYS, WOOT 2018:
  https://www.usenix.org/system/files/conference/woot18/woot18-paper-kleber.pdf
- LearnPADS, POPL 2008:
  https://www.cs.princeton.edu/~dpw/papers/learningpopl08-final.pdf
- Minimum Description Length Revisited, 2019: https://arxiv.org/abs/1908.08484
- The Minimum Description Length Principle for Pattern Mining, a survey, 2020:
  https://arxiv.org/abs/2007.14009
- Tutorial on Practical Prediction Theory for Classification, JMLR 2005:
  https://jmlr.org/papers/v6/langford05a.html
- Generalization in Adaptive Data Analysis and Holdout Reuse, 2015:
  https://arxiv.org/abs/1506.02629
- Checksum synthesis, PLAS 2020:
  https://www.eecs.tufts.edu/~chandler/checksums2020.pdf
- DP-Reverser, USENIX Security 2022:
  https://www.usenix.org/system/files/sec22-yu-le.pdf
- Partition crossover, FOGA 2015: https://dl.acm.org/doi/10.1145/2725494.2725497
- Partition crossover, GECCO 2018:
  https://exhauro.uma.es/sites/default/files/inline-files/pap427s3-file1-3.pdf
- Down-sampled lexicase selection, 2021: https://arxiv.org/abs/2106.06085
- Informed down-sampled lexicase selection, 2024: https://arxiv.org/abs/2301.01488
- Semantic backpropagation, IEEE TEVC 2015:
  https://gpbib.cs.ucl.ac.uk/gp-html/Pawlak_2014_ieeeEC.html
- Adaptive operator selection with dynamic bandits, GECCO 2008:
  https://www.cs.ubc.ca/~hutter/EARG.shtml/earg/papers08/pap333s1-dacosta.pdf
- Neural-guided genetic programming seeding, NeurIPS 2021:
  https://arxiv.org/abs/2111.00053
- bGPT, byte-level pretrained model, 2024: https://arxiv.org/abs/2402.19155
- AlphaGo, Nature 2016: https://www.nature.com/articles/nature16961
- AlphaGo Zero, Nature 2017: https://www.nature.com/articles/nature24270
- AlphaZero, 2017: https://arxiv.org/abs/1712.01815
- "Evolution or Illusion?", evaluation of evolutionary search, 2026:
  https://arxiv.org/abs/2609.19799
- Survey of techniques (in Japanese), NyxFoundation:
  https://github.com/NyxFoundation/unknown-file-analyzer
- Existing tools to compare against:
  https://github.com/LinkSyne/Cweex ·
  https://github.com/lunizura/codecforge ·
  https://github.com/masonzeng702550/autostruct
- Kaitai Struct user guide: https://doc.kaitai.io/user_guide.html
- Kaitai Struct format gallery (ground truth, per-file licences):
  https://github.com/kaitai-io/kaitai_struct_formats
