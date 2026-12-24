# The grammar

Kaitai's grammar enriched, the fragment that search uses, the study of what it can say.

## 5. Representation first

Nothing about inference is written before existing formats can be
represented, parsed and rewritten. This also decides what the search space is.

## 5.1 Candidate: Kaitai Struct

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

## 5.2 Decision: Kaitai's grammar, enriched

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
  (point 52): the library gives the list beside the data, and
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

## 5.3 Search fragment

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

## 5.4 Sufficiency study (milestone M0)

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

## Point 12. Round-trip criterion of M0

It is trivially met unless derived fields
are really recomputed.
