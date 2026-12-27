# The model

What the typed model keeps, its hash, its stored form, its enrichments, what each type depends on.

## Point 21. What the model keeps (5.2)

Reading to confirm: the model keeps
structure only. Documentation, the descriptive entries of `meta` and
`to-string` are dropped on import, so an export will not give them
back. Names of types and enums are kept as written and are resolved
when a structure is turned into a plan. The 194 descriptions of the
gallery are imported (report of 2026-12-22 on the import).

## Point 32. The content hash of a type (5.3)

As built, to confirm. The hash
covers what a type reads and every name the data or an expression can
use: its parameters, its sequence and its instances, in order, with
the names of fields, instances, parameters and enum labels. It does
not cover the name of the type, the names of types and enums (a
reference is written as what it refers to), the types and enums that
nothing refers to, the imports, or the file a type stands in. So two
types that differ only by their names, or by where they are declared,
are one node. What a type inherits (byte order, bit order, encoding)
is written where it is used; a byte order chosen by a value is
written with how many types outwards it is chosen, and also for the
type that declares it, whatever that type reads. Types that refer to
each other are hashed by the shape of their cycle: each one is
written with the others numbered in the order it reaches them. An
enum is its values sorted, unless a label names two of them, and
then its order is kept. In `sizeof<>` and `.as<>` a name of a number,
of bits or of a built-in kind is that, whatever types there are. A
name that names nothing is written as it is. The first line of the
writing is its version: changing the writing changes every hash, and
what was cached starts again from nothing. This hash is not the key
of a unit (point 19), which says how a rule is compiled.

## Point 34. The stored form of the model (11.1)

As built, to confirm. A
library is stored whole, in the order of the model, with what the hash
leaves out: after a version line, one byte says what comes, counts and
lengths are 8 bytes, the values of an enum 16, little endian. A
library has one writing, and only that writing is read. An expression
is stored as the text of its storage form, which has a reader of its
own: that text writes one pair of parentheses for each operation, more
than the parser of expressions goes through, so a long sum that was
read once could not be read again. The form now puts a negative number
in parentheses when something is applied to it. A float is kept to the
bit by its text; one that is not finite has no text, and neither the
parser nor the importer gives one. Writing never fails: a model built
by hand that could not be read back (types nested more than 64 deep,
arrays of arrays more than 32, a switch as a case of a switch, an
expression that reads as another tree) is written to bytes that are
refused, never read as something else. The bytes read are not
trusted: no room is made from a length they give. The gate of step 1
holds on the gallery (report of 2026-12-22 on the model stored); a
list of what each node depends on was still to give: it is point 39.
The enrichments of 5.2 have changed the writing, and its version line
with it: point 40.

## Point 39. What a type depends on (5.3, step 1 of 11.1)

As built, to
confirm. For each type: every type and enum it names, resolved, with
what makes the reference; the names that name nothing; what it takes
from outside itself; the cycle it is in, if any; all it reaches.
Readings: a type with parameters is not read alone; `_root` in the
first type of a description is its own and does not count, `_parent`
there does; `x._root` counts as `_root`, `x._parent` does not count
as `_parent`; what is inherited counts only where it is used (a
number of more than one byte with no order of its own, bits, a
string with no encoding); a reference made by a byte order chosen by
value belongs to the type that declares the choice. With the 194
descriptions of the gallery stored, hashed alike once read back
(point 34), and no name left that names nothing, the gate of step 1
holds and its three parts are there. With the enrichments (point 40),
the settings of a layer and the expressions of a relation are read
like any other; a composite is a reference to the description that
has its hash, and one whose hash no description has is listed with
the names that name nothing.

## Point 40. The enrichments in the model (5.2, step 3 of 11.1)

As built, to
confirm. Each enrichment of 5.2 is a node of the model, stored and
hashed. The stored form took the version line `trame model 2`, and
version 1 was refused by name; it is `trame model 3` since
composites take types (point 45). A structure that uses no enrichment
has the hash it had. The lowering refuses each by a name of its own
(`enrich/relation`, `enrich/checksum`, `enrich/opaque`,
`enrich/text`, `enrich/layer`, `enrich/composite`): nothing of them
was read then, which is step 4. Text and composites are read since
(point 53), relations and checksums since (point 120), layers and
opaque regions since (point 127). Readings:
- **Relations and checksums.** A relation stands on the field whose
  value follows from the structure. It says what is measured (the
  length of a region, the count of a repeated field, the offset of a
  field, a checksum over a region) and gives the value as an
  ordinary expression, where `_[i]` is the i-th thing measured. A
  checksum is one more thing measured, so its complement or its low
  bits are said by that expression. Rounding up to a multiple is
  written with the operations expressions have. A region goes from
  the start of one field to the end of another and holds no
  position. A field is named by an expression (`_parent.data`,
  `entries[_index]`). An offset is counted from the start of the
  stream the field stands in, as `pos` is. A checksum over a region
  that holds the checksum itself (IPv4, tar) could not be said then; it
  can since point 120.
- **Opaque.** A kind of content of its own, not a field that holds
  bytes; how far it goes is said by the extent of its field.
- **Text.** Four nodes and one repetition are added to what a type
  says: the longest run of a class of bytes, the first alternative
  that reads, reading ahead without moving, reading nothing where
  something fails, and as many as read with a minimum. What comes
  one after the other stays a type, and what nests goes through a
  type that refers to itself. An alternative whose `if` does not
  hold is passed over. What is read ahead can be used and is no
  part of the data. In one field text holds text 32 deep at most:
  the store refuses more; the hash and the list of dependencies
  take any depth, and do not recurse as deep.
