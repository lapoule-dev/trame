# Layers and codecs

Bytes that are encoded in others, and the codecs that read them.

## 5.6 Layers

A layer is a node of the grammar that turns the bytes it covers into
something else, which is described in turn, and back again.

- Byte codecs (base64, hex, gzip, zlib, ...) give another byte view.
- Syntaxes (JSON, YAML) give a tree whose leaves are views.
- A layer can sit above or below any other node, as an overlay or an
  underlay: base64 in a JSON string, JSON inside gzip, a binary record inside
  base64.
- The engine finds layers and explores what they contain on its own, at any
  node and to any depth.

Like every construct, a layer serializes as well as it parses. Decoding
discards things: compression settings, non-canonical base64, the whitespace
and comments of a syntax. Each use of a layer therefore works at one of three
levels:

1. **Exact.** Encoding again with a few recorded parameters gives the
   original bytes: compression level and window, base64 alphabet, padding and
   line width.
2. **Lossless tree.** For a syntax, the tree keeps whitespace, comments and
   the raw text of scalars, so writing it back is exact by construction.
3. **Frozen.** No set of parameters gives the bytes back. The original bytes
   are kept and written back while the content is unchanged; changed content
   is encoded with default parameters. Confidence is capped.

What a layer has to keep is paid for in bits, so the judge prefers the first
level that works. Under a frozen layer, gate 4 compares the decoded content,
not the bytes.

**Where codecs come from.** Decision of the maintainer (2026-12-22): it
depends on the codec. Every codec stands behind one interface, and for each
the implementation is chosen by measure: trame's own when it is the faster,
a proven crate otherwise. Kaitai's `process: zlib` goes through the same
interface. A proven crate is the start; an implementation of trame replaces
it only with the measure that shows it faster, on real data, and the same
bytes out.

The interface is the crate `trame-codec`: a codec is a number, bytes go in,
a buffer of the caller comes out with a bound on what it may hold, and an
error is a kind and a place. The first measure kept a proven crate for each
codec (report of 2026-12-22 on the codecs; point 47). Both
engines call it to decode the bytes of Kaitai's `process` (point 57), and
those of layers the same way (point 127).

## Point 47. Codecs (5.6)

Decided (2026-12-22): one interface, trame's own
codec where it is measured faster, a proven crate otherwise. As
built in `trame-codec`, to confirm:
- the crates kept: `base64` (its engine with vector instructions)
  and `faster-hex` for the texts, `zlib-rs` for deflate, zlib and
  gzip, `lz4_flex` for the frames of LZ4, `ruzstd` for Zstandard.
  All are Rust alone, with no C to build; several hold `unsafe` of
  their own, and `trame-codec` itself forbids it. `base64-simd` and
  `hex-simd` were often measured faster still: they are not kept,
  their last release being of December 2022;
- base64 and hex written by trame are slower than the crates from
  256 bytes on, and as fast or faster on 16 and 57 bytes. They stay
  with the bench and with tests that they give the same bytes. To
  settle: whether texts that short are worth a second path, which
  the decision would call for; the measure was made on a busy
  machine, where a few nanoseconds are not a result;
- one call reads one stream: a member of gzip, a frame of LZ4 or of
  Zstandard. Bytes after its end are not an error: the count of
  bytes taken is given, and the caller reads on. A frame that says
  it is to be skipped is taken and gives nothing;
- base64 is decoded with its padding whole or absent, and with bits
  left over that are not zero; line breaks are carriage returns and
  line feeds, anywhere, and an encoder takes no other end of line,
  where the model allows any bytes;
- no data may come out longer than the bound the caller gives: more
  is an error found before room is made for it;
- two holes of the crates are closed in `trame-codec`: the checksum
  of Zstandard is compared, and a frame of LZ4 cut between two
  blocks is truncated.

