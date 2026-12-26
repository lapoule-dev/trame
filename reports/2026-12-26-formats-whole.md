# What describing our formats to the end showed

Date: 2026-12-26. Brief, point 126. The descriptions of `formats/` were
carried to the end of each format: every byte of a file in a named field,
down to what is compressed, encrypted or media. This is what the work showed
of trame, and what was chosen on the way.

It is not a milestone report.

## Reproduce

`trame` is the command built at 49734cf, before the tour; the commands are
run from the root of the repository. `$S` and `$N` are directories of the
machine the tour was made on: `$S/nx/ours/gen` and `$S/given` hold files that
other programs made (those that `crates/trame-cli/tests/our_formats.rs`
names), `$N/x` and `$N/y` small descriptions and files written for one
finding. They are not in the repository: what matters of each is written out
in its row, and a row is reproduced by writing that description again.

## Raised while describing the formats

In this order: what slows reading or writing; what a description cannot say,
or says and trame does not follow; the messages that mislead; the checksums
that are missing.

| What happens | Shown by | What it asks of trame |
|---|---|---|
| The key of a `switch-on` that is a computed instance seems to be worked out again for each case. Reading the description of EBML, which has 198 cases (`grep -c '^            kind::' formats/ebml.ksy`), takes 1.0 s of processor before the file is read, and 0.17 s when the key is handed to the type as a parameter | EBML, `body`: `time trame check formats/ebml.ksy $S/nx/ours/gen/a.mkv`, then the same with `$N/e1/ebml.ksy` | the lowering works the key of a `switch-on` out once |
| Reading the description of 7z takes 0.5 to 0.7 s of processor for a file of 109 bytes. The cause was not looked for | 7z, the whole: `time trame check formats/seven_zip.ksy $N/made/t2/empty.7z` | a measure of the lowering, construct by construct |
| The pack of the formats goes from 387,275 to 6,121,333 bytes. The largest shares: 7z 1,587,622, EBML 1,356,817, HDF5 708,171, `iso_boxes` 663,194 | `cargo xtask formats formats pack.bin`, here and with the `formats` of 49734cf. A share: the same with a directory that holds one description, less the 288,134 bytes of an empty one | as the first row, and code that is shared between the cases of a choice |
| A type of an imported file that reads at a position in `_root._io` is refused when it is used by its own name (`type: t2::box`); it is accepted when the first type of that file is what is used | MP4, `chunks` of `stco`: `trame parse $N/x/t1.ksy $N/x/a.bin` says "instances read at a position are not printed: t2::offset/chunk" | `_root._io` of an imported type is the stream of the file |
| A stream handed over as a parameter (`type: io`) is read, but `--whole` and `--from` fail | MP4, as its boxes were first written: `trame parse --whole $N/x/t4.ksy $N/x/a.bin` says "the stream that it stands in is not known" | the place of a parameter of type `io`, followed to the stream it was given |
| Two fields of bits that fill a byte, both under the same `if`, then a number of bits in the other order (`b1`, `b7`, then `b16be`): refused. Without the `if`, or with `u2be`, it is read | 7z, `number`: `trame parse $N/y/l.ksy $N/y/l.bin` says "bits/two orders in one byte" | fields under one same condition counted together to tell where a byte ends |
| A type whose later fields use more than 32 of its values is refused, and the message names none of them | 7z, `unpack_info` as it was first written: `trame check $N/y/q.ksy $N/y/q.bin` (33 lengths, then 33 fields sized by them) says "type/more than 32 values kept". With 32 it is read (`$N/y/q32.ksy`) | a higher bound, or the names of the values in the message |
| A field whose bytes are JSON cannot be cut into what it says: the offsets of tensors stay in a text, and do not follow a change | Safetensors, `header`; Avro, the schema in `metadata`: `trame parse formats/safetensors.ksy $S/nx/ours/gen/a.safetensors` gives the header as one string | a layer: a field read by a syntax, whose values can be referred to |
| A compressed stream that does not say how long it is cannot be followed by anything | Git pack, `objects`: `trame parse formats/git_pack.ksy $S/nx/ours/gen/a.pack` gives all the objects as one run of bytes | a layer that says how many bytes its decoder took |
| A number written in groups of bits cannot be given by its worth: only its groups can | Avro, `num_records`: `trame write formats/avro.ksy --set 'blocks[0].num_records.value=5' $S/given/a.avro` says "has no value"; `trame write $N/y/a.ksy --from $N/y/a.json` says "x.groups: it is not given". The same in WebAssembly, EBML, Redis and 7z | a computed instance that can be given, when what it is worked out from can be solved |
| A number that needs one group more, or a wider form, is refused: the number of groups does not change by itself | xz, `len_unpadded`: `trame write formats/xz.ksy --set "stream.parts[0].block.chunks[0].data=$(printf '00%.0s' $(seq 200))" $N/made/xzt/a.xz` says "groups would have 1 element, and its number of elements is 2". The same for the forms of Redis, 7z and EBML | the shortest form that holds the value, chosen when a number changes |
| Padding that is not given in `--add` is refused, even when its size is 0 | WAVE, `padding`: `trame write formats/wave.ksy --add 'body.chunks[]:={"id":"41424344","data":"0011"}' $S/nx/ours/gen/a.wav` says "body.chunks[3].padding: it is not given" | zeros for bytes that nothing refers to and whose size follows |
| A length written as decimal text follows a change, but must be given with `--add` | tar, `len` of a record of pax: `trame write $N/y/c.ksy --add 'rows[]:={"data":"0011"}' $N/y/c.bin` says "rows[1].len: it is not given" (`size: len.to_i`) | the inverse of `to_i`, as wide as the text is said to be |
| A size with a case apart for 0 follows a change, but is not worked out when it is not given | `size: 'len == 0 ? 0 : len - 1'`: `trame write $N/y/g.ksy --add 'rows[]:={"data":"0011"}' $N/y/g.bin` says that the size "is 0: no field of the file says it" | the branches of a condition tried one after the other |
| A field that `valid: len` holds equal to another does not follow it | `trame write $N/y/d.ksy --set 'rows[0].data=0011' $N/y/d.bin` is refused. With `-relation: {value: len}` beside it, it follows (pcapng, `len_again`) | an equality in `valid` taken for what the field is worth |
| A shorter text is refused in a `strz` of fixed size that the text fills; it is accepted when there is already a terminator | `trame write $N/x/s.ksy --set name=ab $N/x/s.bin` (`type: strz, size: 8`) says "would take 2 bytes, and its size is 8"; `$N/x/s2.bin` is written | a terminator, then zeros, when the text gets shorter than its field |
| An instance at `pos: at + ofs` with an `if` that names `ofs` does not move with what it points at | HDF5, `free` of `heap`: `trame write $N/x/p9.ksy --set name=abcd $N/x/p3.bin` says "free would stand at 9, and its position is 7". The same instance moves without the `if`, and with a `switch-on` in its place (`formats/hdf5.ksy`) | an `if` on a position solved as the position is |
| An element that has an instance elsewhere cannot be removed, even one of no byte | MP4, `chunks` of `stco`: `trame write $N/y/h.ksy --remove 'rows[1]' $N/y/h.bin` says "it stands elsewhere than what holds it, which cannot go" | an instance that shares its bytes, or has none, goes with its element |
| Bytes that an instance of size 0 points into cannot be changed | `trame write $N/y/i.ksy --set data=0011223344 $N/y/i.bin` says "there: its bytes are also those of another field" | an instance of no byte shares none |
| When two instances stand at the end of the file, and the first gives the size and the place of the second, the values alone do not make the file again: they are one byte off. With `--whole` they do | ORC, `postscript`: `trame parse formats/orc.ksy $N/made/zlib.orc > o.json`, then `trame write formats/orc.ksy --from o.json`, says "stripes would take 4137 bytes, and its size is 4138". The same for each file of ORC in `$N/all.tsv`. Smaller: `$N/x/e1.ksy` | the sizes at the end of a file solved together |
| Two lists tied by their index cannot both lose an element, or gain one, when the second is inside an element of the first | `trame write $N/x/r7.ksy --remove 'items[1]' --remove 'items[3].table[1]' $N/x/r6.bin` says "the file would be read otherwise, from its end on". Two lists side by side do | the indexes of the second list counted after the change |
| A list whose count is that of another, and whose elements all follow from it, does not grow or shrink by itself | xz, `records` of `index`: `trame write $N/y/ra.ksy --remove 'rows[1]' $N/y/ra.bin` says "again would have 2 elements, and its number of elements is 1". With `--remove 'again[1]'` too, it is written | an element whose every field follows is made, or goes, with the count |
| The length of a block of Avro is worked out in full, and is told to be chosen: "only its bits 0x1 follow from the rest". Known before the tour | Avro, `len_records`: `trame write formats/avro.ksy --set "blocks[0].records=$(printf '00%.0s' $(seq 100))" $S/given/a.avro` | the message for a number whose bits come from several groups |
| `check` says that a relation "does not hold" when it cannot be worked out: every good file with `checksum: unknown` is told so, and is then said to be ok | LZ4, `header_checksum`: `trame check formats/lz4_frame.ksy $S/nx/ours/gen/a.lz4`. The same in Zstandard, xz, FLAC, bzip2, Redis and HDF5 | another word for what is not checked than for what is wrong |
| `valid: len` that no longer holds is refused without the name of the field: "with these values the file would not be what the description says" | `trame write $N/y/d.ksy --set 'rows[0].data=0011' $N/y/d.bin` | the path of the field that refuses |
| Nothing that a `checksum: unknown` covers can be changed, even when the new checksum is given with the change | xz, `check`: `trame write formats/xz.ksy --set 'stream.parts[0].block.chunks[0].control=225' $S/nx/ours/gen/a.xz`; both at once: `trame write $N/y/k.ksy --set data=0000 --set hash=7 $N/y/k.bin` | a checksum that is given is taken |
| Checksums of bytes of the file that trame does not have | XXH32 in LZ4 (header and blocks), CRC-64 in Redis, lookup3 in HDF5 from version 2 of the superblock on: `grep -n 'checksum: unknown' formats/*.ksy` | XXH32, the CRC-64 of Redis and lookup3, as kernels |
| Checksums of what the bytes decode to | the content in LZ4 (XXH32) and Zstandard (XXH64), `check` in xz (CRC-32, CRC-64 or SHA-256), the CRC of a block in bzip2, the MD5 of FLAC: the same command | a layer that decodes, then the checksum over what it gives, with XXH64 and the CRC-64 of xz as kernels |

