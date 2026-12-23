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

The manifest is the one of the commit that holds this report: 303 files
of 125 types. Reading is deterministic and takes no seed or budget. Every
count of the last measure comes from
[`2026-12-22-corpus-read-output.md`](2026-12-22-corpus-read-output.md),
the unedited output of the second command, which ends with 0 only when
both engines read every file and agree on it. Neither the files nor the
descriptions are copied into this repository: each has its own licence.

## Result

**The two engines agree on every file they both read**: 243 of the 303,
the same answer for each, and the same data, as JSON, for the 197 files
that match their description and are at most 1 MiB. The 9 larger ones
are checked and not written out.

The other 60 files are not read yet. 34 are of 13 formats whose
description is not lowered. 26 are text, of six types that have no
description: `text/base64`, `text/c`, `text/csv`, `text/json`,
`text/plain`, `text/yaml`. They are in the corpus for the steps to come.

Five measures were taken, each with the commands above:

| | First | With instances read at a position | With more files | With arrays as values | With casts |
|---|---:|---:|---:|---:|---:|
| Files | 179 | 179 | 303 | 303 | 303 |
| Read whole | 71 | 71 | 105 | 109 | 113 |
| Read in part | 98 | 83 | 92 | 93 | 93 |
| Does not match its description | 10 | 24 | 29 | 33 | 36 |
| An engine gave up | 0 | 1 | 1 | 1 | 1 |
| Not run: description refused | 0 | 0 | 50 | 41 | 34 |
| Not run: no description | 0 | 0 | 26 | 26 | 26 |

"Read whole" counts the bytes of the file from its start to where the
sequence of the first type ends: an instance read elsewhere does not move
that end. How many bytes are given to a field was not measured then: it
is since, below.

Since the second measure the command ends with 1: one file makes both
engines give up, and at the third some files are not read.

## The ten files that did not match at first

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

## The fifteen files that instances stop

Kaitai reads an instance when it is asked for; a plan reads them all, so
a file in which one instance cannot be read no longer matches. The
instance at fault was looked for by hand in each:

| File | Why |
|---|---|
| `mach_o`, 1 file; `mach_o_fat`, 2 | An identifier is at an offset the file gives, less 8; the offset is 0 when there is none, and the position is -8. |
| `portableexecutable.exe` | A file of 268 bytes whose optional header is 2 bytes long. |
| `cramfs.bin` | An instance reads every entry as a directory, with no `if`: ordinary files are read as one. |
| `gpt_in_mbr.raw` | No partition table header at the second sector nor at the last one, where the description looks. |
| `iso9660.raw` | A directory holds itself, as `.`: the engines stop at their limit of depth and give up. |
| `lvm.raw` | The metadata area cannot be read as described. |
| `pcf_font`, 3 files | Tables in big-endian order, which the description reads as little-endian. |
| `01r_00.pcx` | No palette where the description requires its mark. |
| `targa.tga` | The footer gives 0 as the place of an area the file is too short for. |
| `s3m`, 2 files | Empty instrument slots without the mark, or the zeros, the description requires. |

## The five files added that do not match

Found by hand on the bytes, as above.

| File | Why |
|---|---|
| `dosexecutable.exe` | A header that announces one page and two paragraphs of header gives a body of 480 bytes; the file has 64. |
| `dicom.dcm` | After the first group the file writes each element with its kind, without the element that announces it; the description reads the kind as a length. |
| `BlenderDefault_250_Compressed.blend` | The file is compressed: it starts with the mark of gzip. |
| `emptyComp.nbt` | Three bytes: a compound with no end. |
| `block_states.lev.nbt` | Little-endian, where the description reads big-endian. |

## The nine files that arrays bring

Three formats are lowered since the fourth measure and have files.

| File | Answer | Why |
|---|---|---|
| `dbf`, 2 files | whole | |
| `testrat.tif.vat.dbf` | 889 bytes of 890 | The last byte is the mark of the end of the file, `1a`, which the description does not read. |
| `vorbis.ogg`, `opus.ogg` | whole | |
| `flac.ogg` | no match | Its third page has a segment of length 0, and a repetition of a plan must move forward at each round. The file is sound: this is a limit of the plans. |
| `allegro_dat`, 3 files | no match | All three are packed: they start with `slh!`, and what follows is compressed. |

## The seven files that casts bring

Three formats are read since the fifth measure: `java_class`,
`standard_midi_file` and `google_protobuf`. No file that matched before
stops matching.