What the exact level of the round trip (5.6) can and cannot have.
Base64 and hex are written again the same by any encoder once the
settings are known. Deflate is written again the same only by the
encoder that wrote it: `zlib-rs` gave the bytes of zlib 1.3 at
levels 1 to 9 with the strategies 2 and 3 and at level 0, and those
of zlib-ng 2.3 at levels 2 to 4 and 7 to 9, on the inputs tried;
with the default strategy of zlib it does not. LZ4 and Zstandard
are written again only as this version of their crate writes them,
and take no setting: the model allows them an effort and a window,
which their encoders refuse by name. So most compressed layers of
real files will be frozen, until an encoder that writes as zlib
does is there. Missing in the model: a line end after the last
line, which the `base64` command writes, and the name and the date
of a gzip header.

## Point 69. Rules of the codecs that tests now hold (point 47)

The
mutation run over `trame-codec` left 18 breaks: 13 that no test
caught and 5 that ran out of time. Made again by hand: ten of the
13 fail a new test; three change nothing that can be seen, each
with the reason and a probe that never fired; the 5 out of time
are hangs, loops that never end and take no memory, each run for
1 800 s, and two new tests with a limit of 20 s of their own fail
under them. They still show as out of time in a mutation run: the
tests that hang first have no limit of their own.

The three that cannot be seen:
- `all << 8 | byte` with `^`: the low eight bits are zero after the
  shift, so both give the same number;
- the guard on the kind of an error of LZ4 made always true: with
  the reader the crate uses, every such error is of that kind (the
  guard does nothing; whether it goes is not decided);
- `digits % 4 + pads > 4` with `*`: for the counts that reach it,
  the sum and the product pass 4 together.

Readings that follow from what was built and are now stated by a
test, to confirm:
- a refusal of a setting is written `this encoder has no setting
  <setting>` or `this encoder does not take this value of
  <setting>`;
- a frame of Zstandard whose dictionary field is 0 is read as one
  with no dictionary (RFC 8878, section 5);
- the decoder of Zstandard keeps a window of the smallest power of
  two that holds the bound on what comes out, 128 KiB at least,
  whatever window the frame states: a bomb is stopped at the first
  block that neither takes. Where it is stopped follows from how
  the crate used keeps its window, and would move with it;
- the bytes deflate writes at effort 6 for one file of the tests
  are held by their length and a hash, at two settings of memory;
- a stream of deflate that holds hundreds of times its size is
  read in few turns, each with twice the room of the one before:
  what is tested is the room of each turn, and not a time.

Found on the way, and not changed:
- **at efforts 5 and 6 the bytes the encoder of deflate writes
  follow the room it makes**: for one file of the tests, 5 818
  bytes where one call with room for all writes 5 817. The
  encoder used keeps a match it has seen in a variable that is
  lost when a block finds no room. The documentation of the
  setting claims the bytes of zlib-ng at efforts 2 to 4 and 7 to 9
  only, so nothing stated is broken; whether room is made for all
  at these efforts is not decided;
- at effort 0 with gzip, the room made first counts the wrapper of
  zlib and may not hold everything: no difference was seen on 114
  calls, a third of them gzip.

## Point 127. Layers, unexplained bytes and joined streams, read (5.6, step 4 of 11.1, points 40 and 57)

Both engines read a field that has layers, to any depth: each layer is
undone by `trame-codec` into a stream, the outer one first, and what
the field is reads the last. A layer covers all the bytes of its field;
several members of gzip, frames of LZ4 or of Zstandard that follow one
another are one stream (`decode_all`). What comes out is bounded as the
bytes of a `process` are. Blocks of LZ4 and of Snappy are codecs too.

- **A codec chosen by a value.** A layer may say its codec by a value
  of the file, as `switch-on` chooses a type, with "no layer" as a case.
  It is in the model, stored, hashed and checked.
- **Bytes that nothing explains.** An opaque region is read as bytes by
  both engines, shown as bytes in the data, and told on standard error:
  one line for a file, one for each region with `--each`.
- **A stream of several fields.** An instance may join the bytes that
  each element of a list of its structure holds, and read them as one
  stream: the compressed data of a PNG, cut over several chunks.
- **In a description**, by keys that start with `-`, which a compiler
  of Kaitai passes over: `-layers: [gzip]`,
  `-layers: [{codec: base64, padding: false}]`,
  `-layers: [{switch-on: codec, cases: {0: none, 1: snappy}}]`,
  `-opaque: true`, `-join: {of, each, if}` or `-join: parts`.

