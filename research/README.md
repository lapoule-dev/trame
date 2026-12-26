# Research before the judge

Decision of the maintainer (2026-12-26): a stage of research comes before the
design of the judge.

1. Theorems that exist are read again for our case, and checked again by
   experiment.
2. Hypotheses are stated, and each is validated or refuted.

Each time with formats that exist and with the language of descriptions as it
is. Metrics from statistics and from machine learning start being built here.

Two more, the same day:

- before going further, hypotheses that are scientific and recent, from the
  theory of languages and from information theory, are verified or refuted,
  and the work is done in Jupyter;
- a review of the scientific literature comes before that.

All that follows is a proposal, to confirm.

## Where it starts from

The direction that the research tests. It was discussed on 2026-12-26 and is
not decided: trame does not score structures, it tests hypotheses of format.
The judge is one code, fixed before any file is seen: the grammar for the
structure, a universal code for the data. Each claim, a field, a relation or
a layer, has an evidence in bits, and a theorem bounds how often a claim is
false, whatever the search did.

## Method

- An experiment is a notebook of `notebooks/`: the question, the theorem or
  the hypothesis with its source and how that source was read, what is
  predicted and what would refute it, the files, the command with its seed
  and its budget, the result, and a verdict: holds, refuted, or not settled.
- What is predicted is committed before the run: a notebook is committed
  once without its results, then with them. The verdict is the only text
  written after the run, and what a run showed that was not foreseen is
  said there, not worked into the prediction.
- The formats are split in two sets, as section 9 of the brief says.
  Research works on the first; the second stays sealed for the judge. Until
  the graph of the formats gives their families (`brief/formats.md`), the
  split is by category of the gallery: one in three, drawn by a hash of its
  name before any file was measured (`lab.sealed`). That draw seals
  `firmware`, `game`, `log`, `macos` and `ml`: 30 of the 303 files. A family
  that spans two categories, as RIFF does, is not kept whole by it.
- What measures is an instrument and not the judge: it ranks nothing and
  refuses nothing. `trame-lab spans` says where each field of a file is, and
  gives the bytes that were decoded; `trame-lab follows` says which values
  of a file the writer works out again from the rest; `lab.py` holds what
  the notebooks share: the corpus, the commands, the codes, each with its
  decoder.
- A rate has an interval, and a comparison between two ways has a test over
  the formats. No constant is set on the files that it is then measured on.
- A citation is from memory until its source was read: the file of the
  experiment says which it is.

## Running a notebook

```sh
cargo build --release -p trame-cli -p trame-lab
python3 -m venv .venv && .venv/bin/pip install -r research/requirements.txt
export TRAME_CORPUS=<store>       # where `trame corpus fetch` put the files
cd research/notebooks
../../.venv/bin/jupyter nbconvert --to notebook --execute --inplace 00-codes.ipynb
```

The binaries are looked for in `target/release`, or where `TRAME` and
`TRAME_LAB` say. A notebook writes nothing but itself.

`lab.py` and `claims.py`, the numbers of a file with the fields they may
measure, have their tests, on records and descriptions written by hand:

```sh
.venv/bin/python -m unittest discover -s research
```

## What the literature says

`literature.md`: the review made on 2026-12-26 over five fields, with the
level at which each source was read, what it says of the judge as it is
drawn, what must be read at the source before it is cited, and 26 hypotheses
in the order to test them.

## The notebooks

