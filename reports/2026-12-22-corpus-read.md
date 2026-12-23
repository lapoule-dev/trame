# Phase 1, corpus: the first files read by both engines

Date: 2026-12-22. Brief, sections 9 and 11.1: the corpus goes on from the
start of phase 1, and its gate is, for each format kept, a file read
whole, every byte given to a field, written back exactly. This report is
the first measure on the way: what the descriptions that are lowered
today read of the real files gathered so far, with the reference engine
and with compiled code.

This is not the M0 report. A file read whole is not yet a file read
right: nothing here compares the data with what another parser gives.

## Reproduce

```sh
git clone https://github.com/kaitai-io/kaitai_struct_formats gallery
git -C gallery checkout 8654656f8d7e1248714618d9c174d7a2d7f4d1c9
cargo run -p trame-bench --bin corpus -- fetch corpus/manifest.tsv <store>
cargo run -p trame-bench --bin corpus -- read corpus/manifest.tsv <store> gallery \
  > reports/2026-12-22-corpus-read-output.md
```

The manifest is the one of the commit that holds this report: 179 files
of 80 types. Reading is deterministic and takes no seed or budget. Every
count below comes from
[`2026-12-22-corpus-read-output.md`](2026-12-22-corpus-read-output.md),
the unedited output of the second command, which ends with 0 only when
both engines read every file and agree on it. Neither the files nor the
descriptions are copied into this repository: each has its own licence.

## Result

**The two engines agree on the 179 files**: the same answer for each, and
the same data, as JSON, for the 159 files that match their description
and are at most 1 MiB. The 10 larger ones are checked and not written
out.

| | Files |
|---|---:|
| Read whole | 71 |
| Read in part | 98 |
| Does not match its description | 10 |
| An engine gave up, or did not run | 0 |

## The ten files that do not match

Each cause was found by hand, on the bytes and on the lines of the
description; where a change is named, it was tried on a copy outside the
repository. None is a fault of the engines.

| File | Why |
|---|---|
| `lh5.lzh`, `subdir.lzh` | The description knows levels 0 and 2 of the header; byte 20 of these files says level 1, whose header is two bytes longer than what is read. Read with those two bytes, both match whole. |
| `rar14.rar` | Starts with `RE~^`, the signature of RAR 1.4; the description requires `Rar!`. |
| `rar5.rar` | The block of format 5 is an empty type, repeated to the end: an element that takes no byte. trame refuses a repetition that does not move, where Kaitai's own parser would not end. |
| `test.zip` | The extended timestamps of the central directory hold one time and announce two by their flags, as the format allows there; the description reads by the flags and runs past the field. |
| `header_nes20_4_0.nes` | A NES 2.0 header: byte 11 is 9 where the description requires five zero bytes. |
| `sRGB2014.icc` | A profile of version 2; the description is of version 4 and requires it. |
| `wtmp.1` | 1537 bytes: four records of 384 and one byte more, under a repetition to the end. |
| `SysEvent.Evt` | A log that wrapped around: what follows the header is the end of a record, not the start of one. |
| `mp3.avi` | A chunk of odd size is followed by a padding byte, which the description does not read. |

## The files read in part

Sorted by hand from the instances each parser leaves unread and from the
descriptions; not proven byte by byte.

| Why the rest is not read | Files |
|---|---:|
| It is reached through instances read at a position, which the lowering does not write yet | 72 |
| The description says nothing of it: pixels, audio, the rest of a disk | 19 |
| The file is not quite what the description covers | 7 |

The seven files read to 0 bytes are of the first kind: all that they
hold is reached by position (`apm`, `ext2`, `gpt`, `iso9660`, `id3v1`).

Among the last seven, two are an error of the manifest: `letsencrypt-x3.cer`
and `ed25519.cer` are text around a PEM block, not DER. Their first
bytes read as a tag and a length, which is why they "match" in part.
They are to be replaced.

## What this shows

- The engines agree wherever they both run, on real files, data included.
- One file read whole is read wrong: `lh0.lzh` has a header of level 1,
  is read two bytes off, and its last bytes happen to read as three empty
  records. Reading every byte is not proof. The gate of the corpus asks
  for every byte given to a field and for the file written back; a
  comparison with another parser (brief, section 14, point 17) would have
  caught this one.
- Most of what is left unread waits for one construct: instances read at a
  position.
- Finding why a file does not match took a change to a description each
  time: the answer has no place, no field and no reason. That is asked of
  the engines in point 35 of section 14.
