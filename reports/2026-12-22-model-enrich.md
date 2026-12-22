# Phase 1, step 3: the enrichments in the model

Date: 2026-12-22. Brief, section 11.1, step 3: what Kaitai's grammar cannot
say (section 5.2) enters the model. The gate of the step: each enrichment
of 5.2 is a node, stored and hashed.

## Reproduce

```sh
cargo test -p trame-core --test enrich --test known --test deps
git submodule update --init kaitai/formats
cargo run --release -p trame-ksy --bin ksy-store -- kaitai/formats \
  https://github.com/kaitai-io/kaitai_struct_formats
```

Nothing here is measured on files: the gate is a property of the model,
and tests state it. They take no seed and no budget. The second command
shows what did not move: its output is
[`2026-12-22-model-stored-output.md`](2026-12-22-model-stored-output.md).

## Result

**Each of the seven enrichments is a node of the model, stored and hashed.**

| Enrichment | In the model (`model::enrich`) | Kept by the store and told apart by the hash |
|---|---|---|
| Stated relations | `Attr::relation`: what is measured (`Quantity::Len`, `Count`, `Offset`) and the value as an expression over it | `a_relation_is_kept_and_counts_in_the_hash` |
| Checksums | `Quantity::Checksum`: CRC-32, Adler-32 or a sum, over a region | the same test |
| Opaque regions | `What::Opaque` | `an_opaque_region_is_not_bytes` |
| Text | `What::Text`: a run of a class of bytes, a choice, reading ahead, reading nothing where something fails; `Repeat::Many` | `text_is_kept_and_counts_in_the_hash` |
| Layers | `Attr::layers`: a codec and its level of round trip, exact with its settings, lossless tree or frozen | `layers_are_kept_and_count_in_the_hash` |
| Composites | `What::Composite`: a description of the library, by its content hash | `a_composite_is_kept_once_and_found_by_its_hash`, `composites_and_their_arguments_count_in_the_hash` |
| Evidence | `Evidence` on a type, a field, a computed instance, a relation, a layer | `evidence_is_kept_and_counts_in_no_hash` |

The tests are in `crates/trame-core/tests/enrich.rs`. "Kept" is: stored,
read back equal, written again to the same bytes. "Told apart" is: two
structures that differ by the enrichment have two hashes. Evidence is the
exception the brief asks for: it is stored, and two structures that differ
by it only have one hash.

For each enrichment the same file checks what the stored form refuses (an
unknown kind, text nested more than 32 deep in one field, a confidence
above certainty), and that stored bytes cut anywhere or with any one bit
changed are refused or read as what they then say.

What did not move:

- A structure that uses no enrichment has the hash it had. The 194
  descriptions of the gallery come back from the store the same, with
  the same 1 593 distinct hashes among 2 155 types; the three hashes
  pinned in `crates/trame-ksy/tests/hash.rs` are unchanged.
- The stored form changed, and says so: its version line became
  `trame model 2`, and bytes of version 1 are refused by name. The
  gallery takes 1 425 614 bytes, where it took 1 337 146. It is
  `trame model 3` since composites take types (below), with the same
  bytes for the gallery, the version line aside.
- What each type depends on (`model::deps`) reads the new nodes: the
  expressions of a relation, the settings of a layer, what text holds, a
  composite as a reference to the description that has its hash.

## Structures written with them

`model::known` writes nine structures by hand, each stored, read back and
hashed (`crates/trame-core/tests/known.rs`), with its hash pinned:

| Structure | What it shows |
|---|---|
| `png` | a length that is the length of the data, a CRC-32 over the type and the data, a zlib layer whose settings are recorded with each file |
| `json`, `yaml`, `lines` | text: what the plans written by hand in `plan::known` say, said in the model |
| `record in json` | a JSON layer over the file and base64 over one of its members: a binary record read under both |
| `names` | a composite, a string after its length, used twice with two arguments |
| `lists` | a composite that takes a type, a list of T after its count: of numbers, and of strings that are a composite themselves |
| `records` | a tag-length-value of T: of a type of the description, and of a list of bytes |
| `part known` | a header whose middle is said to be unexplained |

