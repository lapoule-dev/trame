# The repository

Workspace, engineering rules, how it is made better to work in.

## 10. Workspace

```
crates/
  trame-core        views, structure language (Kaitai's grammar, enriched),
                    parse and serialize, hashing
  trame-jit         plans compiled to machine code: the only crate that
                    generates code and calls it
  trame-ksy         the only crate that knows .ksy: importer, later exporter
  trame-judge       gates, costs, ledger, held-out records, confidence
  trame-engines     exact, statistical and pattern engines
  trame-relations   exact expression search, checksum search
  trame-search      greedy, beam, MCTS, evolution, bandit, islands
  trame-bench       generator, labels, ground truth, metrics, runner
  trame-lab         the instrument of the research: what a description
                    finds in a file, for the notebooks of research/
  trame-cli         parse, analyse, bench, explain, export
reports/            one dated Markdown report per milestone, with numbers
```

`trame-core` and `trame-judge` have no dependency on search code.

`trame-score` is the first scorer (point 129): whether it becomes
`trame-judge` is to confirm. `trame-search` holds a first search for now
(point 130). The scorer has no dependency on the search.

## 13. Engineering rules

- Rust stable, edition 2024, one Cargo workspace. Licence: MIT.
- `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` green on every PR.
- Small PRs, one concern each, conventional commit titles.
- Every parser and engine is tested on real bytes, not only on synthetic ones.
- A test is written with the behaviour it covers; revert the behaviour once to
  watch the test fail.
- Property tests for the round trip, for cache equivalence, for
  "window costs sum to the total" and for closed operators: from random valid
  parents, each operator returns a valid individual or none (8.0).
- No `unsafe` outside a memory-mapped file reader and the crate that runs
  generated machine code (section 5.8).
- Generated machine code is checked against the reference executor on every
  PR that touches either.
- Parallelism with a work-stealing pool, results independent of thread count.
  Work can also be distributed over machines (section 8.4).
- Never report a number without the command, seed and budget that reproduce it.
- Suspiciously good results are audited before being reported: check for
  leaks from hidden records and for structures that game the cost model.
  Keep a small suite of deliberate cheats that the judge must reject.

**No code for one format.** Decisions of the maintainer (2026-12-26):

- a format is expressed in the DSL, and it is the execution of the DSL that
  is optimised. The DSL is there to be used again, not to have something
  built beside it;
- no code is specialised for a format. What cannot be described is a
  construct that the grammar lacks: it is added there, and every format that
  has it gains. Parquet and Thrift are described (point 125);
- the same holds for speed. An optimisation may be for one shape, as a text
  between quotes or a list of numbers of one type, when it is recognised in
  the description: it never names JSON, YAML or another format;
- writing far behind the parsers made for one format is not acceptable,
  given the goal.

A codec is no format in this sense (reading, to confirm): deflate or Snappy
is a function that a layer names, and stays a proven crate where that is the
faster (5.6).

## Point 113. The repository before what follows (11.3, 13)

Decision of the maintainer (2026-12-24): the repository is refactored before
what follows, to repeat itself less and to be more productive to work in, for
an agent in particular; the order below is accepted, and the number of tokens
is to be optimised too. The target for the brief is a tree, by subject.

What was seen on 2026-12-24, before it began:
- the tests had more lines than the code: 98,699 in `crates/*/tests`, 85,451
  in `crates/*/src` (`find ... -name '*.rs' | xargs cat | wc -l`), in 156
  programs that are each linked (`ls crates/*/tests/*.rs | wc -l`);
- they wrote the same helpers again: `fn refused` was in 43 places,
  `fn library` in 39, `fn read` in 34
  (`grep -rhE '^(pub )?fn refused\(' crates/*/tests | wc -l`);
- `trame-cli/tests/constructs.rs` held every construct and the list of those
  that are missing: each branch that added one met the others there;
- the brief was one file of 290 kB, which `CLAUDE.md` asked to read first;
- nothing ran the checks but whoever worked: there was no `.github`;
- what serves to integrate was not in the repository: the tests run side by
  side, the checks commit by commit, the comparison with Kaitai's compiler,
  the measures of coverage. It would be lost with the machine.

In this order:
1. a crate for the tests alone, with one way to say a description, the bytes
   and what is expected, by both engines; then fewer and larger test programs,
   by theme. The crate is `trame-testing`: 232 helpers that were written
   again in 84 files are gone, those that did the same and no other: one that
   holds more, or less, than the shared one stays where it is. 110 test files
   are gathered in 5 programs, so that 78 are linked where there were 183. Then the tests themselves
   (decision of the maintainer, 2026-12-24): those that say the same thing
   twice go, and what holds of every input is a property, held for inputs
   drawn at random. They run with a crate made to run them faster, and are
   tagged (decision of the maintainer, 2026-12-24): `cargo-nextest`, and
   `test-tag` with two tags, `drawn` and `slow` (the two crates and the tags,
   to confirm). No test rests on how fast the code runs, which depends on
   the machine (decision of the maintainer, 2026-12-24): what must stay in
   proportion is held by a count of steps. A clock is left where it stops
   what would never end, after minutes (to confirm);
2. the constructs as one small file each, the missing ones included, so that a
   branch adds a file and touches no list: `trame-cli/tests/constructs/`;
3. the tools of integration in the repository, as commands with a name
   (`cargo xtask`): check, measure, compare with Kaitai, break;
4. the checks run by GitHub, on `main` alone (decision of the maintainer);
5. the brief as a tree. It is cut, as it was written: its pages still have to
   be written again so that each says what holds, where it now tells one after
   the other what was built;
6. in the code, what is written twice: the lowering of numbers, floats,
   strings and lists, which follow the same expressions, and the data worked
   out apart from the plan. It is the largest and the least sure: to be looked
   at before it is promised, with writing in mind, which needs the same walk
   the other way.

For an agent, what counts is what it must read before it starts, what it must
run to know that it is right, and what it shares with another one at work. All
three are tokens. They are measured in bytes, which anyone can count again:

| | before | now |
|---|---|---|
| read at the start (`wc -c BRIEF.md CLAUDE.md`) | 308 kB | 20 kB |
| the largest page of the brief (`wc -c`) | 290 kB | 17 kB |
| the file opened to add a construct (`wc -c crates/trame-cli/tests/constructs.rs`) | 102 kB | 25 kB |
| what is read to add one like another (`wc -c` of its file) | 102 kB | 0.5 kB |
| the lines of the tests (as above) | 98,699 | 80,865 |
| the lines of the code (as above) | 85,451 | 93,754 |

To confirm:
- the lots of Kaitai that are being written are finished and integrated first,
  since moving files under them would cost more than it saves; what touches
  none of their files starts at once;
- the index of the decisions leaves `CLAUDE.md`, which every session reads
  whole, for `brief/decisions.md`;
- what is new in the brief takes no number: two branches at work would take
  the same one.
