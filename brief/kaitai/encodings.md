# Encodings, terminators and padding

How a string is cut and decoded.

## Point 50. Terminators and padding (5.2, points 31 and 46)

As built, to
confirm. Kaitai's compiler was not read for this: the user guide,
the notes of release 0.11 and the suite are what is followed.
- **The order.** The first terminator is looked for among all the
  bytes of a field, and the value ends there, with it or without.
  The padding is taken off only when no terminator is found. The
  guide is silent; the suite decides (`bytes_pad_term_equal`);
- **The zero that ends a string in UTF-16 or UTF-32** is a whole
  code unit, two bytes or four, looked for at the multiples of that
  width from the start of the string. The notes of release 0.11 say
  so; the suite shows it for UTF-16LE alone, and has no string in
  UTF-32. Such a string can now be compared with a constant, in
  UTF-16;
- **A structure** read up to a terminator, or in counted bytes that
  a terminator or padding cuts, is read in the bytes of that value:
  they are its stream, `_io` and the places inside count from their
  start, and the structure need not fill them. The end of the value
  is found by looking ahead and kept, then the structure is read.
- Chosen where nothing public settles it, and only Kaitai's code
  would: `type: str` with `terminator: 0` ends at a wide zero as
  `strz` does; a terminator other than zero is one byte in any
  encoding; the encodings taken as wide are UTF-16LE, UTF-16BE,
  UTF-32LE and UTF-32BE, in any case of letters, and no other name;
  where a string of no stated size ends with its stream inside a
  code unit and that is no error, the bytes left are part of the
  value; a terminator that is kept and not consumed stays refused,
  for a structure as for bytes (read since, point 99); the field of a structure in counted
  bytes spans all of them, and up to a terminator spans the value.
- Raised: each type of a choice read in cut bytes keeps the end of
  its value on its own, so a choice of sixteen types or more with a
  terminator or padding is refused (`type/more than 16 values
  kept`; 32 since point 70). No description of the gallery or of
  the suite has one.

## Point 71. Text in more encodings (5.2, 5.9, points 26, 31 and 46)

As
built, to confirm (point 89 has gone further: the other encodings,
`UTF-16` with no order, constants written in several ways). The data gave text as text in ASCII, UTF-8,
UTF-16 in either order and ISO-8859-1; in any other encoding it
was an object with its bytes. The descriptions of the gallery and
of the suite name four more, counted by the worker: code page 437
(`IBM437` four times in the suite, `CP437` once in the gallery),
Shift_JIS (`SJIS`, four times in the suite), Windows-1251
(`CP1251`, once in the gallery) and Windows-1252 (once). In these
four:
- text is given as text. One module holds what a name means, the
  text that bytes are and the bytes of a text
  (`trame_core::encoding`), for the JSON, for the judge of the
  suite and for the lowering;
- a constant string is compared with a field (`valid`, `==`, a
  choice of types), where the lowering refused it by the name of
  the encoding.

Chosen by the worker where the user guide is silent: it says only
that a string has an encoding, and lists no name. To confirm:
- **the names**, matched whole and whatever their case: those
  above, and `WINDOWS-1251`, `CP1252` and `SHIFT_JIS`, which no
  description uses. `UTF-16` with no order stays bytes, nothing
  saying which order it is in; so do four names that the suite
  makes up to be unknown;
- **what a code page is**: the table Microsoft registered with
  Unicode (`CP437.TXT`, `CP1251.TXT`, `CP1252.TXT`, `CP932.TXT`).
  `SJIS` is code page 932 and not JIS X 0208 proper: 0x5C is a
  backslash;
- **a byte that the table leaves undefined is not text**, and the
  value is then given as bytes with its encoding, as any text
  that is not text in its own: 0x98 in Windows-1251, five bytes
  of Windows-1252, and in code page 932 the bytes 0x80, 0xA0 and
  0xFD to 0xFF and the pairs left to each user. The Encoding
  Standard, which browsers follow, decodes most of these;
- **the three pages of one byte are tables of trame's own**, 128
  numbers each, and **Shift_JIS is decoded by a crate**,
  `encoding_rs` 0.8.44, with a filter for what the table leaves
  undefined. Its licence is (Apache-2.0 OR MIT) AND BSD-3-Clause,
  and three crates come with it into the lock file. The other
  way is a table of 7 724 pairs written here. The two were not
  measured against one another;
- the decoders are a module of `trame-core` and not codecs behind
  the interface of point 47: no engine decodes text;