Withdrawn. An offset counted from the start of an enclosing structure was
reported as impossible to say. It can be said: `type: part(_io.pos)` hands the
start over, and `pos: start + ofs` follows a change, also through structures
within structures (`trame write $N/y/n2.ksy --set
'boxes[1].body.boxes[0].body.name=long' $N/y/n2.bin`). It is `iso_boxes` that
does not use it yet, for `data_offset` of `trun` and the sizes of `sidx`. It
was not tried there.

## Chosen, to confirm

| The choice | The other way it could go |
|---|---|
| What a field is worth is said by `-relation` in our own `.ksy` | a line in `formats/relations.tsv`, as for the descriptions of others, so that ours are plain Kaitai |
| A box, a block, a section or a message of an unknown kind is given as bytes, and the file is read | the file is refused, or the kind is told on standard error |
| An HDF5 object that two names point at is given in full under both, and by its path only when it is within itself | in full once, by its path elsewhere: shorter when a file has many links. As it is, a change under one name shows under the other, and two that disagree are refused |
| The elements of an HDF5 dataset are numbers or strings when no filter changes them and their type is one of these, and bytes otherwise | bytes always, or the filters undone by a layer |
| In `crates/trame-bench/tests/family.rs`, "`iso_media` is above `avif`" is replaced by "avif, heic and `iso_media` share the form that starts with a length and `ftyp`". A format is above another only when its form drops nothing, and `iso_media` now has boxes within boxes and reads at positions: `cargo run -p trame-bench --bin family -- json formats kaitai/formats` gives it `"whole":false`. The arrows from `iso_media` to avif, heic and m4a were the only ones proven between two descriptions (`$N/fam-old.json`, and `$N/fam-new.json` where there is none), and no test holds such an arrow any more | the arrow by definition: three lines in `formats/inside.tsv` for avif, heic and m4a; or a form that follows a structure within itself; and a test of an arrow on two small descriptions |
| The types of the boxes are in a file of their own, `iso_boxes.ksy`, which is then a format of the pack and of the graph | a directory of shared types, that the pack and the graph leave out |
| An offset has beside it an instance of no byte at the place it gives, by which it follows what it points at. The data shows it as an empty string (`start`, `target`) | a relation for offsets that shows nothing |
| A checksum whose kind is known but that trame cannot work out is `checksum: unknown`: changes under it are refused | no relation: the file is written with a checksum that is wrong |
| `ebml.ksy` keeps its `switch-on` on a computed key, and is slow to read | the key handed over as a parameter: fast, with one level more in every value |
| An EBML element of unknown size is its head alone, and what it holds follows in the same list | what it holds inside it, up to an element that cannot be there |
| Refused: an image sequence by `avif.ksy` (brand `avis`), an HDF5 file with bytes of the user before its superblock, a tar entry of 8 GiB or more, a tar archive without the mark `ustar` | each read by one more case |
| In pcapng every section is read in the order of bytes of the first | an order for each section |
| A pack and an index of Git are read as those of a repository with SHA-1: nothing in the file says it | a parameter for the size of a name |

