# trame

**Hand it files in a format nobody documented. Get back the structure of the
format, and a parser for it that runs as machine code.**

trame is a Rust tool being built to discover the structure of unknown file
formats, binary or text, from sample files alone: no specification, and no
access to the program that reads them.

It is built in the order a sceptic would ask for. First the engine that runs
a structure, measured and checked. Then the judge that says what a structure
is worth. Then the search. The first of the three works today.

| | |
|---|---|
| An engine that compiles a structure to machine code | **works, measured below** |
| A language for structures, on the grammar of Kaitai Struct | in progress |
| A native parser straight from a `.ksy` description | next |
| A judge that prices a structure in bits | planned |
| Search: greedy assembly, tree search, evolution | planned |

The specification, every decision and what is still open are in
[`BRIEF.md`](BRIEF.md).

## A format is a small program

A structure runs as a *plan*: a parsing program made of a few operations.
Here is PNG, whole: a signature, then chunks whose length field says how far
the data goes.

```rust
let file = seq([
    field(0, lit(b"\x89PNG\r\n\x1a\n")),
    many1(call(1, [])),
    end(),
]);
let chunk = field(
    1,
    seq([
        field(2, keep(Prim::U32Be, 0)), // the length goes to slot 0
        field(3, skip(4)),
        field(4, skip(slot(0))), // and says how long the data is
        field(5, prim(Prim::U32Be)),
    ]),
);
```