- **a constant is compared as bytes, so it is written only when
  one run of bytes and no other is that text.** Code page 932
  has 396 characters at two or three places of its table: a
  constant that holds one is refused (`encoding/cannot write a
  constant`), as is one that its code page does not have;
- ISO-8859-1 is still refused in a comparison: it was not asked;
- `min` and `max` against bounds in ASCII (point 58) are accepted
  on a string in one of the four: a byte from 0x80 on is, or
  starts, a character above ASCII, so bytes are ordered there as
  characters are.

**Checked**: every byte of the three pages and all 65 536 pairs
of code page 932 against the four tables, by a test that is
ignored unless the tables are given, since they are not in the
repository. Run by the worker and by the integrator: it passes.

**Measured**: of Kaitai's tests, 305 descriptions are lowered,
where 304 were, `valid_eq_str_encodings`. Of the suite, 286
specifications pass, where 283 did: `str_encodings`,
`str_encodings_default` and `valid_eq_str_encodings`; 1 299
asserts of 1 319 hold, where 1 291 did; 20 asserts in 7
specifications are not judged, where 28 in 9 were. The outputs
for the gallery and for the corpus are the same bytes. In the
data of two files of the corpus, a label in code page 437 is now
text (seen by the worker with `trame parse`).

Raised:
- Shift_JIS read as text does not give its bytes back for those
  396 characters. The JSON already drops padding and terminators;
  step 5, data that loses nothing, will meet it;
- one assert of `expr_str_encodings` is still not judged: the
  evaluator makes no text from a list of numbers, and decodes
  ASCII and UTF-8 only;
- the judge tells a string with no encoding as "text in null".

## Point 89. Every encoding that Kaitai knows (5.2, points 71 and 88)

As
built in `trame_core::encoding`, to confirm. The 35 encodings of the
list of its compiler are read, by all the names it gives them, with
UTF-16 and UTF-32 whose name says no order, Windows-31J, EUC-JP,
GB2312, GBK, GB18030 and KOI8-R, which a description hands to its
language as named. In all of them a string is given as text, compared
with a constant, ordered against ASCII (point 58), measured, cut and
read as a number (point 75), and ended by a terminator. This takes the
place of what points 26, 71, 75 and 78 say of the encodings that are not
known. Text by any other name is still given as its bytes, with the
name.

**A constant is looked for in every way it can be written.** Code page
932 and Big5 have characters at two places or three, and a text with no
order said may start with a mark: a plan tries each writing, 64 at most
(`lower::MAX_WRITINGS`), and refuses the constant by name beyond.

**The tables.** Those of one byte are trame's own, taken from Python
and checked against what Perl gives for every byte. Those of several
bytes are the tables of `encoding_rs`, which follow the Encoding
Standard, corrected where Python and Java both say otherwise; a test
compares a digest of every unit with that of Python, and of Java for
GB18030.

Chosen by the worker, who asked Python, Java, Ruby, Perl, the C library
of GNU and JavaScript where Kaitai leaves a name to the language, and
found that they do not agree. To confirm:
- **UTF-16 and UTF-32 with no order**: a mark at the start says it and
  is not part of the text; without one the high byte comes first, as
  in Java and Perl. Python takes the order of the machine, Ruby
  refuses. `strz` ends there with one zero byte, as the compiler of
  Kaitai has it;
- in `UTF-32LE` and `UTF-32BE` a mark is a character, as in Python and
  Perl; Java takes it off;
- **Shift_JIS stays code page 932** (point 71), as in JavaScript and
  Rust. Python, Java, Ruby and Perl read JIS X 0208 alone by that
  name: five marks are other characters there;
- GB2312 is that standard and no more, as in Python and Java;
- GB18030 is its edition of 2022, as in Java and the C library: 19
  units are other characters in Python and Ruby;
- in bytes that are not text, a character is as long as its first byte
  says, or one byte when the rest is missing.

**Refused by name**: two strings that are read, compared with each
other in an encoding that writes a character in two ways, or put in
order in UTF-16, UTF-32LE or an encoding of several bytes; strings in
two encodings; `min` and `max` against a bound that is not ASCII.

Differences from Kaitai that were found, to be taken away since the aim
is what Kaitai does (5.2): `type: str` with `terminator: 0` in UTF-16 is
ended by one zero byte there and by two here, as `strz` is;
`pad-right: 0` is not taken off a wide `strz` there; a constant that the
encoding cannot write is refused here. All three are taken away since
(points 99 and 100).