| Notebook | Question | Verdict |
|---|---|---|
| `00-codes` | Are the lengths counted in bits those of messages that a decoder reads back? Does a gate on entropy depend on the size of the window? | Yes, and yes: no window of 128 random bytes is above 7.0 bits a byte. One prediction refuted: 15 types cost less than 0.5 bits a byte with no structure at all. |
| `01-acceptance` | Does it tell the format of a file that a description reads it? (rank 6 of the review) | No, as predicted: each of the 273 files is accepted by descriptions of other formats, the median file by 28. |
| `02-boundaries` | Do the statistics of neighbouring bytes find the fields? (rank 22) | No, as predicted: median F1 of 0.22 and 0.19 at the exact place, under the blind rule "a cut every 2 bytes" (0.36). |
| `03-description-against-compressors` | Does the true description shorten the file, with the files there are? (rank 7) | Not settled: the measure paid bytes several times. Asked again in `04`. |
| `04-each-byte-once` | The same, with each byte paid once and a code that may ignore the description | As predicted, after `03` was read: the data of 47 files of 220 is shorter, by 1.9 % at the median; with its own cost the description beats the null for 3 types of 101. |
| `05-what-follows` | What is it worth in bits that a value which follows from others need not be sent, with the writer as decoder? (ranks 1 and 7) | As predicted: the writer makes again 186 files of 186; a value follows in 185; the data of 116 files is shorter, against 41; with its own cost the description still beats the null for 2 types of 91. The claim pays, not the description. |
| `06-relations` | With one to five files, does a true relation gather enough bits to be believed, and how often does a false one, drawn by Monte Carlo, gather as much? (rank 9) | What the bits are counted against decides: by width, false claims pass 7000 times too often; by a code that learns from the same number and from the numbers of other formats, under the bound. That code accepts 175 of 275 true relations from one file, the rule of the brief 41. A margin of 4 bits leaves 10 % false, e-BH 4 %. Half of the stated relations are outside the family tried. |
| `07-claims-in-file` | With the candidates taken among all the fields of the file, does a true relation still pay for the choice, and do the claims that hold by accident in the same file stay under the bound? (what notebook 06 leaves open) | The choice is the cost that matters: 18 candidates at the median, and 42 % of the true relations accepted with one file, against 64 %; 31 % with a thousand candidates. The strongest claims that no description states are true ones, stated in another form. On a number that has one value, a true relation met once and a coincidence cannot be told by bits. |
| `08-price-of-a-claim` | Can a price learnt from the descriptions of other formats make the likely candidates of a number cheap enough, and what does it do to the relations that no description states? (what notebook 07 leaves open) | Yes: the choice costs a true relation 0.6 bit and not 4.8, and 68 % are accepted with one file, 81 % with all, against 42 % and 58 %. A rule written by hand does 8 points less. Among the claims that are possible for a number, the stated one is the most credible 97 times in 100. The law is blind where the descriptions are: it charges 5 bits more a relation they state in another form. |

## The instrument

Three codes. Each is held by a decoder in its tests, so that what is counted
is the size of a message:

- for a structure: first the stored form of the model, counted in bits; then
  a code fitted on the descriptions of the gallery, the family under test
  left out;
- for the data, given a structure: for each field, over all its occurrences,
  a universal code. What a relation gives costs nothing;
- for bytes with no structure, to compare with: 8 bits a byte, bytes by how
  often each comes, a context tree, and `xz` and `zstd` as references from
  outside.

## Theorems to check again

| | Theorem | Experiment | Measure |
|---|---|---|---|
| T1 | A code that can be decoded is a probability set beforehand (Kraft, 1949) | Each code of the instrument encodes and decodes the corpus | Files given back byte for byte; bits over the ideal length |
| T2 | On random bytes, a gain of K bits has a probability of 2^-K at most, however many structures are tried (Markov; Grünwald, 2007) | Every description of the gallery, and structures drawn at random, on random, encrypted and compressed files of the sizes of the corpus | Share of the files with a gain of K bits or more, for each K, against 2^-K |
| T3 | The bound holds when one looks after each file and stops at will (Ville, 1939) | The same, file after file, stopping at the best moment | Share of the runs that pass the threshold at any time |
| T4 | Gates alone cannot name a format; a cost in bits can (Gold, 1967; Horning, 1969) | Each file of the corpus, read by every description | How many accept it; whether its own costs the least: accuracy, mean reciprocal rank, confusion matrix |
| T5 | If the files are typical of the true format, no structure beats it by more than K bits, but with probability 2^-K (follows from T2) | Each true description against a hundred false ones at least: a field moved, two joined, one cut, a relation taken away, another byte order | Rank of the true one, probability that it costs less than a false one (AUC), margin in bits; with 1 to 5 files |
| T6 | An exact relation that saves w bits at each occurrence and costs c bits to state is established once m occurrences give m.w > c + K | The relations that the gallery states, and those that hold by chance | Precision and recall for each K; occurrences needed, predicted and measured |
| T7 | Two structures that the files make nearly as likely cannot be told apart by any method (Le Cam, 1973) | Which nodes of a description the files never exercise | The share that can be identified: a ceiling for any discovery |

## Hypotheses

- **H1, separation.** A file has two sorts of regularities: those of what
  wrote it, exact and with no exception, which the grammar states in few
  bits; and those of its data, statistical, which a universal code takes in
  with nothing stated. The format is the shortest description when the first
  sort alone may enter the structure. Refuted where a false structure costs
  clearly less than the true one.
- **H2, few files.** With one file the true description comes first for most
  formats; the curve from 1 to 5 files says how many are needed.
- **H3, exactness.** The relations of real files hold with no exception.
  Refuted by files that break their own format: exceptions then need a price.
- **H4, layers.** With a universal code for the data, a true layer wins by
  itself and a false one loses, with no rule of its own.
- **H5, a code that was learnt.** A code of structures fitted on the gallery
  ranks better than one that knows nothing, on families that it has not seen.
- **H6, writing.** Writing a file again with a value changed refuses false
  structures that the cost does not tell from the true one. Refuted if it
  refuses none: that gate then only finds faults of the program.
