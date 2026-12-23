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
git submodule update --init kaitai/formats
cargo run -p trame-bench --bin corpus -- fetch corpus/manifest.tsv <store>
cargo run -p trame-bench --bin corpus -- read corpus/manifest.tsv <store> kaitai/formats \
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

**The two engines agree on every file they both read**: 289 of the 303,
the same answer for each, and the same data, as JSON, for the 245 files
that match their description and are at most 1 MiB. The 12 larger ones
are checked and not written out. 18 files match without one instance or
more that cannot be read in them: both engines, checking and writing the
data, leave out the same ones.

The other 14 files are not read yet. They are text, of three types that have no
description and that the model has no structure for: `text/base64`,
`text/c`, `text/csv`. They are in the corpus for the steps to come. The
12 files of `text/json`, `text/plain` and `text/yaml` have no
description either: since the eleventh measure they are read with the
structures the model holds for those syntaxes.

Nineteen measures were taken, each with the commands above:

| | First | With instances read at a position | With more files | With arrays as values | With casts | With a bound on the work | With bit fields wherever they stand | With instances left out and told | With bytes decoded first | With a structure named through its holder | With the text the model knows | With instances and their streams | With values handed between structures | With more numbers kept by a rule, and deeper nesting | With a structure, a stream or an array handed to a type | With what bytes and strings are asked for | With what an array is asked for as a whole | With bytes and strings compared with each other, and with floats |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Files | 179 | 179 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 | 303 |
| Read whole | 71 | 71 | 105 | 109 | 113 | 115 | 116 | 116 | 120 | 120 | 126 | 126 | 126 | 128 | 129 | 137 | 137 | 140 |
| Read in part | 98 | 83 | 92 | 93 | 93 | 93 | 96 | 110 | 112 | 114 | 114 | 114 | 114 | 117 | 117 | 117 | 117 | 117 |
| Does not match its description | 10 | 24 | 29 | 33 | 36 | 33 | 33 | 19 | 19 | 20 | 26 | 26 | 26 | 26 | 28 | 30 | 30 | 30 |
| An engine gave up | 0 | 1 | 1 | 1 | 1 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 |
| Not run: description refused | 0 | 0 | 50 | 41 | 34 | 34 | 30 | 30 | 24 | 21 | 21 | 21 | 21 | 16 | 13 | 3 | 3 | 0 |
| Not run: no description | 0 | 0 | 26 | 26 | 26 | 26 | 26 | 26 | 26 | 26 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 |

"Read whole" counts the bytes of the file from its start to where the
sequence of the first type ends: an instance read elsewhere does not move
that end. How many bytes are given to a field was not measured then: it
is since, below.

Since the second measure the command ends with 1: one file makes both
engines give up, two since the sixth, and at the third some files are
not read.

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

Since the eighth measure fourteen of the fifteen match again, each
without the instance at fault: see "The fourteen files read without an
instance". The fifteenth is `iso9660.raw`: an instance that reads itself
is not one that cannot be read, and the engines still give up on it.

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

## The three files that a bound on the work changes

Since the sixth measure a run counts its steps and gives up past a
bound, and a round of a counted repetition may read nothing (brief,
section 14, point 48). No file that was read stops being read.

| File | Answer | Why |
|---|---|---|
| `flac.ogg` | whole, 796 bytes, the same data from both engines | Its segment of length 0 is now an element like another. |
| `LongType.class` | whole, 278 bytes, the same data from both engines | The second place of a `long` in the constant pool is an entry of no byte. |
| `block_states.lev.nbt` | gave up: more than 15 963 120 steps, both engines | At byte 964 073 a list states 1 696 165 225 elements with 17 238 bytes left. Its elements are of a type the description has no case for, and so read nothing: no count is too large for them. Before, a count larger than the bytes left was refused at once, which was wrong for such an element. The file is not what the description says, and no step shows it. |

`rar5.rar` still stops on an element that takes no byte: its repetition
has no count and goes to the end of the stream, where a round that does
not move would never end.

What giving up costs on `block_states.lev.nbt`, the whole command
included, three runs each on a busy machine:

```sh
trame check --engine compiled  kaitai/formats/game/minecraft_nbt.ksy <the file in the store>
trame check --engine reference kaitai/formats/game/minecraft_nbt.ksy <the file in the store>
```

