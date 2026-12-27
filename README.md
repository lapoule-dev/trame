# trame

**Hand it files in a format nobody documented. Get back the structure of the
format, and a parser for it that runs as machine code.**

trame is a Rust tool being built to discover the structure of unknown file
formats, binary or text, from sample files alone: no specification, and no
access to the program that reads them.

It is built in the order a sceptic would ask for. First the engine that runs
a structure, measured and checked. Then the judge that says what a structure
is worth. Then the search. The first works today; the other two have a first
version, and [what it is worth is still to be shown](#what-a-structure-is-worth).

| | |
|---|---|
| An engine that compiles a structure to machine code | **works, measured below** |
| A language for structures, on the grammar of Kaitai Struct | in progress: the model holds all 194 descriptions of Kaitai's gallery, and all 339 of its test suite |
| A native parser straight from a `.ksy` description | in progress: 191 of those 194 descriptions become plans the engine runs, and 332 of the 339: the others wait for values of their parameters; of the 320 specifications of Kaitai's test suite, 319 pass |
| Known formats in the command, compiled ahead | **works**: 223 formats, no description to give, nothing to compile |
| A demonstration: a selective reader of Parquet | **works, measured below** |
| A scorer that says what a structure is worth | **a first version works**, not calibrated |
| A search, from sample files alone | **a first version works**: signatures, sizes, chains of records; no counted list yet |
| Search by playouts, evolution | planned |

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

Time to go from the bytes of a file, about a mebibyte, to its values in
memory: numbers converted, escapes resolved, text checked, bytes borrowed
from the file. Next to each, a Rust parser that gives values too.

| Input | trame, compiled | Next to it | | |
|---|---:|---|---:|---|
| JSON, compact | 4.95 ms | serde_json, `Value` | 7.44 ms | **1.5 times faster** |
| JSON, compact | 4.95 ms | simd-json, `BorrowedValue` | 3.87 ms | 1.3 times slower |
| JSON, indented | 4.36 ms | serde_json, `Value` | 6.25 ms | **1.4 times faster** |
| YAML, block style | 5.87 ms | saphyr, `Yaml`, all of YAML | 36.46 ms | **6.2 times faster** |
| PNG, its chunks and its header | 624 ns | img-parts, checksums verified | 27.0 µs | **43 times faster** |
| PNG, its chunks and its header | 624 ns | png, `read_info`, the header only | 389 ns | 1.6 times slower |
| JPEG, its segments | 1.2 µs | img-parts | 374 ns | 3.1 times slower |
| WAV, every sample a number | 35.4 µs | hound, sample by sample | 4.62 ms | **130 times faster** |
| Lines of ASCII, a list | 909.8 µs | `is_ascii` and `str::lines` | 539.1 µs | 1.7 times slower |
| Base64, decoded | 96.6 µs | base64-simd | 93.9 µs | the same |

Read it for what it is:

- **The same values, as far as both give them.** A test holds the values of
  trame against those of each of these parsers, on the same inputs. What
  is not the same work is named in the table: img-parts verifies the
  checksums of a PNG, and trame does not; saphyr reads all of YAML, and
  trame one document of the block style.
- **The description is the only thing written.** The parsers beside it are
  made for one format each. Those of trame are a description of the format,
  compiled when it is loaded.
- **Why WAV is so far ahead**: its samples are one column, converted at
  once by a kernel. hound reads them one by one, each with its own error.
- **Where it loses**: against JSON vectorised by hand (simd-json), on lines,
  and on small files, where the values cost more than finding the fields
  ([report](reports/2026-12-25-values.md)).
- **Compiling pays early.** To find the fields, with no value made, the
  compiled program was 5 to 18 times faster than the reference interpreter
  on the plans written by hand, and the JSON plan earned its compilation
  back after 360 KiB of input
  ([report](reports/2026-12-22-jit-compare.md)).
- **What is compiled once is not compiled again.** Code is compiled rule
  by rule, and a rule that comes back, in the same structure or in
  another, reuses the code there is. A plan whose rules are all known is
  ready in 1 to 12 µs instead of 0.6 to 10 ms. A search that changes one
  node of a structure compiles that node only.
- **Compiled when it pays, as in a Java virtual machine.** A new plan
  starts in the interpreter and is compiled once that has cost what
  compiling would: a structure tried on one file costs microseconds, not a
  compilation, and one that runs over a corpus gets machine code. The rule
  counts work and reads no clock, so a run is the same on every machine.
  [`reports/2026-12-22-jit-tiers.md`](reports/2026-12-22-jit-tiers.md) has
  the measure.
- **A known format is always compiled.** A build of the command can carry
  the formats that descriptions give, their machine code with them:
  reading a small PNG takes 7 ms for the whole process, against 42 when it
  starts from the description.
- **Compiled once for every process.** Units can be kept in a directory:
  what one process compiled, the next takes up in tens of microseconds
  instead of compiling it in milliseconds
  ([report](reports/2026-12-22-jit-store.md)).

Machine, versions, seeds and the command that gives every figure of the
tables are in [`reports/2026-12-25-values.md`](reports/2026-12-25-values.md):

```sh
cargo bench -p trame-bench --bench values
```

### Writing

Time to make the same files from their values. trame then reads each file
again and compares it with what was given, and that is in its times.

| Input | trame, compiled | trame, reference | Next to it | |
|---|---:|---:|---|---:|
| PNG, checksums worked out | 1.66 ms | 3.59 ms | img-parts | 114.3 µs |
| JPEG, its segments | 1.13 ms | 2.03 ms | img-parts | 32.9 µs |
| WAV, every sample a number | 61.85 ms | 59.30 ms | hound, sample by sample | 1.37 ms |
| Lines of ASCII, a list | 20.03 ms | 20.99 ms | `join` | 125.3 µs |
| Base64, encoded | 3.48 ms | 3.36 ms | base64-simd | 64.4 µs |
| JSON, compact | 331.53 ms | 353.36 ms | serde_json, `to_vec` | 1.88 ms |
| YAML, block style | 2.62 s | 2.62 s | saphyr, `YamlEmitter` | 5.41 ms |

Writing was asked to be right first, not fast: every crate beside it is
faster.
Compiled code halves the time of files made of structures. It does nothing
for a text, which is written by trying the alternatives of its description:
a mebibyte of YAML takes seconds. The
[report](reports/2026-12-26-writing.md) says where the time goes.

```sh
cargo bench -p trame-bench --bench writing
```

### A demonstration: Parquet, by column

`trame parse --format parquet` gives everything a file of Parquet holds: every
row of every column, in every row group.

```sh
trame parse --format parquet crates/trame-cli/tests/data/prices.parquet
```

```json
{"row_groups":[{"index":0,
                "columns":[{"index":0,"name":"symbol","values":["ABC","DEF","ABC"]},
                           {"index":1,"name":"price","values":[101.5,null,102.25]},
                           {"index":2,"name":"volume","values":[300,120,80]},
                           {"index":3,"name":"tags.list.element",
                            "values":[["tech","fr"],null,[]]}]},
               {"index":1,
                "columns":[{"index":0,"name":"symbol","values":["DEF","GHI","ABC"]},
                           {"index":1,"name":"price","values":[47.1,9.75,103]},
                           {"index":2,"name":"volume","values":[50,1000,210]},
                           {"index":3,"name":"tags.list.element",
                            "values":[["bank"],["tech",null],[]]}]}]}
```

Options choose less: a column by its name or by its number, and a row group by
its number, each alone or together.

```sh
trame parse --format parquet --column price --row-group 1 crates/trame-cli/tests/data/prices.parquet
```

```json
{"row_groups":[{"index":1,"columns":[{"index":1,"name":"price","values":[47.1,9.75,103]}]}]}
```

| Option | |
|---|---|
| `--column NAME` | the column of this name, `a.b.c` for one that is nested; or every column of a group, such as `tags` above |
| `--column-index N` | the column of this number, from 0 |
| `--row-group N` | the row group of this number, from 0 |

The JSON of a file is written on one line, whatever the number of its rows. A
value that a row does not have is `null`, text is a string, other bytes are in
hexadecimal, and a column in lists gives lists, those that are null and those
that are empty told apart. When a file has no such column, the command says
which ones it has, prints `null` for that file, goes on with the others and
exits with 1. `trame check --format parquet` only says whether what is
selected can be read.

Its metadata are read by a parser that trame makes from a description of 120
lines; the rest is fifteen hundred lines of Rust, its tests aside, over the
codecs of trame. Every encoding of the format is read but the newest, ALP,
and every codec but Brotli and LZO; these and encryption are refused by name.

Only the footer and what is chosen are read from the disk. Next to it, the
`parquet` crate of Apache Arrow, on one thread, from bytes in memory to
typed values, the same ones for both:

| Compression | Selection | trame | `parquet` crate | |
|---|---|---:|---:|---|
| none, 10.2 MB | the whole file | 12.7 ms | 23.2 ms | **1.8 times faster** |
| | one column | 491 µs | 201 µs | 2.4 times slower |
| | one column of one row group | 215 µs | 51 µs | 4.2 times slower |
| Snappy, 8.4 MB | the whole file | 14.4 ms | 26.1 ms | **1.8 times faster** |
| | one column | 562 µs | 260 µs | 2.2 times slower |
| | one column of one row group | 236 µs | 65 µs | 3.6 times slower |
| Zstandard, 6.5 MB | the whole file | 49.2 ms | 30.6 ms | 1.6 times slower |
| | one column | 6.86 ms | 1.55 ms | 4.4 times slower |
| | one column of one row group | 1.81 ms | 397 µs | 4.6 times slower |

Whole files go faster. A small selection does not: reading the footer costs
0.2 ms whatever is chosen. Neither does Zstandard, decoded here in Rust and
there by the C library.

```sh
cargo bench -p trame-cli --bench parquet
```

### A poor man's Wireshark

`trame parse` gives JSON, `trame write` takes it, and `jq` stands between the
two. Here a question to a name server is read from a file, changed, written
and sent, and what the server answers is read:

```sh
trame parse --format network/dns_packet crates/trame-cli/tests/data/query.dns |
  jq '.queries[0].name.name = ("dns.google." | split(".") | map({name: .}))' |
  trame write --format network/dns_packet --from - |
  nc -u -w1 1.1.1.1 53 |
  trame parse --format network/dns_packet - |
  jq -c '.answers[] | [.type.name, .payload.ip]'
```

```
["a","08080808"]
["a","08080404"]
```

`jq` gave three names and no length: `trame write` worked the lengths out.

A capture is read down to what its packets carry, and `jq` is the display
filter:

```sh
trame parse --format network/pcap ipv4frags.pcap |
  jq -r '.packets[] | [.incl_len, .body.ether_type.name, (.body.body |
    .src_ip_addr, .dst_ip_addr, .ttl, (.body.body.icmp_type.name? // "-"))] | @tsv'
```

```
1010	ipv4	02010102	02010101	64	echo
466	ipv4	02010102	02010101	64	-
1442	ipv4	02010101	02010102	64	echo_reply
```

With `--each packets` it follows a capture that goes on: a packet is printed
on a line of its own as soon as it is whole, then forgotten. This shows what
is asked of name servers while it is asked:

```sh
sudo tcpdump --immediate-mode -U -w - udp port 53 |
  trame parse --each packets --format network/pcap - |
  jq -r --unbuffered '[.ts_sec, (.body.body | .src_ip_addr, .dst_ip_addr), .incl_len] | @tsv'
```

`--each` takes the last field of a file, when each of its elements can be read
without those that follow: 38 of the formats that the program carries are such,
the pages of an Ogg file and the chunks of a PNG among them. For any
other it is refused, with what needs the whole file.

What it is not: it does not tell what a packet carries from its port, nor put
the segments of a TCP stream together, and `trame write` takes a file whole.
`ipv4frags.pcap` is a file of the corpus, which `corpus/manifest.tsv` names.

## Checked, not trusted

Generated machine code is easy to get wrong and hard to notice. So:

- **Two engines, one answer.** Every plan also runs in a reference engine
  written in plain Rust without `unsafe`. Compiled code must give the same
  match, the same end, the same fields and the same error. The two are
  compared on real files, on every beginning of every file, on damaged
  copies, and on plans and inputs drawn at random.
- **The tests are tested.** [cargo-mutants](https://mutants.rs) breaks the
  engines, one change at a time; every break is caught by a test or stopped
  as a hang.
- **`unsafe` lives in one crate**, the one that calls generated code, and
  each use says why it is sound.
- **No number without the command, seed and budget that reproduce it.**

## What a structure is worth

Everything after the engine rests on one judgement: of two structures, which is
the better one? The scorer gives it by several criteria, side by side, and never
adds them up. They answer two questions.

**Does it shorten the files?** A structure is a program that makes each file
again with the help of a message. The bits of that message are set against
those of plain bytes, on the files seen and on files kept out. A structure that
does not read a file to its last byte, or does not write the same bytes again,
has no score at all: to read a file proves little, to fail on one refutes.

**Can it be chance?** Where a byte could have 256 values and the structure lets
one come, a file that obeys gives 8 bits of evidence, and so does the next one,
and the next place in the same file. The more a structure is repeated, the more
it weighs. What it costs to say is paid once:

```text
evidence = bits that the structure determines - bits that say the structure
```

### Where it stands

| | |
|---|---|
| Message, description, bytes explained, files kept out | on `main`: `trame-score` |
| Evidence, against uniform bytes and against the bytes that the files are made of | written and reviewed twice, the last corrections not yet; not merged ([#446](https://github.com/lapoule-dev/trame/pull/446)) |
| A structure that the scorer has no rule for is refused by name, not scored low | the same |
| A price for checksums, positions, `process`, layers | not written: 15 of the 50 generated formats have no score for it |
| Calibration: each of 50 generated formats against structures close to it | the tool is written ([#444](https://github.com/lapoule-dev/trame/pull/444)), **the measure was never made** |

Until that measure is made, a score says that a structure is no accident. It
does not say that it is the right one.

### A format that does not exist

30 files of an invented format, recipes of magic potions, were given to the
search, with 200 kept out
([report](reports/2026-12-27-made-up-format.md)):

| | Found | Bits saved on the files kept out |
|---|---|---|
| The true structure, but for its checksum | | 31.6 % |
| Search by compression alone, on `main` | 2 bytes of 5 of the signature, and a chain of records that is not there | 4.8 % |
| Search by evidence too, not merged | the signature, the size of the file | 5.7 % |
| The same, on the format without its counted list | also the whole chain of steps, with its five kinds and its end | 32.7 %, but 5 files of 200 are not read |

The search has no way yet to say "as many elements as this number", and nothing
that comes after such a list is within its reach. That is the next thing to
write.

### What is proved

> If the bytes of the files are drawn one by one from any fixed law, the
> chance that some structure has an evidence of *k* bits or more is at most
> 2<sup>-k</sup>, for any number of files and whatever was tried to find it.

Here the evidence is the one against the bytes that the files are made of, with
the cost of learning their law taken off. The lengths of a code that can be
decoded add up like probabilities (Kraft), so the ratio between what the
structure gives the files and what any law gives them has a mean of one at most;
a quantity that is never negative and has that mean passes 2<sup>k</sup> with a
chance of 2<sup>-k</sup> at most (Markov). 20 bits is one chance in a million.
It says nothing of files that copy one another, nor of bytes that depend on
their neighbours, as the letters of a language do.

### What was tried already

Each with its prediction written before the run, in
[`research/`](research/README.md):

| Question | Answer |
|---|---|
| Does a description that reads a file tell its format? | **No.** Each of 273 real files is accepted by descriptions of other formats, 28 of them at the median ([01](research/notebooks/01-acceptance.ipynb)) |
| Do the statistics of neighbouring bytes find the fields? | **No.** F1 of 0.22 at the median, where a blind cut every 2 bytes has 0.36 ([02](research/notebooks/02-boundaries.ipynb)) |
| Can a length, a count or an offset be believed from one file? | **Often.** 68 % of the true ones, when the price of a claim is learnt from other formats; 42 % when all claims cost the same ([08](research/notebooks/08-price-of-a-claim.ipynb)) |

### The hypotheses

A theorem is proved. A hypothesis is tried, and each of these can fail:

| | Hypothesis | It is refuted if | State |
|---|---|---|---|
| **H1** | **Repetition tells what is true.** From 5 files to 20 to 200, the true structure leaves the wrong ones behind | wrong structures are as often ahead at 200 files as at 5 | tool written, not run |
| **H2** | **The best score is the closest structure.** On 50 generated formats, the truth is ahead of structures one change away from it | it is not ahead on more than half of the formats, with the margin that a bootstrap over the formats gives | tool written, not run; one case against it: the format above without its list, where a wrong list of three values gives 101 bits more on the files seen |
| **H3** | **Chance is what the files are made of.** Evidence against their own bytes puts the truth first more often than evidence against uniform bytes | it does so on no more formats | both written, not compared |
| **H4** | **The witnesses are the sources, not the files.** 2000 packets from 336 captures are 336 witnesses; counted so, a claim said to hold in 95 % of new files does | new files obey less than was said | written in part |
| **H5** | **How many files it takes can be told beforehand**: the bits that say a structure, over the bits that it determines in a file | the files that it takes are far from that number | not begun |
| **H6** | **Formats have a distance**, which the codes of the scorer give from real files: a docx is nearer to an xlsx than to a UDP packet | the nearest formats are not those of the same family, known from elsewhere | not begun |
| **H7** | **The score is enough of a guide**: a search that follows it finds formats that it has never seen | on the sealed formats it does no better than by compression alone | a first search, no measure on them |

## The bet

Beyond a first search, evolution is a bet of its own, written so that the code
can refute it:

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
public documentation, its test suite and, where both are silent, what its
compiler does. trame embeds no Kaitai code, tool or runtime.

A census of the 194 descriptions of its public gallery says which constructs
a representation cannot do without
([report](reports/2026-12-22-m0-gallery-census.md)): sizes computed from
other fields in 85 % of formats, instances in 76 %, sub-streams in 61 %,
conditions in 59 %, switches in 48 %. trame's expression parser reads all
4 946 expressions of the gallery.

The brief then enriches the grammar with what discovery needs. This part is
in the model, stored and hashed
([report](reports/2026-12-22-model-enrich.md)). Text and composites are
read by both engines: JSON and YAML written in the model match the same
inputs, to the same byte, as the plans written by hand. Layers are read
by both engines, to any depth: a PNG down to its pixels, base64 over gzip
over a structure, blocks whose codec a value of the file chooses, JSON
inside gzip inside base64. A value under a layer is not written yet.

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
no source to generate and build. A library first (`trame_cli::Parser`), then
a command:

```sh
trame parse format.ksy file...   # what each file holds, as JSON: the fields and their data
trame check format.ksy file...   # only whether each file is what the description says
trame write --set path=value format.ksy file   # the file again, with other values
```

On a real PNG of 3 by 2 pixels, with a description kept in this repository:

```sh
cargo run -q -p trame-cli -- parse \
  crates/trame-cli/tests/data/png.ksy crates/trame-core/tests/data/tiny.png
```

```json
{"signature":"89504e470d0a1a0a","chunks":[
  {"length":13,"type":{"name":"ihdr","value":1229472850},
   "body":{"width":3,"height":2,"bit_depth":8,
           "color_type":{"name":"truecolor","value":2},
           "compression":0,"filter":0,"interlaced":0},
   "crc":303493453},
  {"length":28,"type":{"name":"idat","value":1229209940},
   "body":"78da636060646266616563e760e0e4e2e6e1e5e3171004000401009a",
   "crc":4238922739},
  {"length":0,"type":{"name":"iend","value":1229278788},"body":"","crc":2923585666}]}
```

The command prints it on one line, one line for each file: it is cut here to
be read. Bytes that are not text are in hexadecimal, and a value that has a
name in the description comes with it.

A build that carries the known formats needs no description:

```sh
cargo xtask formats kaitai/formats formats /tmp/formats.pack
TRAME_FORMATS=/tmp/formats.pack cargo build --release -p trame-cli
trame formats                          # the name, licence and source of each
trame formats --licences               # the text of the licences, and the notices
trame parse --format image/png file.png
```

What it prints for some of them is [below](#what-the-command-prints).

The data is the
same whichever engine read the file: compiled code once it pays, which is
the default, the reference engine with `--engine reference`, compiled code
from the first byte with `--engine compiled`. A test holds them to it.

Many files are read side by side, one for each core, or as many at the same
time as `--jobs` says. What is printed is in the order of the files, and the
same whatever their number.

When a file is not what the description says, `check` tells on standard
error how far it was read and what stopped it. For the same PNG cut after
40 bytes:

```
at byte 37, in chunks/1/type: the end comes too soon: 4 bytes wanted, 3 left
```

A description that means nothing somewhere is not run: both commands say
all that is wrong in it, and where.

```
trame: wrong in the description:
  /formats/png.ksy: line 12: /seq/0/if: a boolean is wanted, and this is a whole number
```

A part of a file that is read at a position, and that nothing else in the
file needs, does not fail the file when it cannot be read there: the file
matches without it, and both commands say so on standard error. For a
real TGA image whose footer points at an area it does not have:

```
trame: targa.tga: left out: footer/ext_area (tga::tga_footer/ext_area): the bytes at its position do not match
```

A description whose first type has parameters is given their values, one
`--param` for each. The command says what each takes when one is missing:

```sh
trame parse --param num_digits=8 --param bits_per_digit=4 --param is_le=false bcd.ksy file
```

What a description computes is in the data with what it reads. For a file
of the four bytes `12 34 56 78`, `bcd.ksy` of Kaitai's gallery gives:

```json
{"digits":[1,2,3,4,5,6,7,8],"as_int":12345678,"as_int_le":87654321,"last_idx":7,
 "as_int_be":12345678}
```

A description may decode bytes with a function it does not define
(`process: my.shift(key)`). It is written in Rust and given to the library
under that name:

```rust
let functions = Functions::new().with("my.shift", |args| match *args {
    [Arg::Int(by)] => Ok(Box::new(move |bytes: &[u8]| {
        Ok(bytes.iter().map(|byte| byte.wrapping_add(by as u8)).collect())
    })),
    _ => Err("it takes a number".into()),
});
let parser = Parser::load_with(description, &dirs, &[], Engine::Tiered, &functions)?;
```

To write what it decodes with other values, it says the way back too, as two
closures in `BothWays(decode, encode)`.

A type that a description names and does not define (`ks-opaque-types: true`)
is given the same way: by a reader in Rust, or by the parser of another
description, which reads inside the same run.

```rust
let functions = functions.with_type("point", Parser::type_of(&point, Engine::Tiered, &none)?);
```

Not there yet: the constructs the lowering still refuses, which the command
names when it meets one.

### What the command prints

These files are in the repository, and a test holds the command to what is
written here. The formats are those of a build that carries them.

An image of one pixel, in GIF:

```sh
trame parse --format image/gif crates/trame-cli/tests/data/dot.gif
```

```json
{"hdr":{"magic":"474946","version":"89a"},
 "logical_screen_descriptor":{"screen_width":1,"screen_height":1,"flags":128,"bg_color_index":0,
                              "pixel_aspect_ratio":0,"has_color_table":true,
                              "color_table_size":2},
 "global_color_table":{"entries":[{"red":0,"green":0,"blue":0},
                                  {"red":255,"green":255,"blue":255}]},
 "blocks":[{"block_type":{"name":"extension","value":33},
            "body":{"label":{"name":"graphic_control","value":249},
                    "body":{"block_size":"04","flags":1,"delay_time":0,"transparent_idx":0,
                            "terminator":"00","transparent_color_flag":true,
                            "user_input_flag":false}}},
           {"block_type":{"name":"local_image_descriptor","value":44},
            "body":{"left":0,"top":0,"width":1,"height":1,"flags":0,
                    "image_data":{"lzw_min_code_size":2,
                                  "subblocks":{"entries":[{"len_bytes":1,"bytes":"44"},
                                                          {"len_bytes":0,"bytes":""}]}},
                    "has_color_table":false,"has_interlace":false,
                    "has_sorted_color_table":false,"color_table_size":2}},
           {"block_type":{"name":"end_of_file","value":59}}]}
```

Four samples of sound, in WAV:

```sh
trame parse --format media/wav crates/trame-cli/tests/data/tone.wav
```

```json
{"chunk":{"id":1179011410,"len":44,"data_slot":{},"pad_byte":""},
 "chunk_id":{"name":"riff","value":1179011410},"is_riff_chunk":true,
 "parent_chunk_data":{"form_type":1163280727,"subchunks_slot":{}},
 "form_type":{"name":"wave","value":1163280727},"is_form_type_wave":true,
 "subchunks":[{"chunk":{"id":544501094,"len":16,"data_slot":{},"pad_byte":""},
               "chunk_id":{"name":"fmt","value":544501094},
               "chunk_data":{"w_format_tag":{"name":"pcm","value":1},"n_channels":1,
                             "n_samples_per_sec":8000,"n_avg_bytes_per_sec":16000,
                             "n_block_align":2,"w_bits_per_sample":16,"is_extensible":false,
                             "is_basic_pcm":true,"is_basic_float":false,
                             "is_cb_size_meaningful":false}},
              {"chunk":{"id":1635017060,"len":8,"data_slot":{},"pad_byte":""},
               "chunk_id":{"name":"data","value":1635017060},
               "chunk_data":{"data":"0000e803000018fc"}}]}
```

A question to a name server:

```sh
trame parse --format network/dns_packet crates/trame-cli/tests/data/query.dns
```

```json
{"transaction_id":4660,
 "flags":{"flag":256,"qr":0,"opcode":0,"aa":0,"tc":0,"rd":1,"ra":0,"z":0,"ad":0,"cd":0,
          "rcode":0,"is_opcode_valid":true},
 "qdcount":1,"ancount":0,"nscount":0,"arcount":0,
 "queries":[{"name":{"name":[{"length":7,"name":"example","is_pointer":false},
                             {"length":3,"name":"org","is_pointer":false},
                             {"length":0,"name":"","is_pointer":false}]},
             "type":{"name":"a","value":1},"query_class":{"name":"in_class","value":1}}],
 "answers":[],"authorities":[],"additionals":[]}
```

A line of text, compressed by gzip:

```sh
trame parse --format archive/gzip crates/trame-cli/tests/data/hello.gz
```

```json
{"magic":"1f8b","compression_method":{"name":"deflate","value":8},
 "flags":{"reserved1":0,"has_comment":false,"has_name":false,"has_extra":false,
          "has_header_crc":false,"is_text":false},
 "mod_time":0,"extra_flags":{"compression_strength":0},"os":{"name":"unix","value":3},
 "body":"cb48cdc9c9e70200","body_crc32":909783072,"len_uncompressed":6}
```

For a text in YAML or in JSON, the data is the one it holds:

```sh
trame parse --format yaml crates/trame-cli/tests/data/notes.yaml
```

```json
{"name":"trame","tags":["rust","binary"],"stable":true}
```

Parquet is [above](#a-demonstration-parquet-by-column), and written
[below](#writing-parquet).

### Writing a file back

A field is named by its path in the data, and what depends on it follows: the
sizes, the numbers of elements and the positions, wherever the description
says how they are used. Two more samples for the sound above:

```sh
trame write --format media/wav --set subchunks[1].chunk_data.data=0000e803000018fce803e803 \
  crates/trame-cli/tests/data/tone.wav > longer.wav
```

```
trame: crates/trame-cli/tests/data/tone.wav: changed too: chunk.len
trame: crates/trame-cli/tests/data/tone.wav: changed too: subchunks[1].chunk.len
```

The new file is read again before it is given. When it would not be what was
asked, nothing is given, and the reason is told:

```
trame: crates/trame-cli/tests/data/tone.wav: chunk.len is asked to be 44 by the size of chunk.data_slot, and to be something else
```

A checksum follows as well, when it is known to be one: those of PNG, gzip,
ZIP, Ogg, IPv4, TrueType, tar and a few others are, in
[`formats/relations.tsv`](formats/relations.tsv), and a description of yours
says it with [`-relation`](brief/representation/model.md). `trame check` tells
the ones that are wrong. A checksum that nothing says is one is a field as the
others, and does not follow.

An element comes with `--add` and goes with `--remove`. `chunks[1]` is the
place before the second chunk, and `chunks[]` the one after the last. Here a
comment comes in a PNG:

```sh
trame write --format image/png \
  --add 'chunks[1]:={"type_raw":"74455874","body":{"keyword":"Comment","text":"a pixel or six"}}' \
  crates/trame-core/tests/data/tiny.png > comment.png
```

```
trame: crates/trame-core/tests/data/tiny.png: changed too: chunks[1].len
trame: crates/trame-core/tests/data/tiny.png: changed too: chunks[1].crc
```

Everything else keeps its bytes, but for what counts, measures or finds it.
What cannot be done without changing a field that nobody named is refused.

### Making a file from its values

What `trame parse` prints makes the file again, as JSON or as YAML. Sizes,
numbers of elements and positions may be left out: they are worked out. Here
is the same sound without them, and with two samples more, by `jq`:

```sh
trame parse --format media/wav crates/trame-cli/tests/data/tone.wav |
  jq 'del(.. | .len?) | .subchunks[1].chunk_data.data += "e803e803"' |
  trame write --format media/wav --from - > longer.wav
```

A comment put in a PNG, with its length and its checksum left to be worked
out:

```sh
trame parse --format image/png crates/trame-core/tests/data/tiny.png |
  jq '.chunks |= [{type_raw: "74455874", body: {keyword: "Comment", text: "a pixel or six"}}] + .' |
  trame write --format image/png --from - > comment.png
```

An element is added to a list as `jq` adds one: here a second question to the
name server, whose number of questions is left to be worked out.

```sh
trame parse --format network/dns_packet crates/trame-cli/tests/data/query.dns |
  jq 'del(.qdcount) | .queries += [.queries[0] | .type = "aaaa"]' |
  trame write --format network/dns_packet --from - > two.dns
```

A value that is given is in the file, or there is no file. One that does not
agree with the rest is an error, which says both:

```
trame: -: chunk.len: 7 is given, and 44 follows from the rest
```

`--adjust` has it worked out again, and names each value that was. The bytes
that no value says are zero, and it is told how many and where.

A file may hold more than its values: bytes that are in no field, or data
that could be compressed in many ways. `trame parse --whole` prints that too,
in each structure under the name `_rest`, and the file comes back the same to
the last byte. Without that option, standard error says where reading stopped
when the description ends before the file does. As the rest stands with its
structure, it goes where `jq` puts it:
here the packets of a capture get another time to live and the checksum that
goes with it, and one is taken out. Every other byte stays, the options and
the padding included.

```sh
trame parse --whole --format network/pcap capture.pcap |
  jq '(.. | .ttl? | select(.)) = 9 | del(.. | .header_checksum?) | del(.packets[1])' |
  trame write --format network/pcap --from - > other.pcap
```

### Writing Parquet

A value is named by its row, its column, and its place in a list. After `:=`
it is JSON:

```sh
trame write --format parquet \
  --set '[1].price=99.5' --set '[0].tags.list.element:=["tech"]' \
  crates/trame-cli/tests/data/prices.parquet > other.parquet
```

Only the columns that change are written again, in the codec, the encoding and
the sizes of page that they had; the bytes of the others are copied. What
`trame parse` prints makes a file as well, with the columns of the one that is
named. Here is the one above with two rows in its first group:

```sh
trame parse --format parquet crates/trame-cli/tests/data/prices.parquet |
  jq '.row_groups[0].columns[].values |= .[:2]' |
  trame write --format parquet --from - crates/trame-cli/tests/data/prices.parquet > two.parquet
```

What a file loses is told: a Bloom filter that is not worked out again, rows
that are no longer said to be sorted, a number that its type rounds. The new
file is read again before it is given, and nothing is given when it does not
have its values.

## Roadmap

| | |
|---|---|
| **M0** | Representation: the grammar, a `.ksy` importer, engines that parse real files, then write them back, then on several processes and hosts |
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
cargo xtask check                           # formatting, lints, every test (cargo-nextest)
cargo run --release -p trame-jit --example png -- crates/trame-core/tests/data/tiny.png
cargo bench -p trame-bench --bench values   # the table above
```

`trame corpus` holds trame to real files: it fetches those that
`corpus/manifest.tsv` names, reads each with both engines, writes it with
other values, makes it again from its values alone, and times all that. Each
command prints a report in Markdown; `trame corpus` alone says how to call
them.

Rust stable, edition 2024.

```
crates/
  trame-core    the structure language: expressions, primitives, plans,
                the reference engine
  trame-codec   byte codecs behind one interface
  trame-jit     plans compiled to machine code with Cranelift
  trame-ksy     the only crate that reads .ksy files
  trame-cli     a parser from a description, the known formats, Parquet by
                column, the corpus, the command
  trame-bench   the benches and the test suite of Kaitai
reports/        dated reports, with the command behind every number
```

## Licence

MIT. Copyright (c) 2026 lapoule.dev.
