# Faults of Kaitai found while reading its descriptions

Date: 2026-12-24. Brief, section 11.4: they are sent to Kaitai once trame is
finished. This list keeps them until then, with what it takes to see each
again.

They come from three comparisons: the descriptions of the gallery on the
files of the corpus
([`2026-12-22-corpus-read.md`](2026-12-22-corpus-read.md)), the values of
trame next to those of the parsers that Kaitai generates, and the constructs
of `crates/trame-cli/tests/constructs.rs` given to Kaitai's compiler.

## How each was checked

- **Compiler**: the package `kaitai-struct-compiler` of npm,
  0.12.0-SNAPSHOT20261126.191537.469a5bc. Its code was read at 469a5bc, not
  copied.
- **Runtime**: Python, `kaitai_struct_python_runtime` at 54076c9.
- **Gallery**: `kaitai_struct_formats` at 8654656.
- **Files**: those of `corpus/manifest.tsv`, named here by their name and the
  start of their hash.
- A fault of a description was seen on the file with the parser generated
  for Python, then the change was made on a copy outside this repository
  and the file read again.
- What is known upstream was looked for on the pages of GitHub on
  2026-12-24. It has to be looked for again before anything is sent.

Only Python was run. What is said of another language comes from reading.

## Not found upstream

### Compiler

1. **A choice on a condition is not taken (Python).** The case is written
   after `_on ==` without parentheses, and Python reads two comparisons in a
   row as a chain. The field is not read and nothing says so.

   ```yaml
   meta: {id: t}
   seq:
     - {id: n, type: u1}
     - id: z
       type:
         switch-on: n > 1
         cases:
           n == 2: u1
           n == 3: u2be
   ```

   On `02 07`, `z` should be 7 and is not there: the code generated is
   `if _on == self.n == 2:`. Change: parentheses around the case where it is
   written, in `switchIfCaseFirstStart` and `switchIfCaseStart` of
   `PythonCompiler.scala`.

2. **`to_b` and `index_of` are refused for every language.** Python and Java
   have both. The step that validates expressions has neither
   (`ExpressionValidator.scala`), so it stops on "an implementation is
   missing", which the user sees as "Boxed Exception".

   ```yaml
   meta: {id: t}
   seq:
     - {id: a, size: 3}
   instances:
     s: {value: a.index_of(2)}
   ```

   Change: the two methods in the validator, which validate their
   arguments, and a clear refusal for the languages that have neither.

3. **A type and an enum of one name (Python).** Both become a class of that
   name in the same class, and the second replaces the first: a number is
   then given to the type as if it were a stream.

   ```yaml
   meta: {id: t}
   seq:
     - {id: a, type: flags}
   types:
     flags: {seq: [{id: v, type: u1, enum: flags}]}
   enums:
     flags: {1: one, 2: two}
   ```

   Any byte gives `AttributeError: 'int' object has no attribute 'read_u1'`.
   In the gallery, `openpgp_message` has it (`key_flags`):
   `rpm.org-rsa-2048-test.pgp` (6762da86) is not read. Change: a refusal by
   the compiler, and another name in the gallery.

4. **A list cut short is given as if it were whole (Python).** The list of a
   repeated instance is kept before it is filled. When an element cannot be
   read, the first access fails and the second gives the elements read until
   then.

   ```yaml
   meta: {id: t}
   seq:
     - {id: n, type: u1}
   instances:
     list: {pos: 1, type: u2be, repeat: expr, repeat-expr: n}
   ```

   On `03 00 01 00 02`, `list` fails with an end of stream, then is
   `[1, 2]`. Not looked for upstream.

5. **The size of a type with bits is short.** `sizeof` of a type made of
   `b4`, `u1`, `b4` is 2, and reading it takes 3 bytes: bits are aligned
   before the `u1` and after the last `b4`. Not looked for upstream.

### Descriptions of the gallery

6. **`media/id3v2_4`**: `padding` asks for `_root.tag.header`, and `tag` is
   not set while it is being read. The three files of the corpus fail:
   `test.mp3` (e87f6d2a), `header-zeros-frames.mp3` (40a535fc),
   `headerfooter.mp3` (00e08508). The size also leaves out the ten bytes of
   the header, which the size of a tag does not count. With
   `_parent.header.size.value + 10 - _io.pos`, the three are read.

7. **`archive/lzh`**: at level 1, the header is two bytes longer than what
   is read. `lh5.lzh` (9b9f001a) and `subdir.lzh` (fba1f629) fail;
   `lh0.lzh` (83997e3d) is read without an error, two bytes off, as four
   records where there are two. With a `u2` read there at level 1, the three
   are read, and `lh0.lzh` has its two records.

8. **`executable/mach_o`**: `team_id` has no condition. Without a team, its
   offset is 0 and its position -8: asking for it on `a_dynamic` (a61b064e)
   fails with "cannot seek to invalid position -8". With
   `if: version >= 0x20200 and team_id_offset != 0`, the signature is read.

## Known upstream, no change proposed there

| What | Upstream | Here |
|---|---|---|
| `media/avi`: the byte of padding after a chunk of odd size is not read | In [#768](https://github.com/kaitai-io/kaitai_struct_formats/issues/768), closed: asked to be reported alone, not found since | `mp3.avi` (e19d43a8) fails. With a field of `block_size % 2` bytes after the data, unless at the end, it is read whole, and so are the two others |
| `font/pcf_font`: tables in big-endian order are read in the other order | [#534](https://github.com/kaitai-io/kaitai_struct_formats/issues/534), open since 2021 | The three files; no change tried |
| `_sizeof` of a repeated field stops the compiler | [kaitai_struct #721](https://github.com/kaitai-io/kaitai_struct/issues/721), open since 2020 | Still so |

## Known upstream, a change waits there

| What | Upstream | Here |
|---|---|---|
| `archive/zip`: the extended timestamp of the central directory holds one time where its flags announce more | [PR #675](https://github.com/kaitai-io/kaitai_struct_formats/pull/675) | `test.zip` (1334c1d1) fails, and is read whole once the end of the field is looked at |
| `image/nitf`: the rate of compression is read where there is none (`NC`, `NM`) | [#728](https://github.com/kaitai-io/kaitai_struct_formats/issues/728), [PR #729](https://github.com/kaitai-io/kaitai_struct_formats/pull/729) | `rgb.ntf` (d350f2a7) fails, and is read with a condition |
| `archive/rar`: a file of RAR 5 is read without end | [#773](https://github.com/kaitai-io/kaitai_struct_formats/issues/773), [PR #791](https://github.com/kaitai-io/kaitai_struct_formats/pull/791) | `rar5.rar` (a0a070d0), 65 bytes, takes a gibibyte and more |

What helps there is a file and a result added to the change that waits, not
another change.

## Seen on the corpus, not checked again

The causes are in [`2026-12-22-corpus-read.md`](2026-12-22-corpus-read.md):
the NES 2.0 header, NITF files that begin with `NSIF`, `as_dir` of `cramfs`
on ordinary files, the empty slots of `s3m`, the end mark of `dbf`, the
running status of MIDI files, the kinds of `dicom` after the first group, the
palette of `pcx`, the extension of `tga` at offset 0, version 2 of ICC
profiles, RAR 1.4. Several are parts of a format that a description does not
cover, more than faults.