- **Layers.** A list on the field, the outer one first, undone
  after Kaitai's `process`, which stays what it is: `process: zlib`
  and a zlib layer hash differently. A layer is a codec and its
  level of round trip: exact with its settings, lossless tree, or
  frozen. A setting has a value the structure states, or is
  recorded with each file. The alphabet of base64 belongs to the
  codec, since decoding needs it; padding and line width are
  settings. Under JSON or YAML, `_io` is the tree and `_io["key"]`
  a leaf with its escapes undone. JSON and YAML as layers name the
  syntax, and do not point to the text structures written in the
  model.
- **Composites.** A composite is a description of the library, used
  by its content hash: a use hashes as a use of the same type
  written in place does. Only the first type of a description is a
  composite, and it takes nothing from around a use but its
  arguments. Changing a composite changes its hash, so its uses
  must follow.
- **Evidence.** Support, cost in 1/65 536 of a bit, trials, and a
  confidence in ten-thousandths, absent before it is calibrated. It
  stands on a type, a field, a computed instance, a relation and a
  layer; parameters, enums and what a relation measures carry none.
  It is stored and no hash covers it. The lowering does not refuse
  it, where the plan of the step said each enrichment is refused:
  the plan is the same with or without it.

Known structures are written in the model beside the plans written
by hand (`model::known`). JSON, YAML and lines are read, by a small
reader kept in the tests, to the same fields at the same places as
those plans read them, or not at all where they do not: on the
samples, on each of their prefixes, and with each byte replaced by a
few others. A PNG with its lengths, its checksums and its compressed
data, base64 inside JSON, a composite used twice and a file known in
part are written, stored and hashed; they have not been run on
bytes. Not there, and needed by step 4: a check that a relation, a
region or a setting makes sense (the fields exist and come in order,
the setting suits the codec), which is point 43; a way to say that a structure of
unnamed pieces is one string, as a key of JSON is; a stream made of
several fields, for compressed data cut over several chunks. For
step 5: a place for the settings and the frozen bytes recorded with
each file, and an order in which relations that depend on each other
are worked out. The model takes its classes of bytes from the plans
(`plan::ByteSet`), which may belong to neither. The gate of step 3
holds (report of 2026-12-22 on the enrichments).

## Point 55. Rules of the model and of the explanation that tests now hold (points 40 and 41)

The mutation runs over the enrichments of
the model and over what says why a file does not match left 17
breaks that no test caught or that ran out of time. Made again by
hand where the code now stands: 14 fail a new test, 1 fails tests
written since, and 2 change nothing that can be seen, each with the
reason and what was tried. No fault was found. What the new tests
state, and was written nowhere but in the code, to confirm:
- several reads by position that fail at one place are told in the
  order they were met, 8 at most (`TRIES`), and the same failure
  from several of them is told once;
- a class of bytes is told by the bytes it holds when it holds half
  of them or fewer (128), and by those it leaves out past that;
- a place that ends past the file is said by where it ends when it
  starts at the first byte or holds no byte;
- text nested past its bound (32) is written in the hash where the
  bound is met and after the type that holds it beyond; the store
  refuses it by naming the first text that is one too deep. The
  tests look at where the writing puts it, and pin no hash: an exact
  hash of such a type would hold it from outside, and none is
  frozen.

A break of the walk that finds the way to a field
(`Parsed::path`) never gives a wrong answer: it does not end. A new
test bounds the walk over four real files at 30 seconds; a unit
test of `path` has no bound, so a mutation run still counts the two
breaks as hangs.

## Point 120. Relations: said, checked and followed (step 4 of 11.1)

As built, to confirm. The stored form is `trame model 5`.

**Said.** A description says what a field is worth with the key `-relation`,
which Kaitai's own tools pass over as they do all that start with `-`: `{len:
body}`, `{count: entries}`, `{offset: body}`, `{checksum: crc32, first: type,
last: body}`. What is new since point 40:

- what a checksum takes in the place of its own field, when the region holds
  it (`self: 0`, or `self: skipped`);
- what a region decodes to may be what is measured (`decoded: deflate`), as in
  gzip and ZIP;
- `if` says of which structures the relation is stated, and `base` that the
  field is a text of digits, as in tar;
- 28 checksums: CRCs of 16 and 32 bits, Adler-32, sums and exclusive ors of
  bytes and of words, the sum of the Internet, MD5, SHA-1, SHA-2. The
  algorithms are those of proven crates (`zlib-rs`, `crc`, RustCrypto), behind
  `trame_codec::sums`;
- `checksum: unknown` for a field that is known to be one that nothing here
  works out.

**Known.** No description of Kaitai's gallery says that a field is a checksum.
`formats/relations.tsv` does, one line for each field, with the page that
states it: they are given to a format that is asked for by its name
(`--format`), and to the corpus commands. A description that is given by its
path has only what it says itself. `trame corpus relations` holds each line to the
files of the corpus.

**Checked.** A relation changes nothing of how a file is read: whether it
holds is looked at once the file is, by `trame check`, which tells each that
does not (`does not hold: ...`) and keeps the exit code of a file that is what
its description says. Every byte that a checksum goes over is a step of the
bound on work, so a file made to have many over all of it is given up on.

**Followed.** [Writing](../engine/writing.md) works them out again.

Not there yet: ICMP, TCP and UDP (their checksum goes over a header that is
not in the file), LVM2, the profile identifier of ICC, Android's sparse
images, xar, RPM, LZH, the header checksum of gzip, RAR 5, the data
descriptors of ZIP, and the end header of 7z. These are fields as the others,
and a file that is written may have them wrong.
