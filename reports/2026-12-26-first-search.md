# A first scorer and a first search, on JPEG files — 2026-12-26

What a first search finds in 1, 20 and 200 JPEG files that it is given with
nothing else, scored by the first scorer (brief, point 129), beside the
description of JPEG of the Kaitai Struct format gallery scored by the same
scorer. The search is point 130 of the brief. It never reads a description
that somebody wrote: the description of the gallery is a reference, scored
apart.

## The files

286 JPEG files from the directories of tests of nine public repositories.
`corpus/jpeg.tsv` names the 200 that a search may see: its first line is the
set of 1 file, its first 20 lines the set of 20. `corpus/jpeg-held.tsv`
names 86 that no search sees. Each line gives the repository, the commit,
the path, the licence that the source states, the size and the hash. The
head of each manifest says how the files were taken and drawn (seed
20261226). The files are not committed.

They are files that test decoders: several are unusual on purpose, which
files from cameras are not.

```sh
trame corpus fetch corpus/jpeg.tsv STORE
trame corpus fetch corpus/jpeg-held.tsv STORE
trame corpus check corpus/jpeg.tsv STORE        # 200 of 200 files right
trame corpus check corpus/jpeg-held.tsv STORE   # 86 of 86 files right
```

## The commands

```sh
cargo build --release -p trame-score -p trame-search
for n in 1 20 200; do
  target/release/trame-search corpus/jpeg.tsv $n corpus/jpeg-held.tsv STORE \
    > search-$n.json
  target/release/trame-score -I kaitai/formats kaitai/formats/image/jpeg.ksy \
    corpus/jpeg.tsv $n corpus/jpeg-held.tsv STORE > kaitai-$n.json
done
```

- Budget of a search, which are its defaults: 300 candidates verified,
  20 minutes, 6 moves verified for each candidate. No seed: nothing is
  random.
- Code: the commit `feat(search): add the trame-search command`.
- Gallery: `kaitai/formats` at 8654656f8d7e1248714618d9c174d7a2d7f4d1c9.
- Machine: 4 cores, shared with other work: the seconds say an order of
  size and no more.
- Run twice: on the code as it was written, then on this commit, above the
  lots that changed the writer. The six documents are the same but for
  their seconds; those below are of the second run.

Every number below is a field of these six documents. "Saved" is
`null_bits - (data_bits + description_bits)` as a share of `null_bits`, the
bits of the bytes alone for the files that the description reads. The best
candidate is the one of `kept` whose `data_bits + description_bits` is the
least.

## The searches

| Files seen | Bytes | Proposed | Verified | Impossible | Expanded | Front | Seconds |
|---|---|---|---|---|---|---|---|
| 1 | 18,357 | 310,260 | 300 | 0 | 247 | 81 | 12.6 |
| 20 | 708,433 | 18,431 | 300 | 0 | 51 | 134 | 8.2 |
| 200 | 15,947,204 | 7,255 | 300 | 0 | 50 | 94 | 110.0 |

The three stopped on the budget: none on time, none with nothing left to
expand. No candidate that was verified was impossible. The estimate of each
move is the gain that the scorer then found, within 0.000003 bits.

Moves, proposed and verified:

| Files seen | prefix | suffix | chain | case | cut | number |
|---|---|---|---|---|---|---|
| 1 | 1,612 / 66 | 251 / 0 | 274,579 / 49 | 14,465 / 13 | 19,093 / 0 | 260 / 172 |
| 20 | 267 / 39 | 46 / 0 | 11,765 / 21 | 2,101 / 143 | 4,155 / 87 | 97 / 10 |
| 200 | 36 / 3 | 0 / 0 | 22 / 6 | 1 / 0 | 7,129 / 276 | 67 / 15 |

No suffix was verified in any run. The bound on the length of a constant
(1024 bytes) was reached 502 times with 1 file, and no other bound in any
run.

## The best candidate of each search

| Files seen | Candidate | Moves | Null, bits | Data, bits | Description, bits | Saved | Bytes explained | Held-out files read | Held-out bits / their null |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 185 | 17 | 113,076 | 85,917 | 1,447 | 22.74 % | 384 | 25 of 86 | 4,672,207 / 4,829,746 |
| 20 | 297 | 51 | 5,490,280 | 5,325,974 | 10,856 | 2.79 % | 3,676 | 64 of 86 | 32,292,540 / 32,767,213 |
| 200 | 295 | 50 | 125,216,459 | 125,023,082 | 1,260 | 0.15 % | 4,600 | 84 of 86 | 60,688,416 / 60,826,415 |

What they say, from their outlines:

- **1 file.** The two bytes `ff d8`; records of a tag of two bytes, a length
  `u2be` and `length - 2` bytes, until the tag `0xffda`; the bodies of three
  tag values apart, two of them holding chains of a tag of one byte and a
  length of one byte, and short constants; bytes to the end. The file has 10
  such records.
- **20 files.** The same chain of records; the bodies of five tag values
  apart, with cuts of 8 bytes, chains inside them, and several constants of
  40 to 100 bytes under one tag. Candidates that say less read more of the
  files kept out: 66 of 86 for candidate 294, 72 of 86 for candidate 37
  (description 733 bits, 2.26 % saved).