## Formats that are not read whole

HDF5 is the only one that leaves bytes to `_rest`. In the others that are
described, `_rest` is empty and the bytes are in a named field. The files are
those of `$N/all.tsv` (kind, result, size, bytes left, path), written by
`$N/bin/all.sh`. For HDF5, `trame parse --whole formats/hdf5.ksy FILE > v.json`
then `python3 -I $N/bin/rest.py v.json`, over 19 files. For the others,
`left FORMAT FIELD`:

```sh
left() {
  awk -F'\t' -v k="$1" '$1==k && $2=="same" {print $5}' $N/all.tsv |
  while read -r f; do trame parse formats/$1.ksy "$f"; done |
  python3 -c 'import json,sys
def w(v): return sum(len(x)//2 if k==sys.argv[1] and isinstance(x,str) else w(x) for k,x in v.items()) if isinstance(v,dict) else sum(map(w,v)) if isinstance(v,list) else 0
print(sum(w(json.loads(l)) for l in sys.stdin))' "$2"
}
```

- HDF5: 56,895 of 2,155,023. The links and the attributes in a fractal heap, the chunks that an array or a tree of version 2 points at, and space that is free or was given back. The layouts of version 1 and 2 are not described either: no sample.
- PDF: not described, only its signature is read. It is a text: its offsets are decimal numbers in that text, and the first is found by searching from the end.
- Git pack: 163,376 of 163,600 (`left git_pack objects`). An object does not say how many bytes its compressed data takes.
- bzip2: 91,723 of 91,897 (`left bzip2 data`). Codes and blocks start on any bit; only the header of the first block is read.
- Avro: 1,267,596 of 1,275,452 (`left avro records`). The schema that lays the records out is JSON in the metadata.
- ORC: 80,858 of 84,950 (`left orc stripes`). The columns are encoded in several ways and most often compressed; a compressed footer is bytes too.
- WebAssembly: 2,979,114 of 4,724,769 (`left wasm code`). The instructions of the functions are not described.
- FLAC: 27,680 of 53,433 (`left flac frames`). A frame does not say its length.
- Redis: 1,858 of 215,983 (`left redis_rdb data`). From the first value of a stream or of a module on: it does not say how long it is.
- Safetensors: 67 of 459 (`left safetensors tensors`). Where each tensor stands is said in a JSON text.
- EBML: 77,500 of 87,820 (`left ebml frames`). This is the media; the frames of a block that holds several are not cut apart.
- MP4, HEIC, AVIF, M4A: nothing left to `_rest`; the media and the boxes without a case (`alac`, `dOps`, `dac3`, `vpcC`, `saio`, `saiz`, `senc`, `chan`, `fiel`, `gmin`, `text`, `tmcd`, `auxi`, `ccst` and the place where a film was shot) are bytes. They were not counted.
- Git index: nothing left to `_rest`; its bitmaps and its cache of what is not tracked are bytes. They were not counted.
- Zstandard, LZ4, xz, 7z, WOFF2: nothing left to `_rest`; only what is compressed or encrypted is bytes, as was asked.