- **H7, calibration.** A claim with an evidence of K bits is false once in
  2^K at most.

## Metrics

- **How much is explained:** bits a byte; the share of the bits of the code
  with no structure that a structure saves (McFadden's pseudo-R²); the same
  against `xz` and `zstd`.
- **Evidence:** the log-likelihood ratio in bits, read as an e-value; AIC and
  BIC beside it.
- **Ranking:** first place, mean reciprocal rank, AUC, margin in bits.
- **Finding:** precision, recall and F1 for the bounds of fields and for
  relations; for two ways to cut one file, the adjusted Rand index and the
  variation of information.
- **Calibration:** reliability diagram, Brier score, expected calibration
  error.
- **How much data:** learning curves, by files and by occurrences.
- **Uncertainty:** Clopper-Pearson intervals for rates, bootstrap over files,
  a signed-rank test over formats between two ways.
- **Generalisation:** bits a byte on files that were kept out.

## A metric made for the problem (to confirm)

Proposed on 2026-12-26, not decided. A structure that is true says what
happens when a value changes; one that only compresses does not. Since a
description both reads and writes, this can be measured, with the true
description T of a known format and a candidate C:

- *completeness*: the share of the files that T writes after a change that
  C accepts;
- *soundness*: the share of the files that C writes after a change that T
  accepts, and that the real program of the format accepts where there is
  one;
- *regret*: the bits that C takes more than T on the files both accept;
- *what moves with what*: which fields of C change when one value of T
  does.

The hypothesis that goes with it: the cost in bits predicts this fidelity.
The review qualifies both. No theorem ties a description length to what
holds under a change without an assumption on causes; and a measure made by
changing one field of a real file is far more favourable than one made by
writing whole files (0.65 against 0.02 in one study of 2026), so both are to
be measured. They are ranks 11, 12 and 19 of the review.

## What a scorer gives, and how it is shown (to confirm)

Discussed on 2026-12-26. Decided there (brief, sections 1, 6 and 8): a
scorer with several criteria rather than a judge; a search gives candidates
and not one; what is shown shows only what is possible. All the rest of this
section is a proposal. What it takes from outside the review is from memory
and is to be read again at the source: the set of confidence of universal
inference, the version spaces, the scores that are proper.

- *The candidates* are the descriptions that are possible: each claim holds
  wherever it applies, and the writer makes the bytes again. One file that
  is damaged makes the true format impossible: to be said in what is given.
- *A score in bits* is what a candidate gains against the null, a sum over
  its claims; the null is a candidate like another, with nothing gained.
  Bits are the logarithmic score. An acceptance at a level is then a mark on
  the score, not a verdict.
- *Criteria proposed*, each kept apart: the bits gained on the files that
  are seen; the bits of the description itself; the bits gained on what was
  kept out; the share of the bytes that are explained; what holds under a
  change, where a reader of the format exists (the section above). With
  several, a candidate comes before another when it is at least as good on
  each: the order is partial, and what comes first is a front and not one
  candidate. To be measured first: whether the criteria tell different
  things on formats that are known.
- *A distance* between two candidates: the bits of the claims that one has
  and the other has not. The candidates within so many bits of the best are
  then a set around it; it is a ball only when the readings that are
  credible share their claims, and islands when they do not.
- *Three views of one object*: the bytes of a file, each claim shown with
  its credibility; the tree in which the islands join as the level goes
  down, which shows without distortion what a map in two dimensions would
  distort; the bits of ambiguity that are left, file after file.
- *No histogram in three dimensions*, asked on 2026-12-26: it counts
  candidates in boxes and loses which candidate is where, and its
  perspective hides values. For the tree of likelihood, a diagram in
  layers whose widths are the credibility; for several criteria, parallel
  axes with one line for each candidate, the front brought out; for what a
  search has left to do, the bits of ambiguity trial after trial.
- *Limits.* Only what a search explored can be shown, and what it did not
  explore is not thereby impossible. Two descriptions that say the same of
  every file there is are one point: an intervention or one more file tells
  them apart (notebook 07).

## Order

Done first, since they need the files and the true descriptions only:
notebooks 00 to 08. Next: whether the chance that the law gives a claim is
the rate at which it is true, and the set of the claims that are possible,
from the most credible (what notebook 08 leaves open); the truth of a claim
taken from the writer and not from the text of a description; what an
intervention tells of a number that has one value (what notebook 07
leaves open); the
null inputs, with the choice of the structure paid for (rank 2);
the census of constructs over the gallery and of the occurrences of each
rule (ranks 3 and 4); then what needs false structures made from true ones
(ranks 6 to 12). The questions of
`design/judge.md` wait for the results.