- **200 files.** The byte `ff`; one record for each file, of a tag `u2be`
  and a length `u2le`, until the tag `0xd8ff`; then cuts of 1 to 8 bytes and
  a few numbers. It is not the chain that the two other searches found.

## The description of the gallery, as a reference

| Files seen | Read | Null of those, bits | Data, bits | Description, bits | Saved | Bytes explained | Bytes no leaf paid | Held-out files read | Held-out bits / their null |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 1 of 1 | 113,076 | 95,123 | 4,080 | 12.27 % | 354 | 4,821 | 82 of 86 | 59,101,733 / 60,336,397 |
| 20 | 20 of 20 | 5,490,280 | 5,339,512 | 4,080 | 2.67 % | 5,024 | 44,337 | 82 of 86 | 59,184,783 / 60,371,233 |
| 200 | 194 of 200 | 110,679,468 | 107,090,448 | 4,080 | 3.24 % | 71,790 | 2,189,390 | 82 of 86 | 59,737,178 / 60,602,198 |

With 200 files it does not read six of them, so it is not possible in the
sense of the scorer and of section 8.0: it is scored on the 194 that it
reads, and compares with their null, not with the row of the search. The six
(place in the manifest, name, what the reader says):

- 56, `jfif-grayscale-thumbnail.jpg`: the end comes too soon in a thumbnail;
- 64, `jfif_unit_cm.jpg`, and 104, `multiple_exif.jpg`: a value is not one
  of those allowed;
- 103, `app-marker-missing-null-term.jpg`: the end comes too soon;
- 137, `truncated_app14.jpg`, and 182, `junk_jpeg_header.jpg`: a segment
  does not start with `ff`.

It has 1,740 leaves over bytes that another leaf paid with 200 files, and
none with 1 and 20.

## What the 200 files show

The chain of records that the searches find with 1 and 20 files is not
proposed with 200, because a move is proposed only when it holds in every
file seen (section 8.0), and it does not hold in two of the 200: the files
at places 137 and 182, which the description of the gallery does not read
either.

Checked apart, with a description of the chain alone written by hand for
this check, and the same scorer:

```yaml
meta:
  id: chain
  endian: be
seq:
  - id: start
    size: 2
  - id: segments
    type: segment
    repeat: until
    repeat-until: _.tag == 0xffda
  - id: rest
    size-eos: true
types:
  segment:
    seq:
      - id: tag
        type: u2
      - id: length
        type: u2
      - id: body
        size: length - 2
```

```sh
target/release/trame-score chain.ksy corpus/jpeg.tsv 200 corpus/jpeg-held.tsv STORE
```

| Files seen | Read | Null of those, bits | Data, bits | Description, bits | Saved | Held-out files read |
|---|---|---|---|---|---|---|
| 20 | 20 of 20 | 5,490,280 | 5,399,175 | 207 | 1.66 % | 84 of 86 |
| 200 | 198 of 200 | 124,132,368 | 122,261,922 | 207 | 1.51 % | 84 of 86 |

So the chain alone, on the 198 files where it holds, saves ten times what
the best candidate of the search saves on the 200. Two files out of 200 took
it out of what may be proposed.

## What was expected, and what came

Five expectations were written down before any result.

| Expected | What came |
|---|---|
| With 1 file, the chain of records at best, found by what repeats inside the file, and no constant kept | The chain is found; constants are kept too. Half wrong. |
| With 20 files, the best candidate does not read every file kept out | 64 of 86. So. |
| With 200 files, the best candidate reads 95 % of the files kept out or more | 84 of 86, by a candidate that says almost nothing: so by the number, and of no meaning. |
| The description of the gallery does not read all 200 files: 85 to 97 % | 194 of 200, 97.0 %. So. |
| On the files it reads, the description of the gallery saves more than the best candidate, for a description five times as costly or more | With 1 and 20 files the candidate saves more. With 200 the gallery saves more, for a description 3.2 times as costly. Mostly wrong. |

## What this says

- "Possible on every file seen" is brittle as soon as a set holds files that
  are not as the others. Whether a description may set some files aside,
  and pay for it, is for the maintainer (brief, point 131).
- With few files a search over-fits: with 1 and 20 files the best candidate
  saves as much as the description of the gallery or more on the files
  seen, and reads far fewer of the files kept out (25 and 64 of 86, against
  82). The sum that this search orders by does not see it; the files kept
  out do.
- A budget of 300 is spent each time. With 200 files, 276 of the 300
  candidates verified are cuts: cuts of a few bytes crowd out the rest.
- The scorer and the search agree: no candidate verified was impossible,
  and the estimates are exact. The time goes to proposing: 310,260
  proposals with 1 file, each a description that is built.

## Limits

- One format, and files of tests. Nothing here is a claim on formats.
- The bits of a description are a count that is not proved to be a code
  (point 129).
- The description of the gallery is scored by the reference engine, with
  the criteria of the first scorer: a `contents` that is a case of a
  `switch-on` is paid as bytes, and a `valid` that is a range is not used.
- The result is also shown in a page of six views, kept outside the
  repository, made from the six documents.
