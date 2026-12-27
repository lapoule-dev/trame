# trame — working notes

`BRIEF.md` is the map of the specification, a tree of pages under `brief/`:
open it first, then only the pages your task is about. This file says how work
is done in this repository.

A decision of the maintainer is written into the page of its subject, in the
PR that records it, and gets a row in `brief/decisions.md`. What was chosen
while building goes to the same page, marked *to confirm*.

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
  or edit the brief, `CLAUDE.md`, `README.md` and `reports/`.
- The brief of a worker says again what the brief of the project says of
  Kaitai (section 5.2): a construct is modelled from its public
  documentation, then its test suite, then its code, which is read and
  neither copied nor translated: the compiler is under the GPL. A worker
  reports what it read there, and what it chose where nothing settles a
  behaviour.
- The integrator reads every diff, rebases the branch on the top of the
  stack, writes the documents and opens the PR. The integrator makes the
  mutation runs, one at a time and once every ten PRs (see Tests).
- What a worker had to decide is reported, and goes to the page of the brief
  that it is about, marked *to confirm*.
- Each worker has a worktree of its own, and each worktree a build
  directory of its own: a program built for one is not the program of
  another, whatever cargo says of its freshness.
- Workers who add tests to one crate each write a file of their own, in the
  directory of its theme: `trame-ksy/tests/lower`, `trame-cli/tests/engines`,
  `trame-core/tests/{plans,models,encodings}`. Each directory is one test
  program, whose `main.rs` names the files.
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
cargo install cargo-nextest --locked   # once: it runs the tests
cargo xtask check        # formatting, lints, every test
cargo xtask each main    # formatting and lints of each commit after main
```

GitHub runs the first on `main`, and on `main` alone: a pull request is
checked by whoever opens it, before it is opened.

A step that passes prints one line, one that fails only what failed. While
working, run the tests that the change concerns and print no more than that:
`cargo nextest run -p trame-ksy bits::`. Each test runs in a process of its
own, over all the cores, and `.config/nextest.toml` says what is shown and how
long a test may take. What each took is in `target/nextest/default/junit.xml`.

### Formats and speed

A format is expressed in the language of descriptions, and it is the
execution of that language that is made fast (brief, section 13). No code is
written for one format: what cannot be described is a construct that the
grammar lacks, and it is added there, with its reading by both engines, its
writing and its kernel. A kernel is chosen by the shape of a description,
never by the name of a format, and is tested on descriptions that are none of
the known ones. `crates/trame-cli/src/parquet` is from before this rule: it
goes once Parquet is described (point 125), and nothing is added to it.

### What was asked, and what is there

It is checked regularly that what was asked for is implemented, and that work
that was done is used again.

- A step of the brief is over when a test holds its gate (section 11.1), and
  not before. Section 11.5 lists what was asked and is not there yet: a pull
  request that changes that changes the list.
- Before something is written, what exists is looked for: a construct, a
  kernel, a codec, a helper of the tests. After it is written, what any other
  description could use goes into the engines.

### Tests

- What a test needs to say a description, read it by every engine or name
  what is refused is in `trame-testing`: look there before writing a helper,
  and add there what a second file needs.
- What holds of every input is a property, held for inputs drawn at random
  (`trame_testing::drawn`, `trame_testing::descriptions`): a failure is made
  as small as it can be, `TRAME_SEED=7 TRAME_CASES=20` looks further. An
  example is for a value that something else says, Kaitai or a
  specification, and for a bug that was found. Not two tests for the same
  thing: look for the property first. A property that catches a break may
  miss it once what is drawn changes: a rule that every engine would get
  wrong alike has an example too.
- A test that draws is tagged `#[tag(drawn)]`, one that takes about three
  seconds or more `#[tag(slow)]` (`trame_testing::tag`): the tag is in the
  path of the test, and chooses it.

  ```sh
  cargo nextest run --profile quick                          # not the slow ones
  TRAME_CASES=20 cargo nextest run -E 'test(::drawn::)'      # look further
  ```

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
- No test rests on how fast the code runs, which depends on the machine
  (decision of the maintainer, 2026-12-24). That work stays in proportion
  is held by a count of steps, the same on every machine
  (`Tree::new_counted`, `lower_counted`); times are measured by the
  benches, which fail nothing. A clock only stops what never ends: minutes
  for what takes a fraction of a second (`trame_testing::threads::in_time`).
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
cargo run -p trame-cli -- corpus fetch corpus/manifest.tsv <store>
cargo run -p trame-cli -- corpus check corpus/manifest.tsv <store>
```

`trame corpus read [-I <directory>]... corpus/manifest.tsv <store> <descriptions>`
then reads each file with the description of its type, by both engines,
and writes the report. A type of text with no description is read with
the structure `model::known` holds for it. With the same arguments,
`trame corpus write` writes each file again with other values, `trame corpus make`
makes it again from what is printed of it, `trame corpus each` reads it element
by element, `trame corpus relations` holds the lines of
`formats/relations.tsv` to it, and `trame corpus times`, with a time in
milliseconds at the end, tells how long reading it and making it again
take. A test that needs the files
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

The other engineering rules are in `brief/repository.md`.

## Layout

```
crates/
  trame-core    structure language; later views, parse, serialize
    model       the grammar of Kaitai Struct as typed Rust: types, fields,
                instances, parameters, enums; the types of a library in
                one list with what each name means there (`tree`), the
                content hash of each (`hash`), what each depends on
                (`deps`), whether a file can be read element by element
                (`elements`), and the stored form of a library, versioned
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
    write       a file that was read written back with other values, or one
                made from its values alone (`make`): what follows from
                them, the relations of the description included (`sums`),
                what no value says and that goes beside them (`rest`),
                elements that come and go (`swapped`), how each type is
                written, for who makes code of it (`writing`), and why
                something is refused; it takes values, and
                knows nothing of JSON
    contents    the values of a file in memory, from the fields any engine
                found and what the lowering says each field is: the one
                walk that the data and what a function found come from;
                and the same values told one by one, from the fields alone
                where they say them (`pass`)
    json        what the data is, and its writing as JSON
    found       the value that what reads a type found: made in Rust, kept
                as bytes, written in the data as any other
    computed    what a description computes from the fields that were
                found (`value`), for the data and for the judge, and what
                its relations ask for (`related`)
    typing      what each value of a library is, and all that is wrong
                with how it is used, by its place
  trame-codec   byte codecs behind one interface: base64, hex, deflate,
                zlib, gzip, LZ4, Zstandard, Snappy; each a proven crate, next
                to a bench that measures it against what trame wrote; and
                checksums (`sums`)
  trame-jit     plans compiled to machine code with Cranelift, unit by unit
                and when that pays (tiers), kept on disk for other
                processes (store), checked against the reference engine;
                the only crate with `unsafe`; and what makes a file from its
                values, compiled in the same way with the reference writer
                for host (`write`)
  trame-ksy     the only crate that knows `.ksy`: YAML tree, importer into the
                model, descriptions read with their imports from the
                directories a command is given (`args`), all that
                is wrong in a description, by its place (`check`), relations
                by the key `-relation` and those that are known of a format
                (`relations`),
                construct census, coverage reports, the round trip through the
                store, what the types of descriptions depend on, and the
                specifications of Kaitai's test suite (`kst`)
  trame-cli     a parser from a description (`Parser`: description, the
                values and the functions it is given, plan, engine, data;
                where and why a file does not match; the instances left
                out of a file, which checking keeps the fields of:
                `marks`; a parser as what reads a type of another
                description: `types`; the known formats that a build
                carries, compiled, with the texts of their licences:
                `formats`; Parquet by column, its metadata by a description
                and its values in Rust, and its writing: `parquet`; the
                corpus: its manifest, its store, and what comes of reading
                its files with both engines, writing them with other
                values, making them from their values alone and reading
                them while they come: `corpus`) and the `trame` command:
                `parse`, `check`, `write`, `formats`, `corpus`
  trame-bench   the benchmark; for now
                the `suite` command, which reads Kaitai's test suite and
                judges the values it expects, asking the engines from a
                description put around the one it judges; and
                `benches/values`, from the bytes of a file to its values
                next to other parsers, the table of the README, and
                `benches/batch`, twenty files of one format,
                `benches/writing`, from values to the bytes of a file; and the
                `family` command, which puts the known formats in one
                graph (`family`): forms, proofs and the kernel that takes
                them again, what forms have in common, the page; and the
                `battery` command (`battery`): formats drawn with their
                truth and their files (`families`, `format`, `written`),
                the label of each byte (`labels`), wrong files and files of
                no format (`wrong`, `none`), a search measured against the
                truth (`measure`, `run`)
  trame-testing what the tests share: a description, its plan or what is
                refused of it, its data by every engine, the samples
  trame-lab     the instrument of the research: `trame-lab spans`, where
                each field of a file is and the bytes that were decoded;
                `trame-lab follows`, which values of a file the writer
                works out again from the rest; for the notebooks of
                `research/`; it judges nothing
  trame-score   the first scorer: what a description costs on files, in
                bits, criterion by criterion; the coders (`code`), the count
                of a description (`description`), the files of a manifest
                (`set`); the `trame-score` command; it sums nothing and
                names no winner
  trame-search  a first search: descriptions that are possible on the files
                seen, found from the files alone, best first; the moves, a
                file each and a line of one table (`moves/`), what a leaf
                covers in every file (`views`), the descriptions it builds
                (`shape`), how a candidate is told (`outline`), and the
                `trame-search` command; it knows no format
  xtask         the commands of the repository: `cargo xtask`, checks and
                the pack of known formats: `cargo xtask formats
                kaitai/formats formats FILE`, then `TRAME_FORMATS=FILE` for
                the build of trame-cli that carries it
corpus/         manifest.tsv: the files of the corpus, which stay out of git;
                jpeg.tsv and jpeg-held.tsv: the sets of the first search;
                ipv4.tsv and ipv4-held.tsv: IPv4 packets, each a part of
                a capture
formats/        descriptions of formats that the gallery does not have, and
                `inside.tsv`: formats that are another one with more;
                `relations.tsv`: checksums, lengths and places that
                descriptions do not say, each with the page that does
kaitai/         Kaitai's public repositories, as submodules: `formats`, the
                gallery of descriptions; `tests`, its test suite
design/         working documents on what is not decided yet; what is agreed goes
                into the brief
research/       the research before the judge: its programme, what the
                literature says, one notebook for each experiment
                (`notebooks/`), and `lab.py`, what they share
reports/        dated Markdown reports, with the command behind every number
brief/          the brief, one page for each subject; BRIEF.md is its map
```

Milestone in progress: M0 (representation), carried to the end as phase 1
of two (`brief/plan.md`).

## Keeping this file current

Change it in the same PR that changes a rule or the layout. It is read whole
at the start of each session: it holds rules and pointers, not a log of what
was done, and what only some tasks need goes to a page of the brief.