| File | Answer | Why |
|---|---|---|
| `java-class.class`, `sysex-message.mid` | whole | |
| `golden_message`, `signed_and_nested` | whole | |
| `LongType.class` | no match | A `long` of the constant pool takes two places, and the description reads the second as an entry of no byte: a repetition of a plan must move forward at each round. The file is sound: this is the limit that stops `flac.ogg`. |
| `note-on.mid` | no match | The second event has no status byte, `40 32 48` after `00 92 30 48`: running status, which the description does not have. |
| `tempo.mid` | no match | The header says two tracks and the file holds one. |

The three `dex` files are read as before, to byte 112; the description
now leaves 1 instance unread where it left 4.

## The files read in part, at the first measure

Sorted by hand from the instances each parser leaves unread and from the
descriptions; not proven byte by byte.

| Why the rest is not read | Files |
|---|---:|
| It is reached through instances read at a position, which the lowering does not write yet | 72 |
| The description says nothing of it: pixels, audio, the rest of a disk | 19 |
| The file is not quite what the description covers | 7 |

The seven files read to 0 bytes are of the first kind: all that they
hold is reached by position (`apm`, `ext2`, `gpt`, `iso9660`, `id3v1`).

Among the last seven, two were an error of the manifest:
`letsencrypt-x3.cer` and `ed25519.cer` are text around a PEM block, not
DER. Their first bytes read as a tag and a length, which is why they
"matched" in part. Two certificates in DER replace them since the third
measure, and both are read whole.

## Where files stop, and the bytes given to a field

The reference engine says, for an input that does not match, the
furthest byte it reached, the field it was reading there and why it
could not go on, and the report has two more things, given here as of
the last measure.

**Where each of the 36 files that do not match stopped**, in the last
table of the output: the byte, the field as a path from the first type
with an element of a repeated field by its number, and the reason.
`rar14.rar` stops "at byte 0, in magic/magic1: expected the bytes 52 61
72 21 1a 07, found 52 45 7e 5e 07 00"; `flac.ogg` "at byte 796, in
pages/2/segments, after pages/2/segments/3: a repetition does not move:
an element takes no byte". Each of the 36 fits the cause found by hand
for the tables above, which had taken a change to a description each
time. Three say less than the cause: for the `mach_o` and `mach_o_fat`
files the reason is "a check does not hold", which is the check the
lowering writes before reading at a position, and does not give the
position, -8. And where several things could not go on at the same
byte, all are told and one is the cause: for `tempo.mid` it is the
third, the mark of a second track looked for at the end of the file,
after the two ways the events of the first track end there.

**How many bytes are given to a field**: those covered by at least one
field that holds no other, each counted once, wherever it was read. It is
counted for the 197 files that match and are at most 1 MiB.

| | |
|---|---:|
| Files of which every byte is given to a field | 116 of 197 |
| Bytes given to a field, in those 197 files | 3 857 880 of 6 368 968 |

That is 60.6 % of the bytes. The table of types gives both for each
type. A file read whole is not always one of the 116: bytes of a sized
field that nothing inside reads belong to no field that holds no other.
And a file read in part can be one: `check` counts to the end of the
sequence of the first type, and what instances read is beyond it.

## What this shows

- The engines agree wherever they both run, on real files, data included.
- One file read whole is read wrong: `lh0.lzh` has a header of level 1,
  is read two bytes off, and its last bytes happen to read as three empty
  records. Reading every byte is not proof. The gate of the corpus asks
  for every byte given to a field and for the file written back; a
  comparison with another parser (brief, section 14, point 17) would have
  caught this one.
- Most of what was left unread at first waited for one construct,
  instances read at a position. Reading them all is stricter than Kaitai,
  which reads one when asked: 15 files that a lazy parser opens no longer
  match. Whether an instance that cannot be read fails the file or is
  left out and told is an open reading (brief, section 14, point 36).
- A repetition whose element reads nothing stops a sound file
  (`flac.ogg`). The rule that every round moves forward is what keeps a
  run from never ending; with a bound on the work of a run, a counted
  repetition could do without it (brief, section 14, point 38). A second
  sound file stops there since the fifth measure, `LongType.class`.
- A structure that holds itself has no end when everything is read, and a
  file where each structure points twice at the next costs twice as much
  at each step: a run needs a bound on its work (point 36).
- Finding why a file does not match took a change to a description each
  time, when the answer had no place, no field and no reason. The
  reference engine now gives them, and `trame check` prints them (brief,
  section 14, point 41).
- The gate of the corpus asks for every byte given to a field: 116 files
  of the 197 measured are there, and 60.6 % of their bytes.
