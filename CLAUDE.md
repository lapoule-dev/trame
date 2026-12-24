# trame — working notes

`BRIEF.md` is the specification and holds every decision. Read the sections
your task is about, found by the index below; never read section 14 whole, it
is four fifths of the file: search it for a point or a word. This file says
how work is done in this repository and keeps an index of the decisions taken
since the brief was first written.

## Decisions

A decision is written into the brief, in the PR that records it, and gets a
row here. They were taken on 2026-12-22 when the row gives no other date.

| Decision | Brief |
|---|---|
| Licence: MIT | 13 |
| Kaitai: its grammar, and `trame-ksy` as the only place for `.ksy` | 3, 5.2, 10 |
| Text is in scope: YAML, JSON, C source, a Kaitai description | 1, 5.5 |
| Layers are nodes of the grammar, syntaxes included | 5.3, 5.6 |
| Composite nodes above the base grammar | 5.3, 5.7 |
| Every traversal can be parallelised, optimised and distributed | 8.4 |
| Corpus partitioned by file type, in a store outside git | 9 |
| Only the possible is proposed | 8.0 |
| Room for a search in the style of AlphaGo, to be refined | 12.1, M11 |
| Layer round trip at three levels: exact, lossless tree, frozen | 5.6 |
| Search and genetics reuse sub-structures, layers and composites | 5.7, 8.3 |
| The engine compiles every construct to machine code with Cranelift | 5.8, 13 |
| Compiled programs travel as Cranelift IR for a start; the compilation cache is shared | 5.8 |
| A parser compiled from a description is a secondary product: a library, then a command | 1, 5.9 |
| Code is compiled piece by piece: a part already compiled is reused | 5.8 |
| Compiled code is the default; the reference executor runs first only when that is the shorter way, by a rule like a JVM's | 5.8 |
| To be studied: functions prepared on the fly, transcribed into Cranelift and compiled at run time (2026-12-24) | 5.8 |
| Parsing gives the data itself as JSON, the same whichever engine ran; checking only is a command of its own | 5.9 |
| The command writes to standard output only: writing a file is the shell's work | 5.9 |
| Two phases: the representation and its engines are finished first, discovery comes second | 11.1 |
| Writing files back comes once the optimised cores are ready for reading, as fast as can be, and before discovery (2026-12-24; on 2026-12-23 it was put off) | 11.1, 11.3 |
| The judge is the most important part: its design is worked out with the maintainer before it is started (2026-12-24) | 6 |
| Files and compiled formats are spread over machines, scatter-gather; discovery is distributed over processes and hosts; an operator for Kubernetes is wished for (2026-12-24) | 8.4 |
| A `process` written outside the description is accepted in Rust (2026-12-23) | 14, point 84 |
| Once all of Kaitai is implemented, a demonstration: a selective reader of Parquet (2026-12-23) | 11.2 |
| Pull requests to Kaitai once all is finished and the judge is built and tested, without annotation of Claude (2026-12-24) | 11.4 |
| How a construct behaves is read from the documentation of Kaitai, its tests, then its code: read, not ported (2026-12-23) | 5.2 |
| What Kaitai implements and uses is implemented, documented or not (2026-12-23) | 5.2 |
| An opaque type is given as a function in Rust, as a `process` is (2026-12-23) | 14, point 84 |
| A function in Rust is handed a structure as its data, as in the JSON, an array of them as their list, a stream as its bytes and the current position (2026-12-24) | 14, point 106 |
| A text in JSON or YAML gives the data itself (2026-12-23) | 5.9 |
| The benchmark of the README gives the actual values, without writing JSON (2026-12-23) | 5.9 |
| The reading of Kaitai is finished first, with the benchmark on the values; then a pass over the optimised engine and its native kernels (2026-12-23) | 11.3 |
| The pass over the optimised engine aims at a batch of files of one format, extracted as fast as can be (2026-12-24) | 11.3 |
| Before what follows, the repository is refactored, in the order of point 113: less repetition, more productive for an agent, fewer tokens (2026-12-24) | 11.3, 14 |
| `cargo-mutants` runs once every ten PRs, on the two engines only (2026-12-23) | this file, Tests |
| An instance that cannot be read is left out and told: the file matches | 5.2 |
| A codec is trame's own when measured faster, a proven crate otherwise, behind one interface | 5.6 |
| A composite takes types as parameters, in the model before the engines read composites | 5.7 |
| Kaitai's gallery and test suite are git submodules, pinned: nothing of them is copied | 5.2 |
| Every definition of those two repositories is read and lowered: the gate of step 2 | 5.2, 11.1 |