For the three syntaxes a small reader, kept in the tests, reads the
structure of the model, and is compared with the reference engine running
the plan written by hand: the same fields at the same places, or no match
for both. The comparison is made on each sample, on each of its prefixes,
and with each byte replaced by a few others: more than 1 000 inputs that
match and more than 1 000 that do not for JSON, 500 and 500 for YAML, 100
and 100 for lines, which the tests assert.

## What cannot mean anything

The model can hold a relation over a field that is not there, a region
that ends before it starts, a setting its codec does not have.
`model::check::faults` lists each of these in a library, from the
structure alone: the type, the place in it, the way into the field, and
what is wrong. No file is read, and what depends on a value of a file is
not said to be wrong.

| About | What is a fault |
|---|---|
| Nesting | Text held in text more than 32 deep, a switch as a case of a switch, an expression deeper than the evaluator goes: a fault, not a crash, and then the only ones listed |
| Relations | A name that no field has; a form of name that is not followed; `_parent` where nothing is around; a parameter or a computed instance measured; an element or a count of a field that is not repeated; `_index` outside a repetition; `_[i]` outside what is measured; `_` as anything else; a value that uses its own field; a field that holds no whole number |
| Regions | One that ends before it starts; ends that are not in one run of bytes (an instance, two bases, a layer or a `process` between them); a region or an offset that cuts a byte two bit fields share; a checksum over its own field |
| Opaque and text | No end said for an opaque region, for the bytes under a layer, for bytes or a string inside text; a run whose greatest length is under its least; a run or a negation that can never read; a choice of nothing; an alternative that one before it always reads for; a repetition of what never moves forward |
| Layers | A setting the codec does not have, given twice, or with a constant it does not take; the level "lossless tree" on a codec that gives bytes; bytes read where a syntax gives a tree |
| Composites | A hash no description of the library has; the wrong number of arguments; a composite that takes its parent, its byte order or its encoding from around its use |
| Evidence | A confidence above certainty |

The tests are in `crates/trame-core/tests/check.rs`, 46 of them, one or
more for each line. The nine structures of `model::known` have no fault
(`the_known_structures_have_no_fault`). Neither have the 194
descriptions of the gallery: that was checked once with a program that
is not in the repository, and says little, since they hold no
enrichment and only two rules touch plain Kaitai, the depth and a
repetition to the end of the stream of what never moves forward.

## Composites that take types

A composite took values as parameters. It now takes types too (brief,
5.7; decision of the maintainer of 2026-12-22): a list of T after its
count is one structure, where there was one for each T.

- The composite declares its type parameters by name; a field holds one;
  a use gives one thing for each: a type by its name, another composite,
  a number, or a type parameter passed on.
- The hash of a use covers what is given, a type by its content. A
  composite says how many types it takes, not how it calls them.
- The stored form is `trame model 3`. Its new tags are written only
  where there are types: the 194 descriptions of the gallery take the
  same 1 425 614 bytes, and their 2 155 types keep their hashes
  (`ksy-store`, whose output is unchanged).
- `model::check` has five more kinds of fault: the wrong number of types
  given, a type parameter that is not declared, one declared twice or
  with no name, type parameters on a type that is no composite, and
  something given that does not read by itself (bytes, a string, bits, a
  switch, text). Types given to composites nest to 32 in one field.

The tests are in `crates/trame-core/tests/composite_types.rs`, 31 of
them. The readings are in the brief, section 14, point 45.

## What this does not say

- No engine reads an enrichment. The lowering refuses each by name
  (`enrich/relation`, `enrich/checksum`, `enrich/opaque`, `enrich/text`,
  `enrich/layer`, `enrich/composite`); evidence it leaves aside, since the
  plan is the same with or without it. Reading them is step 4.
- The reader of the tests is no engine: it is there to show that the four
  nodes of text are enough to say JSON, YAML and lines.
- The PNG, the record in JSON, the composite and the file known in part
  are written, stored and hashed. They have not been run on bytes.
- The check is of the structure alone. It does not say that a value is
  of the right kind for its field, that checksums do not depend on each
  other in a circle, or that the order of two elements picked by values
  of the file is the right one. What it leaves out and why is in the
  brief, section 14, point 43.
- The readings taken on the way, and what steps 4 and 5 still need, are in
  the brief, section 14, point 40.