## What is tested, and what is not

Of the 24 formats whose description was carried further, 4 have a test of
the repository that reads a file with the description and follows a change:
tar, 7z, xz and the index of Git (`crates/trame-cli/tests/our_formats.rs`).
Six rules were broken by hand there, and each time the test failed. Every
other rule of those 4, and every rule of the other 20, was never broken by
hand, and no test of the repository reads a file with those 20:
`crates/trame-bench/tests/family.rs` reads the descriptions, not files, and
`cargo xtask formats` only makes their plans.

For every other format the check was a command outside the repository, run by
hand: `$N/bin/rt.sh DESCRIPTION FILE...`, which does `trame parse --whole`
then `trame write --from` with both engines, and compares with the file. Then
`$N/bin/all.sh` did it again over all the samples with the default engine; the
counts below are the lines `same` of what it writes, `$N/all.tsv`. `$N` is the
directory `notes-formats` of the worker. "Whole" means that nothing is left to
`_rest`: what stays as bytes in a named field is in `findings.md`.

"A sample" below is a file that was there before the tour, made or fetched by
others: its maker is named only where the worker saw it.

- **avro**: not broken by hand.
  - Whole: by the commands, 4 files; no test. Made by: two are files of the crate `apache-avro`; the maker of the two others was not looked for. No other program read a file after a change.