What is still open is in section 14 of the brief: decisions awaiting the
maintainer, readings of decisions to confirm, and points raised while
implementing.

## How we work

### Identity and attribution

- Commits are authored and committed under the maintainer's identity, never
  under that of a session. This file names nobody: set the name and the
  address the maintainer gave, once per clone.

  ```sh
  git config user.name "<name>"
  git config user.email "<address>"
  git config commit.gpgsign false
  ```

  Commits are unsigned: a session's signing key is not the maintainer's.
- Repository documents name no individual: they say "the maintainer". The
  copyright holder is lapoule.dev.
- No Claude annotation anywhere: no `Co-Authored-By`, no session link, no
  "Generated with" footer, no model name. This covers commit messages, PR
  titles and bodies, branch names, code and documents.
- The history that existed on 2026-12-22 was rewritten once to follow these
  rules. `main` is not rewritten again.

### Commits

[Conventional Commits](https://www.conventionalcommits.org): `type(scope): summary`.

- Types: `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`,
  `chore`.
- Scope: the crate without its `trame-` prefix (`core`, `judge`, ...). Leave
  it out for repository-wide changes.
- Summary in the imperative, lower case, no final period, 72 characters at
  most. The body says why when the diff does not.
- One concern per commit. Every commit builds and passes the checks below.

### Stacked pull requests

Work is cut into a stack of small PRs, one concern each, registered with
GitHub's Stacks API.

1. One branch per PR, named `<type>/<topic>` (`feat/expr-eval`), each branched
   from the one below. The bottom branch starts from `main`.
2. Push the branches, then open one PR per branch: the bottom PR targets
   `main`, every other PR targets the branch below it.

   ```sh
   gh api repos/lapoule-dev/trame/pulls \
     -f title='feat(core): ...' -f head=feat/topic -f base=<branch below> -f body='...'
   ```

3. Register the stack, PR numbers from bottom to top:

   ```sh
   gh api repos/lapoule-dev/trame/stacks -H 'X-GitHub-Api-Version: 2026-03-10' \
     --input - <<< '{"pull_requests":[1,2,3]}'
   ```

   To grow it later: `POST .../stacks/{stack_number}/add` with the new PR
   numbers, from the current top upward.
4. When a lower PR changes, rebase the branches above it and push them with
   `--force-with-lease`. Only ever force-push branches of the stack.
5. The maintainer merges. Claude never merges or approves.
6. When the bottom of the stack is merged, GitHub rebases the PRs above it
   onto `main`: their branches get new commits with the same content. Before
   any further work, fetch and reset each local branch to its remote.

A PR title follows the commit convention. Its body says what changed, why,
and how it was checked.

### Work in parallel

Work that touches different files may be done at the same time by several
workers, each on its own branch from the top of the stack. One integrator
keeps the stack in order.

- A worker gets a written brief: the goal, the files it may touch, the
  decisions already taken, the tests expected. It does not push, open a PR,
  or edit `BRIEF.md`, `CLAUDE.md`, `README.md` and `reports/`.
- The brief of a worker says again what the brief of the project says of
  Kaitai (section 5.2): a construct is modelled from its public
  documentation, then its test suite, then its code, which is read and
  neither copied nor translated: the compiler is under the GPL. A worker
  reports what it read there, and what it chose where nothing settles a
  behaviour.
- The integrator reads every diff, rebases the branch on the top of the
  stack, writes the documents and opens the PR. The integrator makes the
  mutation runs, one at a time and once every ten PRs (see Tests).
- What a worker had to decide is reported, and goes to section 14 of the
  brief as a reading to confirm.
- Each worker has a worktree of its own, and each worktree a build
  directory of its own: a program built for one is not the program of
  another, whatever cargo says of its freshness.
- Workers who add tests to one crate each write a test file of their own.
- `cargo-mutants` copies the tree it is run from, with the worktrees inside
  it and all they built: run it from a worktree outside the repository.
- A mutant that ran out of time while the machine was busy is run again
  alone, with a long limit: it is a hang only if it still does not end.

  ```sh
  cargo mutants -p trame-jit -f crates/trame-jit/src/emit.rs \
    --re 'emit.rs:(635:43|811:22):' --timeout 900 -j 2
  ```

### Checks before every commit

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Tests

- A behaviour comes with its test. Break the behaviour once and watch the
  test fail; say in the PR which behaviours were checked this way.
- For the two engines, `cargo-mutants` does the breaking: the files of
  `trame-core/src/plan/` and of `trame-jit/src/`, and no others (decision of
  the maintainer, 2026-12-23). **It runs once every ten PRs**, not for each
  (decision of the maintainer, 2026-12-23), over what they changed in those
  files since the last run. Every break it makes is caught by a test or
  stopped as a hang, or said why not: that is a PR of its own. No PR waits
  for a run. All other code is broken by hand, as above, and so is that of
  the engines in the PR that changes it.

  ```sh
  cargo install cargo-mutants --locked   # once
  cargo mutants -p trame-core -f 'crates/trame-core/src/plan/*.rs' -j 3
  ```

  It does not reach rules that are held in data, such as a grammar written
  as a plan: those are broken by hand. Run `cargo test` first: a test that
  already fails counts every break as caught.
- A test ends on its own whatever the code does: a search has a limit.
- Parsers and engines are tested on real bytes, not only synthetic ones.
- Anything that recurses over untrusted input has a stated bound and a test
  that the bound is an error, not a crash.
- No number is reported without the command, seed and budget that reproduce
  it.

### Third-party material

Descriptions and sample files written by others are not committed: each has
its own licence. A report names the source and the revision it used.

Kaitai's two public repositories are git submodules, each pinned at the
revision the reports used: `kaitai/formats`, the gallery, and
`kaitai/tests`, its test suite. A clone, and each worktree, fetches them
once:

```sh
git submodule update --init
```

Of `kaitai/tests` the commands use `formats/`, `src/` and `spec/ks/`: the
descriptions, the files of bytes and the values expected. Moving a
submodule to another revision is a PR of its own, with every report that
names the revision made again.

The files of the corpus are named by `corpus/manifest.tsv`: for each, its
type, the repository and the commit it comes from, its path there, the
licence its source states, its size and its hash. They are fetched into a
directory outside the repository, and checked there:

```sh
cargo run -p trame-bench --bin corpus -- fetch corpus/manifest.tsv <store>
cargo run -p trame-bench --bin corpus -- check corpus/manifest.tsv <store>
```

`corpus read [-I <directory>]... corpus/manifest.tsv <store> <descriptions>`
then reads each file with the description of its type, by both engines,
and writes the report. A type of text with no description is read with
the structure `model::known` holds for it. A test that needs the files
of the corpus finds the store in `TRAME_CORPUS_STORE` and is skipped,
and says so, without it.

`suite` reads Kaitai's test suite with both engines and judges each value
the suite expects:

```sh
cargo run -p trame-bench --bin suite -- -I kaitai/formats kaitai/tests \
  https://github.com/kaitai-io/kaitai_struct_tests
```

`-I <directory>`, once for each, says where an import that starts with `/`
is looked for before the directory that is read. The commands of
`trame-ksy`, `trame parse`, `trame check` and `suite` take it. The
descriptions of the suite need two: `-I kaitai/tests/formats/ks_path -I
kaitai/formats`.

The other engineering rules are in section 13 of the brief.

## Layout

```
crates/
  trame-core    structure language; later views, parse, serialize
    model       the grammar of Kaitai Struct as typed Rust: types, fields,
                instances, parameters, enums; the types of a library in
                one list with what each name means there (`tree`), the
                content hash of each (`hash`), what each depends on
                (`deps`), and the stored form of a library, versioned
                (`store`); what Kaitai's grammar cannot say: relations,
                checksums, opaque regions, text, layers, composites and
                the types they take, evidence (`enrich`), what of it
                cannot mean anything, found in a number of steps that
                the library bounds (`check`), and structures written
                by hand with them (`known`)
    lower       a structure of the model written as a plan, or every
                construct a plan cannot say yet, by name; a module for
                each concern (numbers, those without a sign, arrays,
                instances and their streams, values handed once a
                structure is read whole, bit fields, casts, text,
                what a text is worth (`meanings`), its rules written
                where they are read (`tighten`),
                bytes and strings as values (`values`, `elements`),
                composites, `process`, roots and parents, the order of
                bytes and of floats, ...), so that two workers seldom
                meet in one file;
                the instances a file was read without (`left_out`), and
                why an instance that no plan reads is not read
    expr        expression language: parser, storage form and its
                reader, evaluator
    prim        primitive types: one macro table gives readers, writers, kernels
    encoding    text in every encoding that Kaitai knows: the names, the text
                that bytes are, the bytes of a text
    plan        parsing programs: operations, check, reference engine
                and where one of its runs stopped and why, the steps a
                run may take before it gives up, the bytes a run
                decodes into streams of their own and the one place
                that decodes them for both engines (`stream`), the
                functions a plan names and a program gives, those that
                decode (`function`) and those that read a type (`reader`),
                units (a rule as its code sees it, and its key), plans
                written by hand for known layouts and syntaxes
    hash        content hashes
    contents    the values of a file in memory, from the fields any engine
                found and what the lowering says each field is: the one
                walk that the data and what a function found come from
    json        what the data is, and its writing as JSON
    found       the value that what reads a type found: made in Rust, kept
                as bytes, written in the data as any other
    computed    what a description computes from the fields that were
                found (`value`), for the data and for the judge
    typing      what each value of a library is, and all that is wrong
                with how it is used, by its place
  trame-codec   byte codecs behind one interface: base64, hex, deflate,
                zlib, gzip, LZ4, Zstandard; each a proven crate, next to a
                bench that measures it against what trame wrote
  trame-jit     plans compiled to machine code with Cranelift, unit by unit
                and when that pays (tiers), kept on disk for other
                processes (store), checked against the reference engine;
                the only crate with `unsafe`
  trame-ksy     the only crate that knows `.ksy`: YAML tree, importer into the
                model, descriptions read with their imports from the
                directories a command is given (`args`), all that
                is wrong in a description, by its place (`check`),
                construct census, coverage reports, the round trip through the
                store, what the types of descriptions depend on, and the
                specifications of Kaitai's test suite (`kst`)
  trame-cli     a parser from a description (`Parser`: description, the
                values and the functions it is given, plan, engine, data;
                where and why a file does not match; the instances left
                out of a file, which checking keeps the fields of:
                `marks`; a parser as what reads a type of another
                description: `types`) and the `trame` command: `parse`,
                `check`
  trame-bench   the benchmark; for now the corpus: its manifest, and
                the `corpus` command that fetches the files into a store,
                checks it, and reads each file with both engines: where
                those that do not match stop, how many bytes are given
                to a field, how many instances each was read without; and
                the `suite` command, which reads Kaitai's test suite and
                judges the values it expects, asking the engines from a
                description put around the one it judges; and
                `benches/values`, from the bytes of a file to its values
                next to other parsers, the table of the README
corpus/         manifest.tsv: the files of the corpus, which stay out of git
kaitai/         Kaitai's public repositories, as submodules: `formats`, the
                gallery of descriptions; `tests`, its test suite
design/         working documents on what is not decided yet; what is agreed goes
                into the brief
reports/        dated Markdown reports, with the command behind every number
```

Milestone in progress: M0 (representation), carried to the end as phase 1
of two (brief, section 11.1).

## Keeping this file current

Change it in the same PR that changes a rule or the layout, and add a row to
the index when a decision enters the brief. It holds rules and pointers, not
a log of what was done.
