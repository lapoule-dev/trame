# Research before the judge

Decision of the maintainer (2026-12-26): a stage of research comes before the
design of the judge.

1. Theorems that exist are read again for our case, and checked again by
   experiment.
2. Hypotheses are stated, and each is validated or refuted.

Each time with formats that exist and with the language of descriptions as it
is. Metrics from statistics and from machine learning start being built here.

All that follows is a proposal, to confirm.

## Where it starts from

The direction that the research tests. It was discussed on 2026-12-26 and is
not decided: trame does not score structures, it tests hypotheses of format.
The judge is one code, fixed before any file is seen: the grammar for the
structure, a universal code for the data. Each claim, a field, a relation or
a layer, has an evidence in bits, and a theorem bounds how often a claim is
false, whatever the search did.

## Method

- An experiment is a file of this directory: the question, the theorem or the
  hypothesis, what is predicted and what would refute it, the files, the
  command with its seed and its budget, the result, and a verdict: holds,
  refuted, or not settled.
- What is predicted is committed before the run.
- The formats are split by family in two sets, as section 9 of the brief
  says. Research works on the first; the second stays sealed for the judge.
- What measures is an instrument and not the judge: it ranks nothing and
  refuses nothing. It is a crate of its own, `trame-lab`, with a command for
  each experiment.
- A rate has an interval, and a comparison between two ways has a test over
  the formats. No constant is set on the files that it is then measured on.
- A citation is from memory until its source was read: the file of the
  experiment says which it is.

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

## Order

The instrument in its first form; then T2 and T4, which need nothing else;
then T5 and T6, which need false structures made from true ones; then the
hypotheses. The questions of `design/judge.md` wait for the results.
