# trame — working notes

`BRIEF.md` is the specification: read it first. This file holds what was
decided after the brief was written and how work is done in this repository.
Where the two disagree, this file is the more recent word; say so in the PR.

## Decisions

Taken by Laurent on 2026-12-22.

1. **Licence: MIT.**
2. **Kaitai: the grammar, and one importer.** trame reuses the grammar of
   Kaitai Struct, meaning its constructs and their semantics, modelled from
   the public documentation. The `.ksy` importer, crate `trame-ksy`, is the
   only place where Kaitai is accepted: it reads `.ksy` descriptions with our
   own code and turns them into trame structures. Everywhere else there is no
   Kaitai code, tool, runtime, file format or dependency, and `trame-core`
   does not read `.ksy` files.
3. **Text is in scope.** Any file must be inferable, text included: YAML,
   JSON, C source, a Kaitai description itself. The structure language must
   describe delimited, nested and line-oriented text as well as binary
   layouts.
4. **Layers.** A layer is a node of the grammar that turns the bytes it
   covers into something else, which is described in turn, and back again.
   Byte codecs (base64, hex, gzip, zlib, ...) give another byte view.
   Syntaxes (JSON, YAML) give a tree whose leaves are views. A layer can sit
   above or below any other node, as an overlay or an underlay: base64 in a
   JSON string, JSON inside gzip, a binary record inside base64. The engine
   finds layers and explores what they contain on its own, at any node and
   to any depth. This generalises `Compressed(codec, child)` from the brief.
5. **Every traversal can be parallelised, optimised and distributed.** Parse,
   serialize, judging and search included.
6. **Corpus.** One dataset partitioned by file type, mixing text files, C
   sources, known binary formats, video, borderline cases and invented
   formats. The files live in a store outside git; git holds the manifest.
7. **Composite nodes.** Above the base grammar, composite nodes can be
   built: named structures made of base nodes and of other composites, such
   as a length-prefixed string, a tag-length-value run or a chunk with its
   checksum. They are tried on real data like any other hypothesis.

Later decisions are written straight into the brief:

- 2026-12-22: only the possible is proposed (brief 8.0).
- 2026-12-22: room for a search in the style of AlphaGo, to be refined
  (brief 12.1, milestone M11).

Working readings, to confirm:

- Decisions 3 and 4 together: for a JSON or YAML file, inference means
  recognising the layer and then finding the structure of its tree. trame
  does not rediscover the syntax of JSON from bytes.
- Decision 7: a composite is written in the structure language itself, with
  parameters, not in Rust, so adding one needs no change to the interpreter.
  Composites form a library that engines and search draw from, and the judge
  charges for a composite once however often it is used (brief 6.2). A layer
  is either built in, when the grammar cannot express it (gzip), or a
  composite.
- Decision 5: a unit of work is a pure function of its explicit inputs
  (structure, view, seed, budget), with no global state, so it can be cached
  by content hash and shipped to another thread or machine; results do not
  depend on how the work was split (brief 8.4).

## Open questions

- Which store holds the corpus, and where each file and its licence come
  from.
- A layer must round-trip byte for byte, but decoding discards things:
  gzip settings, non-canonical base64, the whitespace, key order and comments
  of JSON or YAML. A layer has to keep what it discards, or say it cannot.
- Meiosis assumes costs add up per zone (brief 8.3); column models fitted over
  all records of a `Repeat` and shared sub-structures paid once break that.
- The anti-passthrough gate (brief 6.1.3) depends on a competing individual,
  so it is not a function of the individual alone.
- The M0 round-trip criterion is trivially met unless derived fields are
  really recomputed.

## How we work

### Identity and attribution

- Commits are authored and committed as `Laurent Valdes <laurent@lapoule.dev>`.
  Once per clone:

  ```sh
  git config user.name "Laurent Valdes"
  git config user.email "laurent@lapoule.dev"
  git config commit.gpgsign false
  ```

  Commits are unsigned: a session's signing key is not Laurent's.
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
5. Laurent merges. Claude never merges or approves.

A PR title follows the commit convention. Its body says what changed, why,
and how it was checked.

### Checks before every commit

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Tests

- A behaviour comes with its test. Break the behaviour once and watch the
  test fail; say in the PR which behaviours were checked this way.
- Parsers and engines are tested on real bytes, not only synthetic ones.
- Anything that recurses over untrusted input has a stated bound and a test
  that the bound is an error, not a crash.
- No number is reported without the command, seed and budget that reproduce
  it.

### Third-party material

Descriptions and sample files written by others are not committed: each has
its own licence. A report names the source and the revision it used.

The other engineering rules are in section 13 of the brief.

## Layout

```
crates/
  trame-core    structure language; later views, parse, serialize, hashing
    expr        expression language: parser, storage form, evaluator
  trame-ksy     the only crate that knows `.ksy`: YAML tree, construct census
reports/        dated Markdown reports, with the command behind every number
```

Milestone in progress: M0 (representation).

## Keeping this file current

Change it in the same PR that changes a decision, a rule or the layout. It
holds decisions and rules, not a log of what was done.