- **wasm**: not broken by hand.
  - Whole: by the commands, 6 files; no test. Made by: modules found in installed packages and one clone; their compilers were not looked for. No other program read a file after a change.
- **flac**: not broken by hand.
  - Whole: by the commands, 3 files; no test. Made by: ffmpeg for one; one is that file with blocks of metadata added by a script of the worker, so no other program vouches for those blocks. No other program read a file after a change.
- **iso_media** and **iso_boxes**: not broken by hand. `families_that_are_known_are_found` (`crates/trame-bench/tests/family.rs`) failed on the new description, because of what it asserted of the graph: the assertion was replaced. That is no rule broken on purpose.
  - Whole: by the commands, 11 files; no test. Made by: ffmpeg for eight; the three others are samples. ffprobe read files after a change.
- **avif**: not broken by hand.
  - Whole: by the commands, 2 files; no test. Made by: Pillow for one, a sample for the other. A second file of Pillow, animated, is refused. Pillow read a file after a change.
- **heic**: not broken by hand.
  - Whole: by the commands, 1 file of 82 bytes; no test. Made by: a script (`given/gen2.py`), box by box. No real HEIC image is behind this one.
- **m4a**: not broken by hand.
  - Whole: by the commands, 2 files; no test. Made by: ffmpeg for one, a sample for the other.
- **zstd_frame**: not broken by hand.
  - Whole: by the commands, 8 files; no test. Made by: pyarrow for one, with a frame to skip added by a script; the others are test files of a crate and of Go, and a sample. No other program read a file after a change.
- **lz4_frame**: not broken by hand.
  - Whole: by the commands, 2 files; no test. Made by: pyarrow for one, with a frame to skip added by a script; a sample for the other. No other program read a file after a change.
- **git_index**: broken: the SHA-1 at the end taken from `version` and not from `magic`. Failed: `the_index_of_git_follows_a_change`. Not broken: the versions, the flags, the padding, the extensions.
  - Whole: that test for one entry, and the commands for 11 files. Made by: Git 2.43, both files that the test compares. `git ls-files` read files after a change.