Shown by tests on bytes that the tests make or that the repository
holds: a PNG read down to its pixels through chunks that are joined,
base64 over gzip over a structure, blocks of Avro whose codec is a
value of the metadata, pages under none, Snappy, gzip or Zstandard in
one file, and the structures of `model::known`, by every engine and
written back to the last byte. The gate of step 4 holds for reading.

**Not done.** A value under a layer, or among bytes that are joined, is
not written: changing one is refused, and a file is written back only
with the bytes that it had. The three levels of 5.6 are in the model
and in no engine. JSON and YAML as layers are read, and not written yet
(below). What the reading keeps for writing is
the decoded bytes of each stream and the addresses of the encoded
ones; it does not keep where members or frames were cut, which codec a
value chose, or which element gave which byte of a joined stream.

Refused by name in the lowering: a layer over bits, a layer on a field
with no size, a join outside an instance, a join by an instance with
no position or that names a stream, a join of what is no list of the
same structure, of a list of as many as there are, or by more than the
element.

Readings of the worker, to confirm:

1. bytes left after the stream of a layer make the file no match, with
   the reason and the place, unless they are further members or frames;
2. a `process` on the same field is undone before its layers; size,
   terminator and padding are those of the bytes in the file;
3. the settings of a layer are for writing and do not change what is
   read; a codec written as a bare name is at the level frozen, one
   with settings at the level exact;
4. a codec chosen by a value with no case for it, and no `_`, is no
   match;
5. a key one letter away from one of ours is refused, and so is one of
   ours where it is not read;
6. an instance whose layers do not decode is left out and told, as any
   instance is;
7. a region of no byte is not told;
8. a join goes on an instance only, with no `io`; its `pos` is among
   the joined bytes, 0 when it is not given; `each` and `if` name only
   the element (`_`); an element without these bytes leaves the
   instance out, unless `if` says that it has none.

**JSON and YAML as layers, read** (2026-12-27). A layer that is a syntax
is the last of its field: `-layers: [gzip, json]`. The text is read by the
structure that the model holds for the syntax, as any structure is, by
every engine; nothing in the engines names a syntax. In the type of such
a field `_io` is the tree: `_io["key"]` and `_io[2]` lead to a member and
to an element, to any depth, `.size` counts, `.has("key")` asks,
`.as<s8>` and `.as<str>` take the value of a leaf. A leaf that is a text
may have layers of its own (base64 in JSON, then a structure), and a type
that says nothing gives the data of the text read alone. The
documentation of `trame_core::lower::trees` has the whole list, with what
is refused by name.

Shown by tests on every engine: documents that other programs made, texts
cut and spoilt, keys that a field of the file gives, layers above and
below, and the texts of the corpus. A file that holds a field under a
syntax is not written: the three ways of writing refuse it by the name of
the field.

Readings of the worker, to confirm:

1. a file that holds a field under a syntax is refused for writing even
   where what changes is another field;
2. a whole number is a sign and digits (RFC 8259, section 6; YAML 1.2.2,
   section 10.3.2): `-0` is one, `1.0` and `1e3` are not; a number past
   what `f4` holds has no value, one too small for it is rounded;
3. of several members of one key the path finds the first, and `size`
   counts the keys; the data still gives every member;
4. a key that has no value (half of a character) is another key than the
   one asked for, and hides nothing;
5. a syntax is kept as its tree whether it is said `json` or
   `{codec: json}`, unlike the codecs of bytes (reading 3 above);
6. `_io` of a structure of which nothing says the type is refused in a
   library that has a syntax, since it may be a tree.

The stored form of the model keeps its version line: what was added to
it (a codec that is chosen, a join) changes the writing of no model
that was stored before. The stored lowering is version 5 and the code
of compiled units 21. To confirm: that a writing which only adds takes
no new line.

One break that no test sees: the count of a joined list set back to
zero before its first element. No description was found that reads a
list twice in one rule.
