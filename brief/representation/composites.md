# Composites

Nodes built of others, and the types that they take.

## 5.7 Composite nodes

Above the base grammar, composite nodes can be built: named structures made
of base nodes and of other composites, such as a length-prefixed string, a
tag-length-value run or a chunk with its checksum. They are tried on real
data like any other hypothesis.

A composite has parameters. They are values, and types: a
tag-length-value of T, a list of T after its count. Decision of the
maintainer (2026-12-22): types as parameters enter the model before the
engines read composites (step 4 of 11.1), so that the stored form changes
once.

**Reuse.** A sub-structure, a layer or a composite is a named piece of a
structure, identified by its content hash. Search and genetics can reuse it:
refer to it again elsewhere in the same individual, or carry it from one
individual, or from the library, into another (section 8.3). A reuse is a
move: it is verified before it is proposed (8.0). What is used several times
is paid once (6.2).

## Point 6. Composites (5.7)

Reuse by search requires a composite to be data.
So a composite is written in the structure language itself, with
parameters, not in Rust, and adding one needs no change to the engine.
Composites form a library that engines and search draw from. A layer is
either built in, when the grammar cannot express it (gzip), or a
composite.

## Point 45. Composites that take types (5.7)

Decided (2026-12-22): types as
parameters, in the model before the engines read composites. As
built, to confirm. A composite, the first type of its description,
declares type parameters by name beside its values; a field of it or
of a type nested in it holds one (`What::TypeParam`); a use gives one
thing for each, in order. The stored form is `trame model 3`, and
versions 1 and 2 are refused by name. A structure without type
parameters has the hash and the bytes it had, the version line
aside: the 2 155 types of the gallery keep their hashes. Readings:
- what may be given is what reads by itself: a type by its name with
  its arguments, a composite by its hash, a number, or a type
  parameter of the composite the use stands in, passed on. Bytes, a
  string, an opaque region, a constant, bits, a switch and text may
  not: a field says how far they go or what they are. Each can be
  given as a type with one field. The model holds anything there,
  and `model::check` refuses the rest;
- a body names its parameter, and a type of the same name is another
  thing: neither is taken for the other. The hash covers how many
  type parameters a composite has and the place of each use among
  them, not their names, as for the names of types (point 32);
- what is given is written in the hash as a field would hold it: a
  type counts by its content, under whatever name. Names, byte order
  and expressions in it are those of the type that writes the use. A
  type given may not go past itself by `_parent`: its parent is then
  the composite;
- a composite with type parameters is not used by its name, even by
  itself: recursion goes through a type nested in it, which sees the
  same parameters. A type may hold itself through a composite it is
  given to (a node that holds a list of nodes): an ordinary cycle. A
  composite cannot be given its own hash, which would change it;
- an extent, a layer or a `process` on a field that holds a type
  parameter gives the bytes it is read in, a number included;
- inside a body nothing is known of a type parameter: a relation on
  such a field is not over a whole number, and a name is not
  followed through it. The body is not judged again at each use;
- composites given types nest to 32 in one field
  (`MAX_TYPE_ARG_DEPTH`): beyond it the store refuses, the check
  says so, and the hash still covers everything, without recursion.

Left out: a repetition to the end of the stream of a type parameter
that is given what never moves forward is not seen; `sizeof<T>`,
`.as<T>` and a value parameter of type T cannot be said. The trap of
`Library::define` (point 43) is still there. No engine read a
composite then; the lowering writes them as plans since (point 53).

## Point 60. The bound on what is given to a composite, held by tests (point 45)

The mutation run over the model left five breaks of that
bound that no test caught: the comparison with it where the hash
and the stored form are written, and the count taken back after
what a use is given, in the hash and in the reader. Each now fails
a new test. No fault was found. What the tests state, and that was
written only in the code, to confirm:
- the hash writes what 32 uses inside one another are given where
  it stands; the 33rd is put aside, written after the type, in the
  order met. The bound is counted for each field: the next field
  starts again;
- a use stored one level past the bound is its tag and nothing
  more, whatever it is given: libraries that differ only there
  have one writing, and reading it is refused at that byte;
- more uses side by side than the bound is deep are accepted: the
  bound is on what is inside, not on how many.

The hash is compared there with a writing made by hand, as the
tests of the enrichments do: a change to how the hash is written
changes these tests with it.