0.08 to 0.09 s with compiled code, 0.44 to 0.51 s with the reference
engine. Both print "more than 15963120 steps" and end with 1.

## The four files that bit fields bring

Two formats are lowered since the seventh measure and have files: a bit
field is read wherever it stands in a byte, a value deciding it (brief,
section 14, point 51). No other row of the output changes.

| File | Answer |
|---|---|
| `rpm.org-rsa-2048-test.pgp` (`openpgp_message`) | whole, 1 183 bytes, every byte given to a field |
| `colorful_BW_rle.pif`, `colorful_RGB16C.pif`, `colorful_RGB332_rle.pif` (`pif`) | in part: the sequence ends at byte 28, and the instances read the rest; every byte given to a field, 264 of 264 |

Both engines give the same data for the four. The key exercises bit
fields under a condition on real bytes. The three images do not exercise
bit fields in a choice of types: none of them has a table of colours,
where that choice is.

## The fourteen files read without an instance

An instance that cannot be read in a file, and that nothing the file
needs asks for, is left out and told, and the file matches (brief,
section 5.2, and section 14, point 52). Fourteen files that did not
match are read in part since the eighth measure; no other answer of the
output changes, and no file read whole has an instance left out. `trame
check` says which instances, one line each on standard error:

```sh
cargo run --release -p trame-cli -- check -I kaitai/formats \
  kaitai/formats/image/tga.ksy <store>/image/tga.ksy/*
```

| File | Left out | What the command says |
|---|---:|---|
| `mach_o`, 1 file; `mach_o_fat`, 2 | 1 each | `.../blobs/0/blob/body/team_id`: its position is not in its stream |
| `portableexecutable.exe` | 1 | `pe`: the bytes at its position do not match |
| `cramfs.bin` | 1 | `super_block/root/as_dir/children/0/as_dir`: the bytes at its position do not match |
| `gpt_in_mbr.raw` | 2 | `primary`, `backup`: the bytes at its position do not match |
| `lvm.raw` | 2 | `.../metadata_area_descriptors/216/data`: the bytes at its position do not match; `.../217/data`: its position is not in its stream |
| `pcf_font`, 3 files | 6 each | `tables/0`, `3`, `5`, `6`, `7`, `8`, each its `body`: the bytes at its position do not match |
| `01r_00.pcx` | 1 | `palette_256`: the bytes at its position do not match |
| `targa.tga` | 1 | `footer/ext_area`: the bytes at its position do not match |
| `inside_out.s3m` | 8 | the `body` of eight instruments: the bytes at its position do not match |
| `mm2flash.s3m` | 29 | the `body` of twenty-one instruments and of seven patterns, and one `sample`: the bytes at its position do not match |

That is 66 instances in 14 files. In each file they are where the cause
found by hand at the second measure was; `mm2flash.s3m` has more of them
than was seen then. Two files more have instances left out since the
thirteenth measure, 558 instances, because more of them is read: they
are in the section on values handed between structures, below. Three
things to read with these figures:

- `gpt_in_mbr.raw` is read "in part, 0 bytes": the description has no
  sequence, only the two instances, and neither is where it looks. A file
  of any kind matches such a description. The answer says that nothing
  of the file was read, and the two lines say why.
- `portableexecutable.exe` matches with its only interesting part left
  out: `pe` is all of the file past the DOS header.
- For `systemd.journal` what was left out is not told: the plan that
  says it is deeper than the plan that checks, the engines give up on it
  ("operations nested more than 1024 deep"), and the file is checked as
  before, in part.

## The six files that decoding brings

Two formats are lowered since the ninth measure and have files: bytes
that a `process` decodes are decoded into a stream of their own before
they are read (brief, section 14, point 57). No other answer of the
output changes; the three PNG files are still refused, for bytes and
strings as values and no longer for `zlib`.

| File | Answer |
|---|---|
| `nocksum-dir.xar` | whole, 299 bytes, every byte given to a field |
| `md5-dir.xar` | in part, 338 of 354, every byte read given to a field |
| `sha1-file-nocomp.xar` | in part, 443 of 479, every byte read given to a field |
| `flash.swf`, `test4pix.swf`, `200x100.swf` | whole: 140, 609 and 71 bytes, every byte given to a field |