- **git_pack**: not broken by hand.
  - Whole: by the commands, 7 files; no test. Made by: Git, and the servers that sent the clones.
- **tar_ustar**: broken: the byte that stands for the checksum in its own sum, 0x21 for 0x20. Failed: `the_checksum_of_a_tar_header_follows_a_change`. Not broken: the sizes in octal, the padding, the records of pax, the sparse maps of GNU.
  - Whole: that test for one entry, and the commands for 8 files. Made by: GNU tar 1.35 for what the test compares; for the files, GNU tar, the test files of Go, and samples. GNU tar listed files after a change.
- **pcapng**: not broken by hand.
  - Whole: by the commands, 3 files; no test. Made by: scripts of ours, all three (`given/gen2.py`, `$N/bin/pcapng.py`). No capture of another program is behind this one.
- **tzif**: not broken by hand.
  - Whole: by the commands, 7 files; `trame check` over the files of `/usr/share/zoneinfo` said `ok` of each; no test. Made by: the files of the system. `date` read a file after a change.
- **npy**: not broken by hand.
  - Whole: by the commands, 25 files; no test. Made by: NumPy for all but two samples whose maker was not looked for. No other program read a file after a change.
- **orc**: not broken by hand.
  - Whole: by the commands, 10 files; no test. Made by: pyarrow for four, four more are its test files, two are samples. pyarrow read a file after a change.
- **redis_rdb**: not broken by hand.
  - Whole: by the commands, 10 files; no test. Made by: redis-server for seven; one of an old version was written byte by byte by a script, then loaded by redis-server; one is a file that trame changed; one is a sample. redis-server loaded files after a change.
- **ebml**: not broken by hand.
  - Whole: by the commands, 8 files; no test. Made by: ffmpeg for four; one is a file of these that trame changed; three are samples. ffprobe read files after a change.
- **xz**: broken, two: the CRC-32 of the index taken from `num_records` on and not from `len_header`; the 7 bits of a group cut to 6. Failed: `the_index_of_xz_follows_a_change`, both times. The second was not seen at first: the values of the test fitted in 6 bits. The test was given longer data, and then failed. Not broken: the CRC-32 of the headers, the padding, the sizes of the chunks.
  - Whole: that test for one block, and the commands for 8 files. Made by: XZ Utils 5.4, both files that the test compares, and the files but for two samples; one of them is several outputs of `xz` put end to end. `xz -t` read files after a change.
- **bzip2**: not broken by hand.
  - Whole: by the commands, 9 files; no test. Made by: bzip2 for two; the others are test files of Go and of a corpus for fuzzing, and a sample. No other program read a file after a change.
- **seven_zip**: broken, two: Adler-32 for the CRC-32 of the header; the CRC-32 of the first header stopped at `next_header_size`, one field too soon. Failed: `the_checksums_of_a_7z_header_follow_a_change`, both times. Not broken: the packed streams, the coders, the numbers of 1 to 9 bytes, the substreams.
  - Whole: that test for an archive of one empty file, and the commands for 23 files. Made by: py7zr 1.1.5, both files that the test compares, and 21 of the files; one is a file of these that trame changed, one is a sample. py7zr tested files after a change.
- **woff2**: not broken by hand.
  - Whole: by the commands, 5 files; no test. Made by: fontTools for four; the collection (`ttc.woff2`) is one of these that trame changed, which no other program made. fontTools read files after a change.
- **safetensors**: not broken by hand.
  - Whole: by the commands, 3 files; no test. Made by: the library `safetensors` for two, a sample for the other. No other program read a file after a change.
- **hdf5**: not broken by hand. The last commit, which reads the elements of the datasets, has no break and no test either.
  - Not whole: 19 files come back the same, 16 of them with bytes left to `_rest` (`$N/h/all.txt`); a 20th, with a block of the user before the signature, is refused; no test. Made by: h5py, or test files of h5py, for all but one sample and `sb1.h5`; that one is a file of h5py that trame gave a superblock of version 1, and h5py read it. h5py read files after a change.
- **pdf**: not broken by hand: the description was not changed.
  - Not read whole: only its signature is.
