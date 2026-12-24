# Learned proposer

After M10, search in the style of AlphaGo included.

## 12. Learned proposer (M10, not before)

Only if M5 and M6 are conclusive, and the benchmark holds at least 200
labelled instances outside the sealed set.

- **Model.** A byte-level tagger: for each byte, boundary / kind / role, plus
  candidate links between a field and the region it describes. Small enough
  to train on one rented GPU. Works on windows; files are longer than any
  context.
- **Training data.** The generator's labelled samples (unlimited), real files
  labelled through public descriptions, and later the structures the search
  itself validated on unlabelled files (self-training: search improves the
  model, the model speeds up search).
- **Use.** It seeds the initial population and proposes mutations, as one more
  engine. Loose coupling: the model proposes, the search then runs on its
  own. Exact relations stay with the exact engines.
- **Never.** It does not rank individuals and does not enter the judge. A
  next-byte model may later replace the order-0 code for `Opaque`, behind a
  flag, only if the oracle test improves with it.
- **Evaluation.** On format families absent from training, never on new files
  of known formats. Report the result with and without the model at equal
  compute.

An LLM as an additional proposer of blocks comes after this, under the same
rules, with every surprising gain audited for evaluator exploitation.

## 12.1 Search in the style of AlphaGo (after M10, to be refined)

The design leaves room for a search of the AlphaGo and AlphaZero family: a
tree search guided by learned functions and trained on its own games. This is
a direction, not yet a specification.

- **The game.** A state is a valid partial structure. The legal moves are the
  verified moves of section 8.0. A finished game is an individual, and its
  outcome is the judge's cost.
- **Policy.** It says which moves to try first. It replaces no check: a move
  is still verified before it is played.
- **Value.** It estimates the final cost of a partial structure and stands in
  for rollouts in the tree search. It steers; it does not judge. Acceptance
  and the final ranking use the judge's real costs.
- **Training.** Self-play on generated formats, then on structures the search
  validated on unlabelled files. The judge stays frozen: it is the rules of
  the game.
- **Needed now.** Nothing learned. Only that R1 is written against the game
  interface of section 8.2.
- **Evaluation.** As in 8.5 and above: equal compute, format families absent
  from training, with and without the networks, surprising gains audited.
  Budgets are counted in bytes evaluated, so the cost of running the networks
  is converted into that unit at a rate fixed before the comparison.
