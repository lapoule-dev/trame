# The graph of the known formats

Every format that is known, from the most general to the most particular:
one root, any array of bytes, and arrows that go one way.

## What an arrow says

Decisions of the maintainer, 2026-12-24:

- there is one root, any array of bytes, the arrows all go one way, and
  every known format is in the graph;
- the graph is computed from the descriptions;
- formats that are missing below others are added;
- a file that a format reads is read by all that is *above* that format, and
  not by what is below it, which only reads some of them;
- what a description checks at a position, or at the head of a file in more
  ways than one, is followed too.

To confirm:

- a file is *of* a format when it is read with nothing left out. An instance
  that cannot be read is left out of the data and refuses no file
  (`brief/kaitai/instances.md`): that rule stays for reading. For the graph
  alone, a file with an instance left out is not of the format;
- an arrow stands on a proof for all files at once, from the descriptions.
  Real files test the code that draws the forms, and decide no arrow.

A missing arrow says nothing: whether one description is inside another has
no general method, and the search for a proof is bounded.

## How it is made

To confirm.

- **Form.** Each structure is drawn as what can refuse a file: fixed bytes,
  lengths and counts and what they rule, repetitions, choices, the bytes a
  text is made of. What is not followed is dropped, so that a form holds at
  least the files of its format. The drawing says whether something was
  dropped.
- **Position.** What is read at a position is a sequence of its own, which
  starts again from the first byte; a file is one of the form when each
  sequence reads it. The position is a number, a number that was read and so
  much more, or so much before the end. An instance under a condition, in a
  repetition, or in the stream of a part is not followed.
- **Order of bytes.** When a value read first says it, the form is a choice
  between the values that are known: a file with another has no order.
- **Above another format.** A format is above another only when its own form
  dropped nothing, which is said of none that reads at a position. Otherwise
  their form is above both.
- **Proof.** A search finds the steps, and a kernel that searches nothing
  takes them again. Only the kernel is trusted: it also refuses a form that
  refers to a number which may not have been read. Each arrow keeps its proof.
  Two arrows that follow each other make a third.
- **In common.** Two forms laid over each other give what they share; where
  they differ there is a hole, which each format fills with one number for
  all its files. This goes on between the results until nothing new comes.
- **Chance.** Fixed bytes are shared from three that are not zero: among 250
  formats, two bytes alike are expected about once in two graphs. A choice
  that two formats write the same, such as `MZ` or `ZM`, is shared whole.
- **By definition.** `formats/inside.tsv` names formats that are another one
  with something more, such as DOCX in ZIP. They are inside it whatever that
  condition is, which trame does not run.

## What it does not say

- To share a length is to be built alike, not to have a common origin.
- A format whose description checks nothing that can be followed stands right
  under the root: a packet of IPv4, a message of protobuf.

The graph is made by `family` (`crates/trame-bench`), whose `page` command
writes a page to go through it. The numbers are in
`reports/2026-12-24-format-tree.md`.

## Point 126. What describing our formats to the end showed

The descriptions of `formats/` read their formats to the end (2026-12-26):
in each, every byte of a file is in a named field, and what is left as bytes
is what is compressed, encrypted or media, or what a description cannot say
yet. HDF5 alone leaves bytes that no field names; PDF is not described.

`reports/2026-12-26-formats-whole.md` holds what the work showed, row by
row, with the command that shows each:

- what slows reading: the key of a `switch-on` that is a computed instance,
  the lowering of large descriptions, a pack of formats nearly sixteen times
  larger. This is work for the optimiser of plans (section 5.11);
- what a description cannot say: a field read by a syntax whose values are
  referred to (the JSON header of Safetensors, the schema of Avro), a
  compressed stream that says how many bytes its decoder took (a pack of
  Git). This is work for the layers (section 5.6);
- what writing does not follow yet: a number written in groups of bits given
  by its worth, a form that gets wider, padding and lengths in text worked
  out when they are not given, lists tied by their index (section 5.10);
- messages that mislead: a relation that cannot be worked out is told as one
  that "does not hold";
- checksums that trame does not have: XXH32, XXH64, two CRC-64, lookup3.

To confirm, each with the other way it could go, in the same report: what a
field is worth said by `-relation` in our own `.ksy`; a box or a block of an
unknown kind given as bytes; an HDF5 object given in full under each of its
names; `iso_media` no longer above `avif` in the graph, since it now reads
boxes within boxes and at positions; the types of the boxes in a file of
their own.

Missing, and to do before these descriptions are relied on: a test for each.
Four of the 24 have one that reads a file and follows a change (tar, 7z, xz,
the index of Git, in `crates/trame-cli/tests/our_formats.rs`), with six rules
broken by hand and seen to fail. The other twenty were read whole and written
back by commands run by hand, on files that other programs made and that are
not in the repository: the report says which program, format by format. A
file made in the test by a crate that is proven for its format would do, as
the benchmarks already do for Avro, PNG and WAV.