Both engines give the same data for the six. The three archives are the
real bytes on which `zlib` is exercised: their table of contents is
compressed, and the data shows it as the XML it holds. The sequence of
the description ends where the table ends, so the two files that are
read in part stop before what follows it. The three SWF files are not
compressed: they were refused because their description names `zlib`
for the files that are.

Bytes that are decoded before they are read count as given to a field
when every byte they decode to is, and not at all otherwise.

## The three files of ID3v2.4

`id3v2_4` is lowered since the tenth measure: its padding names the tag
through the field that holds it, while the tag is read (brief, section
14, point 58, a reading to confirm). No other answer of the output
changes; `elf` gives 268 bytes more to a field in two of its files, an
instance more being read.

| File | Answer |
|---|---|
| `header-zeros-frames.mp3` | in part, 35 of 256, every byte read given to a field |
| `headerfooter.mp3` | in part, 51 of 606, every byte read given to a field |
| `test.mp3` | no match: at byte 98 the padding has a length of -10 |

Both engines give the same data for the two that match. In `test.mp3`
the frames fill the tag, which ends at byte 98: the header says 88
bytes, not counting its own ten. The description takes the place in the
file from that size, so what is left for the padding is -10 where it is
0. The sum is the description's own: with the ten bytes added, nothing
is left to read and the file would match. It was not tried on a copy.

## The twelve files of text

Since the eleventh measure a type with no description is read with the
structure the model holds for it, when it is text that the model knows:
`text/json` with `json`, `text/yaml` with `yaml`, `text/plain` with
`lines` (brief, section 14, point 63). No description is involved: the
structure is lowered and compiled as one from a description is. No other
answer of the output changes.

| File | Answer | Bytes given to a field |
|---|---|---:|
| `json.json` | whole | 1 of 1 |
| `featurecollection_point.json` | whole | 104 of 127 |
| `NoData-pad.json` | whole | 225 of 382 |
| `stac_item.json` | no match at byte 146 | - |
| `ascii.json` | no match at byte 19 | - |
| `README.privsep` | whole | 8 008 of 8 181 |
| `README.dns` | whole | 1 568 of 1 615 |
| `images/README` | no match at byte 864 | - |
| `gb18030-utf8.txt` | no match at byte 6 | - |
| `ci.yml` | whole | 1 158 of 1 736 |
| `release-drafter.yml` | no match at byte 742 | - |
| `cpio.yaml` | no match at byte 118 | - |

Both engines give the same answer for the twelve and the same data for
the six that match. The bytes not given to a field are those between
the values: spaces, ends of lines, commas, quotes.

The six that do not match, each looked at in the file:

- `stac_item.json` has a comma before the end of an array, and
  `ascii.json` one value on each line: neither is JSON as RFC 8259 has
  it. Python's `json` refuses both, the first at the comma (byte 142),
  the second at byte 19 as trame does.
- `images/README` and `gb18030-utf8.txt` are UTF-8: the first stops on
  `c3 a4`, the second on `ef bc`. `lines` is lines of printable ASCII.
- `release-drafter.yml` has a block scalar (`template: |`) and
  `cpio.yaml` a sequence in the flow style (`urls: ["https://...`), in a
  file of several documents. Both are YAML; `yaml` reads the block
  style only, one document, with plain and quoted scalars.

So two are right to be refused, and four say what the structures of the
model lack on real files.

## What instances and their streams bring

At the twelfth measure no answer of the output changes: the same files
are read whole, in part, or do not match. What changes is what is read
of them (brief, section 14, point 65). The plans of seven descriptions
leave fewer instances unread: `elf` 2 where it left 6, `mach_o` and
`mach_o_fat` 1 where they left 2, and `exif`, `jpeg` and
`resource_fork` none. And four files give more bytes to a field:

| File | Bytes given to a field, before | After |
|---|---:|---:|
| `4x4.tiff` | 134 of 264 | 239 |
| `sub_ifd_valid.tiff` | 22 of 32 | 32, every byte |
| `python.tiff` | 166 of 1 326 | 281 |
| `.DS_Store.ctf` | 1 309 of 6 148 | 1 329 |

The three of `exif` read the directories that a field names in the
stream of the file or in its own, by a condition: the stream an
instance is read in may now be one of two. Both engines give the same
data for the four.

## What values handed between structures bring

