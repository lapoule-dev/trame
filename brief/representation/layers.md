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
engines call it to decode the bytes of Kaitai's `process` (point 57); layers, which are step 4 of 11.1, are to be decoded the same
way.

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
  read in less than four times the time of one turn. This one is
  held by the clock alone, the shortest of 25 calls of each: the
  break it catches changes no result, only the time.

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
