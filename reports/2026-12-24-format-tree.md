# The graph of the known formats

What was measured of `family` (`brief/formats.md`), on 2026-12-24. The whole
graph is in `2026-12-24-format-tree-output.md`, written by:

```sh
cargo run --release -p trame-bench --bin family -- report formats \
  kaitai/formats https://github.com/kaitai-io/kaitai_struct_formats \
  > reports/2026-12-24-format-tree-output.md
```

No seed: nothing is drawn at random. The search for one proof is given 3000
tries and 400 steps; the graph, 20000 forms.

- 253 formats: 194 of the gallery, 35 described here, 3 syntaxes of the
  model, 21 that are another format with something more.
- 71 ancestors in common, on 371 arrows: 350 proven and taken again by the
  kernel, 21 by definition.
- 40 formats refuse nothing but a file that is too short, as far as their form
  says. They were 58 before positions, orders of bytes that a value chooses
  and rules with several values were followed. Most of the 40 check nothing;
  the others check under a condition, or by a rule on a number.
- 27 formats have a form that is known to be all of them, and may stand above
  others. They were 46: one that reads at a position is not counted any more.
  No arrow between two formats was lost.

Real files test the code that draws the forms. Each file of the corpus under
2 MB that the description of its type reads with nothing left out is read again by the form of that
type and by every form above it, with the holes as the proofs fill them:

```sh
TRAME_CORPUS_STORE=<store> cargo test --release -p trame-bench --test family \
  real_files -- --nocapture
```

233 files, 896 readings, none refused; 15 more files were read with an
instance left out, and are not asked. 35 readings have no answer: the reader
follows every way at once and stops after 4000000 steps.

On the forms that are regular languages, `replicant-regex` 0.2.0 decides
whether one is inside another; it agrees with the proofs on every pair
(`a_program_that_decides_agrees_on_what_is_regular`).

On forms and files drawn at random, no file that the lower form reads is
refused by the upper one once the arrow is proven:

```sh
TRAME_CASES=25 TRAME_SEED=11 cargo test --release -p trame-bench \
  --test family no_file
```

The same with the seed 12: 300000 draws in all.

On descriptions drawn at random, with positions, conditions, parts and orders
that a value chooses, the form reads each file that the reference engine reads
with nothing left out: 47466 files, 10390 of them with a position that is
followed.

```sh
TRAME_CASES=20 TRAME_SEED=7 cargo test --release -p trame-bench \
  --test family a_form_reads -- --nocapture
```

The page is written by `family page formats kaitai/formats > page.html`.