At the thirteenth measure no answer of the output changes either (brief,
section 14, point 66). The plans of six descriptions leave fewer
instances unread: `pcf_font` none where it left 3, and `chrome_pak`,
`ext2`, `microsoft_pe` and `vfat` none where they left 1. `elf` leaves 6
where it left 2, because more of it is lowered: its plan has 53 rules
where it had 23, and the six instances it leaves each need one number
more than the 16 a rule keeps. `gguf` stays refused, for that limit
alone. Six files give more bytes to a field:

| File | Bytes given to a field, before | After |
|---|---:|---:|
| `hello_world.out` (`elf`) | 645 of 996 | 977 |
| `elf-NetBSD-x86_64-echo` | 6 405 of 9 552 | 9 263 |
| `gcc-amd64-mingw-exec` (`microsoft_pe`) | 272 124 of 273 083 | 272 131 |
| `v4.pak` | 39 of 63 | 63, every byte |
| `v5-utf16.pak` | 30 of 50 | 50, every byte |
| `v5.pak` | 40 of 64 | 64, every byte |

The resources of a `.pak` each end where the next begins: an element
asks for the one after it.

Two files have instances left out that had none, and `trame check`
says which:

- `gcc-amd64-mingw-exec`: the `data` of 557 of its 1 788 symbols, "its
  position cannot be worked out". The description reads them in the
  section the symbol names, `sections[section_number - 1]`, and the
  file has 17 sections: in the data both engines give, those 557 are
  the symbols whose number names none (0 for 485 of them, 65534 for 42,
  65535 for 23, another number for 7), and the 1 231 others have their
  `data`.
- `fat12.raw`: `root_dir`, "the bytes at its position do not match". The
  directory has records that are not used, with a date of day 0 and
  month 0, and `dos_datetime` asks for a day and a month of 1 at least.
  With a copy of that description that asks nothing of them, made
  outside the repository, the instance is read.

Both were unread by the plan before, and so not tried. A parser that
reads an instance when it is asked for fails on them too, when they are
asked for.

## What the limits of a plan bring

At the fourteenth measure five files more are read, and no file is
read less (brief, section 14, point 70). A rule keeps 32 numbers where
it kept 16, and nests 256 deep where it nested 32: `rpm` and `gguf`
are lowered, and the plans of `dex`, `mach_o`, `mach_o_fat` and
`ds_store` leave no instance unread where each left one. `elf` leaves
5 where it left 6, and its files give the same bytes to a field.

| File | Before | After |
|---|---|---|
| `ggml-vocab-bert-bge.gguf` | not run: description refused | whole, every byte given to a field: 627 549 |
| `ggml-vocab-gpt-2.gguf` | not run: description refused | whole; over 1 MiB, its bytes are not counted |
| `hardlinks-ghosts-v4.rpm` | not run: description refused | in part: 6 777 of 7 829 read, 6 777 given to a field |
| `hardlinks-ghosts-v6.rpm` | not run: description refused | in part: 7 216 of 7 492 read, 7 216 given to a field |
| `hello-1.0-1.x86_64.rpm-v3` | not run: description refused | in part: 1 702 of 4 374 read, 1 702 given to a field |
| `FieldsTest.dex`, `FillArrays.dex`, `Test.dex` | 745 of 940, 623 of 884, 470 of 552 given to a field | every byte |
| `a_dynamic` (`mach_o`) | 2 437 of 50 038 | 2 485 |
| `MachO-iOS-armv7-armv7s-arm64-Helloworld` | 147 775 of 306 240 | 148 450 |
| `a_dynamic`, `a_static` (`mach_o_fat`) | 4 267 of 115 574, 4 180 of 115 573 | 4 363, 4 308 |
| `.DS_Store.ctf` | 1 329 of 6 148 | 1 645 |

Why the three `rpm` files stop where they do was not looked for, nor
which instance of `rpm` is left unread in them. The
three files of `zchunk` stay refused, for an element of bytes alone
where the limit of 16 numbers was named with it.

## What a structure handed to a type brings

At the fifteenth measure three files more are run by both engines, and
no file is read less (brief, section 14, point 73).
`fasttracker_xm_module` is lowered, and the plan of `sqlite3` leaves
no instance unread where it left one.

| File | Before | After |
|---|---|---|
| `ft2_delay_defaults.xm` | not run: description refused | whole, 2 518 of 2 614 bytes given to a field |
| `format_xm_pattrunc.xm`, `bidi_sync.xm` | not run: description refused | no match |
| `Chinook_Sqlite.sqlite` | 114 bytes given to a field | 119 |

