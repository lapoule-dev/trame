# The graph of the known formats

Every format that is known, from the most general to the most particular:
one root, any array of bytes, and arrows that go one way.

## What an arrow says

Decisions of the maintainer, 2026-12-24:

- there is one root, any array of bytes, the arrows all go one way, and
  every known format is in the graph;
- the graph is computed from the descriptions;
- formats that are missing below others are added.

To confirm:

- a file that a format reads is read by all that is *above* that format, and
  not by what is below it, which only reads some of them;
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
- **Above another format.** A format is above another only when its own form
  dropped nothing. Otherwise their form is above both.
- **Proof.** A search finds the steps, and a kernel that searches nothing
  takes them again. Only the kernel is trusted: it also refuses a form that
  refers to a number which may not have been read. Each arrow keeps its proof.
- **In common.** Two forms laid over each other give what they share; where
  they differ there is a hole, which each format fills with one number for
  all its files. This goes on between the results until nothing new comes.
- **Chance.** Fixed bytes are shared from three that are not zero: among 250
  formats, two bytes alike are expected about once in two graphs.
- **By definition.** `formats/inside.tsv` names formats that are another one
  with something more, such as DOCX in ZIP. They are inside it whatever that
  condition is, which trame does not run.

## What it does not say

- To share a length is to be built alike, not to have a common origin.
- What a description checks only in its instances is not in its form: such a
  format stands right under the root.

The graph is made by `family` (`crates/trame-bench`), whose `page` command
writes a page to go through it. The numbers are in
`reports/2026-12-24-format-tree.md`.
