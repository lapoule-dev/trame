# Benchmark and corpus

The files of tests by type, their manifest, how they are read.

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

## Point 33. The corpus (9)

As built, to confirm. A type of the corpus is, for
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

## Point 35. Reading the corpus (9)

As built, to confirm. `trame corpus read` reads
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

## Point 63. The corpus reads the text the model knows, and takes `-I` (points 35, 49, 53)

As built, in `trame-cli` since 2026-12-26, to confirm.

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

**Imports.** `trame corpus read` takes `-I`, as the other commands do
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

## Point 135. A battery of generated formats (9, points 133 and 134)

Decision of the maintainer (2026-12-26): the search is worked on with a
battery of 50 generated formats.

`trame-bench` draws them. For a family of structures, a level and a seed, a
description of the model is drawn, the truth, and the files are written from
it by trame's own writer. Each byte is labelled with its field and what it is
for. What a search finds is measured against the truth: the boundaries and
the fields it has, the bits it saves on files that it did not see, and
whether it tells the format apart, which is reading the files kept out and
refusing files made wrong on purpose. It is tried as well on files of no
format, where nothing should be found.

As built, to confirm:

- there are two batteries: one of 50 formats that is worked on, and one of
  20 that is sealed. The sealed one tells nothing of any of its formats, only
  means over all of them, and is measured once, at the end;
- a format is in the battery when its truth reads all the files written from
  it; one drawn that does not is set aside and counted;
- what a field is, what a boundary is and what has no value are in the
  documentation of the measures.