The two files that do not match stop "at byte 80, in
header/pattern_order_table: 256 elements are asked for and 1 byte is
left". Each says at byte 60 that its header has 21 bytes, counted from
there: 17 after that number, of which 16 are the fields before the
table. The description asks for 256 entries whatever the header says:
the count it would take from the file, `song_length`, is commented
out. The third file says 276, which leaves 256. Read on the bytes, by
hand.

Two files of `sqlite3` have instances left out that had none:
`first_geometry_null.db`, 5, and `downloads.sqlite`, 1, each the
`body` of a cell of the root page. The plan did not read that instance
before, so it was not tried. The worker looked for the cause: a field
of a record, `as_str`, has its condition commented out in the
description where the field before it has one, and with the condition
put back in a copy made outside the repository both engines read
those records. The integrator did not check it.

## What bytes and strings asked as values bring

At the sixteenth measure ten files more are run by both engines, and
no file is read less (brief, section 14, point 75). `zchunk`, `uf2`,
`nitf` and `png` are lowered, and the plans of `icc_4` and `riff`
leave no instance unread where each left one.

| File | Before | After |
|---|---|---|
| `mini-dict.zck`, `mini-uncomp-cksums.zck`, `mini-dict.zhr` | not run: description refused | whole, every byte given to a field: 280, 308, 202 |
| `png-transparent.png` | not run: description refused | whole, every byte given: 67 |
| `atch-zlib.png` | not run: description refused | whole, 242 of 243 bytes given |
| `gimp-v2.10-exif-iptc-xmp-icc-thumb.png` | not run: description refused | whole, 8 787 of 9 170 bytes given |
| `Adafruit-Feather-RP2040-Passthru.uf2` | not run: description refused | whole, 22 776 of 39 936 bytes given |
| `Pico-RP2040-Passthru.UF2` | not run: description refused | whole, 39 128 of 68 608 bytes given |
| `rgb.ntf`, `fake_nsif.ntf` | not run: description refused | no match |
| `sRGB_v4_ICC_preference.icc` | in part, 240 bytes given to a field | in part, 60 956 |

The three files of `png` are read with the description of the
gallery, 169 rules, by both engines, which give the same data.

The two files of `nitf` do not match, and neither is read wrong.
`fake_nsif.ntf` is what its name says: it stops "at byte 0, in
header/file_profile_name: expected the bytes 4e 49 54 46 ("NITF"),
found 4e 53 49 46 ("NSIF")". `rgb.ntf` stops "at byte 844, in
image_segments/0/image_sub_header, after
image_segments/0/image_sub_header/num_bands: a check does not hold".
Its bytes there are `0NC3R`: no comment, a compression of `NC`, then
the number of bands, 3. The description reads four bytes of
`compression_rate_code` after the compression, whatever it is, so the
number of bands is read four bytes on, where there is a space: a
string that writes no number, which is no match where `to_i` is
looked for. Read on the bytes, by hand.

The three files of `nix_nar` stay refused, for an order between the
names of two entries, alone.

## What arrays, bytes compared and floats bring

No file is read less at any of these three measures, and no file that
was read says anything else.

At the seventeenth (point 76), the plan of `ttf` leaves no instance
unread: its file gives 219 521 bytes of 372 120 to a field where it gave
852. At the eighteenth (point 78), the three files of `nix_nar` are read
whole, every byte given to a field: 120, 856 and 2 416. At the nineteenth
(point 80) nothing changes: the corpus has no file of `avantes_roh60`,
the one description that waited for floats.

## Where files stop, and the bytes given to a field

The reference engine says, for an input that does not match, the
furthest byte it reached, the field it was reading there and why it
could not go on, and the report has two more things, given here as of
the last measure.

