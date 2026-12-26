# Text

YAML, JSON, C source: their syntaxes and the data they write.

## 5.5 Text

Text is in scope. Any file must be inferable, text included: YAML, JSON, C
source, a Kaitai description itself. The structure language therefore
describes delimited, nested and line-oriented text as well as binary layouts.

## Point 5. Text and layers (5.5, 5.6)

For a JSON or YAML file, inference means
recognising the layer and then finding the structure of its tree. trame
does not rediscover the syntax of JSON from bytes.

## Point 53. Text and composites, read (step 4 of 11.1, points 40 and 45)

As
built, to confirm. The lowering writes text (a run of a class of
bytes, a choice, what is read ahead or must not be there, as many of
a field as read) and composites, type parameters included, with the
operations a plan had: no engine changes.

**Half of the gate of step 4 holds.** JSON, YAML and lines lowered
from `model::known` match the same inputs as the plans written by
hand, stop at the same byte and find the fields of those plans at
the same places: on the inputs of the tests of the plans, on files
written for it and on texts made from a seed, each as it is, cut at
every byte, and with each byte taken out or replaced by a few
others. `cargo test -p trame-core --test models lower_text::` (seeds 1, 2 and
3; 300, 100 and 300 texts): for JSON 22 895 inputs match and 65 682
do not, for YAML 35 078 and 31 179, for lines 20 234 and 8 707. JSON
written with a composite for what an object and an array hold reads
the same (`--test models lower_composites::`). Both engines give the same
answer, the same fields and the same data (`cargo test -p trame-jit
--test lowered_text`, seeds 11, 12 and 13). No difference was found,
so no fault of either set of structures. The other half of the gate,
a PNG with its checksums and its compressed data, waits for
relations, checksums and layers.

Readings of text:
- a round of "as many as read" that reads and does not move forward
  ends the rounds and is not counted, neither toward the least nor
  as an element. Where the check of the model knows that a
  repetition never moves, the description is refused by name;
- what fails leaves the position and the fields as they were, and
  not the numbers kept: so no expression names what an alternative
  holds;
- `_parent`, in a type that a text reads, is the type that holds the
  text, when no other type reads it; with two readers an element of
  the parent's array is refused. Before this a type read once by
  name and once from a text took the first for its parent, and read
  the other's array in silence;
- refused by name: a run whose most is under its least, a count of
  more than 32 bits, an alternative that is repeated, text in bytes
  that are counted or ended, text nested more than 32 deep, `valid`
  on text or on an alternative, text compared with a constant.

**The data of text**, which touches what `trame parse` prints (5.9).
What shows is what has a name. A type is text when its sequence
reads nothing but text, fixed bytes and types that are text. In such
a type a piece without a name is no field, and what it holds that
has a name is a member of the structure around it; a choice is an
object with one member, the alternative read; as many as read is an
array; a field in which nothing has a name is one string, the bytes
it read. Three things followed, that point 102
settles for JSON and YAML, and for names that come several times:
- a name can come several times in one object, in the order of the
  file: YAML `a: 1` then `b: 2` gives `{"map":{"key":"a","value":"1",
  "key":"b",...}}`, since `model::known` names `key` and `value`
  under pieces without a name. RFC 8259 allows it and many readers
  keep the last. Either the structures of `known` name the pair, or
  the rule makes an array of a repeated piece that holds names;
- an empty array of JSON shows as `{"array":{"items":"]"}}`: the
  field holds no name there, so it is the text it read;
- a type that is text, and whose only name is an instance that the
  file is without, shows `{}`.

Readings of composites:
- every use is found before the first rule is written: a composite
  and the list of what it is given. Its types are written again as
  types of their own, named after both (`list_after_count<u4be>`,
  `tag_length_value<records::point>`). The same composite given the
  same things is one use, and its rules are called again;
- what is given is settled where the use is written: a number with
  the byte order of the type that writes the use, a type by what its
  name means there with arguments that are constants, another
  composite as the use it is, a type parameter as what the use
  around was given;
- a composite takes nothing else from around it: `_parent` is
  refused in its first type, `_root` is its own, and it starts at a
  whole byte. In a type that is given, `_parent` is the use that
  reads it;
- bounds, each an error by name and not a crash: composites given to
  one another 32 deep in a field, 1 024 uses in a library;
- not done, refused by name: a value of what a composite holds, its
  size, an element of an array of them, a type parameter that is a
  number as a value. `known::lists()`, `records()` and `names()` are
  now refused for their relations only.

Cost, measured by the worker with a program that is not in the
repository: compiled, the plans from the model take 1.2 to 3 times
as long as those by hand on the same files, most on YAML and on
compact JSON. One rule and one call for each type of the model, and
nearly three times the fields. `trame corpus read` reads the three text
types with the structures of `model::known` since point 63.

## Point 102. JSON and YAML as the data they write (5.9, points 40 and 53)

The decision is the maintainer's; how it is done is to confirm. A
piece of a text may say what it is worth (`Meaning`): a constant, a
number in a base, a text some pieces of which stand for something
else, a character by its number, a list, a map. A structure that
holds one value without a name is that value, so a file of JSON is
its tree. A name that may come several times in a text is an array
where the first one stands, and is absent when there is none. The
stored form of the model is at version 4.

**Held against others**: JSON against `serde_json`, tree by tree and
to the bit, on the examples of the RFC, on texts made from a seed and
on what cuts and alters them; YAML against `saphyr`, in the same way.

Chosen by the worker, to confirm:
- a whole number that 64 bits do not hold is the nearest float, and
  `-0` is the float that keeps its sign;
- what JSON has no value for has no data: `1e999`, half a character
  of UTF-16, bytes that are not UTF-8. The library says where and
  why; a check alone still answers that the file matches;
- a key that comes twice is there twice, in both syntaxes;
- the scalars of YAML are those of its core schema, its keys too;
- a type read by a function is a value of the text that holds it,
  with a name or without.

**Not read, of YAML**: the flow style (`[a, b]`, `{a: 1}`), anchors
and aliases, tags, block scalars (`|`, `>`), a scalar on several
lines, several documents in a file. Such a file is not one that the
structure of the model matches.

**Refused, by name**: a meaning on a piece that may be missing, in a
type that is not text, or in another encoding than ASCII and UTF-8.

The two syntaxes are structures of the model (`model::known`), read
through the library: a `.ksy` has no way to say what a text is worth,
and `trame parse` takes a `.ksy` only.

A pass writes the small rules of a text where they are read, and
makes a choice whose alternatives start with different bytes a switch
on the next one: the same files are read and the same fields found,
and JSON nests 168 deep before it is an error, where it did 113.