`Program::compile` turns it into machine code with
[Cranelift](https://cranelift.dev), at run time, in 0.6 ms. There is no
source to generate and no build to wait for.

```console
$ cargo run --release -p trame-jit --example png -- crates/trame-core/tests/data/tiny.png
     0..8      signature
     8..33     chunk
     8..12     length
    12..16     type
    16..29     data
    29..33     crc
    33..73     chunk
    ...
```

The full example is
[`crates/trame-jit/examples/png.rs`](crates/trame-jit/examples/png.rs). JSON,
YAML, JPEG, RIFF, base64 and plain text are written the same way in
[`known.rs`](crates/trame-core/src/plan/known.rs): a syntax is a plan like
any other.

## How fast

Time to go through about a mebibyte, next to the Rust parser whose job is
closest.

| Input | trame, compiled | Nearest parser | | |
|---|---:|---|---:|---|
| YAML, block style | 2.27 ms | saphyr-parser, events | 18.92 ms | **8.3 times faster** |
| PNG, its chunks | 30 ns | png, `read_info` | 320 ns | **11 times faster** |
| WAV, its chunks | 24 ns | img-parts | 133 ns | **5.5 times faster** |
| JSON | 1.33 ms | serde_json building a `Value` | 7.80 ms | **5.9 times faster** |
| JSON | 1.33 ms | simd-json, `to_tape` | 1.43 ms | level, within 20 % either way |
| JSON | 1.33 ms | serde_json, validating only | 0.97 ms | 1.4 times slower |
| JPEG, with its scan | 56.5 µs | a scan by hand on memchr | 19.7 µs | 2.9 times slower |
| Lines of ASCII | 273.6 µs | `is_ascii` and memchr | 37.1 µs | 7.4 times slower |
| Base64 | 323.6 µs | base64-simd, `check` | 20.4 µs | 16 times slower |

Read it for what it is:

- **It is not the same work.** A plan delimits: it says which bytes are
  which field and refuses what does not follow the layout. It decodes
  nothing: no number converted, no escape resolved, no checksum verified.
  PNG and WAV win because the program reads a length and jumps, and the
  YAML plan takes the block style only where saphyr-parser takes all of
  YAML.
- **Syntaxes are in the range of good hand-written parsers.** About
  740 MiB/s on JSON, from a description of JSON and not from a JSON parser.
- **Long runs of bytes are where it loses** to code vectorised by hand.
  Cranelift generates 128-bit vector code only, and base64 is still read one
  byte at a time. Both are named as next steps.
- **Compiling pays early.** The compiled program is 5 to 18 times faster
  than the same plan in the reference interpreter, and the JSON plan earns
  its compilation back after 330 KiB of input.

Machine, versions, seeds and the one command that gives every figure are in
[`reports/2026-12-22-jit-compare.md`](reports/2026-12-22-jit-compare.md):

```sh
cargo bench -p trame-jit --bench compare
```

## Checked, not trusted

Generated machine code is easy to get wrong and hard to notice. So:

- **Two engines, one answer.** Every plan also runs in a reference engine
  written in plain Rust without `unsafe`. Compiled code must give the same
  match, the same end, the same fields and the same error. The two are
  compared on real files, on every beginning of every file, on damaged
  copies, and on plans and inputs drawn at random.
- **The tests are tested.** [cargo-mutants](https://mutants.rs) breaks the
  code generator in more than a hundred ways; every break is caught by a
  test or stopped as a hang.
- **`unsafe` lives in one crate**, the one that calls generated code, and
  each use says why it is sound.
- **No number without the command, seed and budget that reproduce it.**

## The bet

The search is a research bet, written so that the code can refute it:

> Base engines (exact, statistical, pattern-based) produce typed blocks.
> A population of whole-file structures recombines them. Each individual
> carries the statistics of its blocks, inherits them through crossover, and
> only re-analyses what changed. Crossover is deterministic and picks, zone
> by zone, the better block of the two parents. Mutations are driven by
> detectors aimed at the worst-explained bytes. No operator proposes an
> impossible structure: a child is verified before it exists.

The bet is not assumed true. Evolution must beat a greedy assembly and a
tree search at equal compute, on formats it has never seen, in one command.
If it does not, it is removed, and the project keeps the engines, the
judge, the tree search and the benchmark.

That is why the engine comes first and why it is fast: a search runs
candidate structures over files by the million.

## The grammar of Kaitai Struct, none of its code

Structures follow the constructs of [Kaitai Struct](https://kaitai.io), a
widely used language for describing binary formats, modelled from its
public documentation. trame embeds no Kaitai code, tool or runtime.

A census of the 194 descriptions of its public gallery says which constructs
a representation cannot do without
([report](reports/2026-12-22-m0-gallery-census.md)): sizes computed from
other fields in 85 % of formats, instances in 76 %, sub-streams in 61 %,
conditions in 59 %, switches in 48 %. trame's expression parser reads all
4 946 expressions of the gallery.

The brief then enriches the grammar with what discovery needs. This part is
designed, not built yet:

- **Layers are nodes.** Base64, gzip, JSON or YAML can sit above or below
  any node, and are to be found automatically.
- **Composites.** Named structures built from others, such as a
  length-prefixed string or a chunk with its checksum, tried like any other
  hypothesis.
- **Exact relations.** A field that is the length, the count, the offset or
  the checksum of a region.

## A parser from a description

On the way to discovery, the engine gives something useful by itself: an
optimised native parser from the `.ksy` description of a known format, with
no source to generate and build. A library first, then a command:

```sh
trame parse format.ksy file...   # the tree of fields, as JSON
```

The command is not there yet: it is the next thing to land.

## Roadmap

| | |
|---|---|
| **M0** | Representation: the grammar, a `.ksy` importer, parse and write back real files byte for byte |
| **M1** | Benchmark: generated formats with a label on every byte, real formats, a sealed set |
| **M2** | Judge: hard gates, a cost in bits, held-out records |
| **M3** | Base engines and greedy assembly |
| **M4** | Tree search: beam, then MCTS |
| **M5** | Evolution, with a cache of what did not change |
| **M6** | Ablations: every part earns its place or goes |
| **M7** | Exact relations and checksums |
| **M8** | Command line, JSON report, a map of the bytes in HTML, `.ksy` export |
| **M9** | Comparison with existing tools on the sealed set |
| **M10** | A learned proposer: it proposes, it never judges |
| **M11** | Search in the style of AlphaGo |

Each milestone ends with a dated report in [`reports/`](reports/) and a
decision to go on or stop.

## Try it

```sh
cargo test                                  # both engines, on real files
cargo run --release -p trame-jit --example png -- crates/trame-core/tests/data/tiny.png
cargo bench -p trame-jit --bench compare    # the table above, 70 s
```

Rust stable, edition 2024.

```
crates/
  trame-core    the structure language: expressions, primitives, plans,
                the reference engine
  trame-jit     plans compiled to machine code with Cranelift
  trame-ksy     the only crate that reads .ksy files
reports/        dated reports, with the command behind every number
```

## Licence

MIT. Copyright (c) 2026 lapoule.dev.