**Where each of the 30 files that do not match stopped**, in the last
table of the output: the byte, the field as a path from the first type
with an element of a repeated field by its number, and the reason.
`rar14.rar` stops "at byte 0, in magic/magic1: expected the bytes 52 61
72 21 1a 07, found 52 45 7e 5e 07 00"; `rar5.rar` "at byte 8, in blocks:
a repetition does not move: an element takes no byte; or at byte 8, in
blocks: 57 bytes left where the end should be". Each of the 20 that
had a description at the fourteenth measure fits the cause found by
hand for the tables above, which had taken a change to a description
each time; the two of `fasttracker_xm_module` and the two of `nitf`
are in the two sections above; the six of text are in the section on
the files of text. Where several things could not go on at the same
byte, all are told and one is the cause: for `tempo.mid` it is the
third, the mark of a second track looked for at the end of the file,
after the two ways the events of the first track end there. Until the
eighth measure the table had 33 files: the fourteen that are now read
without an instance stopped there, three of them (`mach_o`,
`mach_o_fat`) on "a check does not hold", which did not give the
position, -8. They now say "its position is not in its stream".

**How many bytes are given to a field**: those covered by at least one
field that holds no other, each counted once, wherever it was read. It is
counted for the 245 files that match and are at most 1 MiB.

| | |
|---|---:|
| Files of which every byte is given to a field | 143 of 245 |
| Bytes given to a field, in those 245 files | 5 110 229 of 7 992 913 |

That is 63.9 % of the bytes, where the sixteenth measure had 61.2 % of
those of 242 files, the fifteenth 60.4 % of
those of 234 files, the thirteenth 56.9 % of
those of 229 files and the seventh 60.6 % of those of 203: twelve files
more were read after the seventh without the
instances that held most of their bytes, 230 860 given of 834 504. The
six files of the ninth measure add 1 900 bytes given of 1 952, the two
of the tenth 86 of 862, the six of text of the eleventh 11 064 of
12 042; at the twelfth four files give 250 bytes more, at the
thirteenth six give 3 265 more. At the fourteenth four files more are
counted, with 643 244 bytes given of 647 244, nearly all of them in
one file of `gguf`, and eight give 1 801 more. At the fifteenth one
file more is counted, with 2 518 bytes given of 2 614, and one gives 5
more. At the sixteenth eight files more are counted, with 71 790 bytes
given of 118 814, and the file of `icc_4` gives 60 716 more. At the seventeenth the file
of `ttf` gives 218 669 more, and at the eighteenth three files more are
counted, with their 3 392 bytes all given. The table
of types gives
both for each type. A file read whole is not always one of the 143: bytes of a sized field that nothing inside reads belong to no
field that holds no other. And a file read in part can be one: `check`
counts to the end of the sequence of the first type, and what instances
read is beyond it.

## What this shows

- The engines agree wherever they both run, on real files, data included.
- One file read whole is read wrong: `lh0.lzh` has a header of level 1,
  is read two bytes off, and its last bytes happen to read as three empty
  records. Reading every byte is not proof. The gate of the corpus asks
  for every byte given to a field and for the file written back; a
  comparison with another parser (brief, section 14, point 17) would have
  caught this one.
- Most of what was left unread at first waited for one construct,
  instances read at a position. Reading them all was stricter than
  Kaitai, which reads one when asked: 15 files that a lazy parser opens
  no longer matched. An instance that cannot be read is now left out and
  told, and 14 of the 15 match again (brief, section 14, point 52).
- A file that matches is not a file that is read: `gpt_in_mbr.raw`
  matches with no byte read and `portableexecutable.exe` without its
  `pe`. The count of instances left out stands beside the answer for
  that, and the bytes given to a field say it too.
- A repetition whose element reads nothing stopped two sound files,
  `flac.ogg` and `LongType.class`. The rule that every round moves
  forward was what kept a run from never ending. A run now has a bound
  on its work, a counted repetition does without the rule, and both
  files are read whole (brief, section 14, point 48).
- A file where each structure points twice at the next cost twice as
  much at each step: the bound ends it in milliseconds. A structure that
  holds itself still ends at the limit of depth (`iso9660.raw`): what to
  read once is to be said (point 36).
- Finding why a file does not match took a change to a description each
  time, when the answer had no place, no field and no reason. The
  reference engine now gives them, and `trame check` prints them (brief,
  section 14, point 41).
- The structures the model holds for text read real files, by both
  engines with the same data: six of twelve. Two of the others are
  right to be refused; four say what those structures lack: UTF-8 in
  plain text, and the block scalars, the flow style and the several
  documents of YAML (brief, section 14, point 63).
- The gate of the corpus asks for every byte given to a field: 143 files
  of the 245 measured are there, and 63.9 % of all their bytes are given.
