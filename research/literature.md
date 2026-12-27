# What the literature says

- Date: 2026-12-26.
- A review made before the research stage, over five fields.
- Each statement keeps the level at which its source was read: paper, extract
  (automatic extraction, numbers not checked by eye), abstract, secondary.
  "Nothing found" means nothing in searches made in English. The thresholds of
  the hypotheses are ours, not values of the literature.

## What holds, and under what conditions

**Formal languages.** A class with every finite language and one infinite
language is not identifiable from positive examples ([Gold
1967](https://en.wikipedia.org/wiki/Language_identification_in_the_limit),
secondary); the description language is such a class (to confirm). Between two
nested languages, no number of examples guarantees naming the right one
([Kleinberg and Mullainathan 2024](https://arxiv.org/abs/2404.06757), paper).
Substitutable context-free languages need at most |P| well-chosen strings
([Clark and Eyraud 2007](https://jmlr.org/papers/v8/clark07a.html), paper).
Measured: where a two-part code fails on a toy language, the correct network
scores better: the search failed, not the criterion ([Lan
2022](https://arxiv.org/abs/2111.00600), paper). Contested: that the smallest
grammar is the structure; three real sequences have over 10^497 smallest
grammars each, which agree on 67 to 82 % of brackets ([Carrascosa
2011](https://www.mdpi.com/1999-4893/4/4/262), paper). Nothing found: a bound
on examples for structures prefixed by a length or reached by an offset; a
price for a relation.

**Information theory.** Under a simple null, a code fixed before the data gains
K bits with probability at most 2^-K, at any size ([Grünwald and Roos 2019, eq.
27](https://arxiv.org/abs/1908.08484), paper). Rates of two-part codes need
i.i.d. data, a countable class and a factor λ > 1 on the model code ([Barron
and Cover 1991](https://isl.stanford.edu/~cover/papers/transIT/1034barr.pdf),
paper); at λ = 1 no bound depends on resolvability alone ([Zhang 2006,
§4.4](https://arxiv.org/abs/math/0702653), paper). A shorter code is a better
fit only past a threshold ([Adriaans and Vitányi
2009](https://arxiv.org/abs/cs/0612095), paper). The split likelihood ratio is
valid at finite size for i.i.d. data ([Wasserman
2020](https://arxiv.org/abs/1912.11436), paper); e-BH keeps false discoveries
under αK0/K under any dependence ([Wang and Ramdas
2022](https://arxiv.org/abs/2009.02824), paper). Measured: a trained classifier
tells compressed from encrypted bytes at 86 % on 512 bytes ([De Gaspari
2020](https://arxiv.org/abs/2010.07754), paper). Contested: "gzip beats BERT";
corrected, KirundiNews falls from 0.905 to 0.858
([Opitz](https://arxiv.org/abs/2307.15002), paper). Nothing found: a theorem
for dependent occurrences inside one object.

**Data description languages.** Calc-regular languages express a length, not a
seek ([Grosch
2017](https://langsec.org/spw17/papers/grosch-taming-length-fiels.pdf), paper).
An exact inverse is proved only for non-malleable formats
([Vest](https://www.usenix.org/system/files/usenixsecurity25-cai-yi.pdf),
paper). Measured: the one system that scores inferred descriptions by
description length works on 16 text sources split into lines, and puts an
infinite cost on ranged integers ([Fisher
2008](https://www.cs.princeton.edu/~dpw/papers/learningpopl08-final.pdf),
paper); to generate valid files, parse-only templates needed size fields,
checksums and chunk order ([FormatFuzzer](https://arxiv.org/abs/2109.11277),
paper). Contested: 3 of 7 expert descriptions were wrong under differential
testing ([3DGen](https://arxiv.org/abs/2404.10362), paper). Nothing found: a
census of constructs over a large gallery; a tool with offsets, layers and a
tested round trip; inferred descriptions judged by code length, round trip or
mutation.

**Reverse engineering.** No theorem. Trace tools assume byte-aligned fields and
data neither compressed nor encrypted. Measured ([Chandler
2023](https://www.ndss-symposium.org/wp-content/uploads/2023-131-paper.pdf),
paper): a random slice passes for a length field with probability 3.84 % on one
message and 0.02 % on two, for 10 candidate slices, and 98 % on one message for
1,000 slices; on random bytes, two segmenters emit boundaries at rates 0.40 and
0.45. Contested: BinaryInferno reports F1 0.59 on 100 messages and gets 0.35 on
50 in [BinPRE](https://arxiv.org/pdf/2409.01994) (paper); BinPRE reports 0.86
and gets 0.39 in [SEMPRE](https://arxiv.org/pdf/2610.31844) (paper). Nothing
found: an evaluation at 1 to 5 samples; a format scored by writing files; a
public benchmark labelled per byte.

**Program synthesis, search, intervention.** A larger language can only hold
more programs that fit the examples and are wrong ([Padhi 2019, theorem
5](https://arxiv.org/abs/1905.07457), extract). A factorised representation has
infinitely many entangled equivalents with the same observed distribution
([Locatello 2019](https://arxiv.org/abs/1811.12359), paper); interventions
restore identifiability, up to permutation and recoding ([Moran and
Aragam](https://arxiv.org/abs/2504.11609), paper, in part). That the shortest
description is the causal one is a postulate ([Janzing and Schölkopf
2010](https://arxiv.org/abs/0804.3678), paper, in part). Measured: networks
with no held-out error leave the intended rule on 26 % of single edits
([Khanzadeh 2026](https://arxiv.org/abs/2609.32247), abstract). Contested:
pruned enumeration finds AlphaDev's sorting kernels in 2.4 s against 30 min
([Ullrich and
Hack](https://compilers.cs.uni-saarland.de/papers/ullrich_sorting_kernels.pdf),
extract). Nothing found: a theorem that the shortest consistent program is the
true one; an inferred format evaluated by cross-writing.

## What it says of the judge as it is drawn

**Factor of one on the cost of the structure: contradicted as a guarantee.**
Rate theorems need λ > 1 (Barron and Cover; Zhang), i.i.d. data and a fixed
class, so λ = 2 is not guaranteed either: hypothesis 8. The ledger of trials is
confirmed, if hypotheses and their code are fixed before the data (Grünwald and
Roos, §3.3; application to confirm).

**Fixed margin of 4 bits: qualified.** Read as a split likelihood ratio, the
rule tests one relation at level 1/16 (to confirm); measured entropy and
held-out records are confirmed. Over K candidate relations a fixed margin
bounds no false discovery rate: e-BH asks log2(K/α) bits for one true relation
(Wang and Ramdas). Occurrences in one file are dependent: no theorem found
covers that. Under about 3.3 bits of expected difference, no rule separates two
typings at 5 % error (Bretagnolle–Huber, secondary; figure to confirm): they
must come out undetermined.

**Acceptance by parsing: contradicted as a selector.** The language holds a
description that accepts everything and one that accepts only the files seen
(Gold; Padhi). The exact round trip is qualified: proved only for non-malleable
formats, so the gate must say what complement it stores. The mutation gate is
qualified: precision after regenerating one subtree was 0.65, against 0.02 by
whole generation ([Arefin 2026](https://arxiv.org/abs/2607.08959), paper).
Held-out files are an observation; cross-writing is the intervention, and
leaves a class of equivalent descriptions (to confirm).

**Neighbouring settings.** The threshold of 7.0 bits/byte is qualified: uniform
bytes average 6.55 on windows of 128 bytes (our simulation, seed 20261226,
2,000 windows; found again by `notebooks/00-codes`). "One `Opaque`, or a `Layer` when a
codec decodes" is confirmed (De Gaspari). The decoys of the oracle test lack
specialisations (to confirm). For search, enumeration guided by a prior is the
baseline to beat ([Orseau 2018](https://arxiv.org/abs/1811.10928), extract;
Ullrich and Hack; to confirm). Freezing the judge before search is confirmed by
reports of evaluator exploitation ([Georgiev
2025](https://arxiv.org/abs/2511.02864), secondary).

## To read at the source before citing

| Statement | Read as | To check |
|---|---|---|
| Gold 1967; Angluin 1980; Horning 1969 | secondary | originals |
| Chater and Vitányi's constant | paper, unreadable | the value |
| No hypercompression | eq. 27 read; 2007 book unread | the book |
| Theorem numbers: safe testing, e-BH, Grünwald–Langford, universal inference | arXiv versions | published versions |
| Bretagnolle–Huber | secondary | Tsybakov 2009, lemma 2.6 |
| Paninski, sample bound | abstract | constants |
| Delétang 2024 | paper | abstract against table 1 |
| EnCoD | paper, abstract | 86 % or 82 % |
| "gzip beats BERT" | blog posts | the authors' reply |
| Lan 2024; Abudy 2025; Delétang 2023; TreeVada; Crucio | extract | every number |
| Glade, original F1 | read off a chart | cite as estimates |
| XVADA on Crucio | preprint by competitors | no reply found |
| Charikar; bounds of Re-Pair and LZ78 | abstract, secondary | journal text |
| Lucas, table 5; NetPlier, table V | extract | column alignment |
| Kaitai gallery: 195 or 185 formats | documentation, secondary | recount |
| Mitra, 44 formats | our tally of a README | by eye |
| Branch Flipper | paper, in part | table and venue |
| Daedalus; EverParse3D; DFDL; Underwood and Laib | abstract, secondary | not established |
| Lens laws | from Miltner 2019 | Foster 2007; quotient lenses |
| Solomonoff 1978; FlashFill; Lake 2015; DCI, MIG, SAP; DreamCoder; Stitch; Angluin's bound | from memory | everything |
| Evaluator exploitation by AlphaEvolve | secondary | the passages |
| Causal hierarchy theorem | secondary | the chapter |
| Singh and Gulwani | secondary | the paper |
| Ullrich and Hack; "AlphaTensor is a dead end" | extract; Davis's assertion | venue; attribution |
| Ge 2025; Marty 2026; Khanzadeh 2026; Perry 2022 | abstract; three preprints | assumptions, bounds |
| LILO; Gideoni; Locatello; Suter | through a summarising tool | the numbers |
| ISLearn | secondary | false relations at small samples |
| SEMPRE; PVParser; Kuriyama 2026; Zetzsche 2026 | preprints, forthcoming | publication status |
| Small-window entropy; binomial bounds; 3.3 bits | ours | redo in a notebook |

## Hypotheses, in the order to test them

T is the true description, C a candidate. An intervention changes one field of
a parsed file and writes it again. P_int(C): share of files so written by C
that T accepts; R_int(C): the converse. FL, TI, RE, DD, SE name the working
notes of the review, one for each field, which are not in the repository;
SE-5.2/5.3 reads SE-5.2 and SE-5.3. Needs: F files, D true descriptions, W
writer, N null inputs.

| Rank | Hypothesis | Source | Prediction | Refuted if | Needs |
|---|---|---|---|---|---|
| 1 | **Writer consistent; exact rewrite needs a complement** (SE-5.1, DD-5/11) | [Naeem 2020](https://arxiv.org/abs/2002.09797) abstract; [Vest](https://www.usenix.org/system/files/usenixsecurity25-cai-yi.pdf) paper | P_int(T) = R_int(T) = 1; under half the files rewritten exactly with no stored complement | over 80 % with none | FDW |
| 2 | **No hypercompression on nulls** (TI-1/14) | [Grünwald and Roos 2019](https://arxiv.org/abs/1908.08484) paper | a structure beats one `Opaque` by K bits, costs paid, on at most 2^-K of nulls | more: a defect of the code | NFD, search |
| 3 | **Census of constructs** (DD-1/2/3/7/8, RE-5/6/16, FL-4.3/4.4) | [Lucas 2026](https://langsec.org/spw26/papers/lucas-70-years-of-parsing.pdf) paper | 80 % of descriptions need a length, 30 % a seek | seek under 10 % | DF |
| 4 | **Census of evidence** (FL-1.2/1.4/4.2, RE-14/27, SE-3.1) | [Clark and Eyraud 2007](https://jmlr.org/papers/v8/clark07a.html) paper | one file covers under 60 % of its description | one file covers most types | DF |
| 5 | **Ground truth, granularity** (RE-15/19/20/21/29, FL-4.1, SE-5.6, DD-10) | [AIFORE](https://www.usenix.org/system/files/usenixsecurity23-shi-ji.pdf), [3DGen](https://arxiv.org/abs/2404.10362) papers | a convention of granularity moves F1 by over 0.1 | all metrics agree | FDW, second description |
| 6 | **Parsing selects nothing** (FL-1.1, SE-1.1/2.3) | [Gold 1967](https://en.wikipedia.org/wiki/Language_identification_in_the_limit) secondary; [Padhi 2019](https://arxiv.org/abs/1905.07457) extract | a more general description parses every file, for all types | relaxations break parsing | FDW |
| 7 | **Is T an optimum of the two-part code?** (FL-2.1, RE-24, DD-14, SE-1.2/6.2) | [Lan 2022](https://arxiv.org/abs/2111.00600), [Fisher 2008](https://www.cs.princeton.edu/~dpw/papers/learningpopl08-final.pdf) papers | with one file, specialised headers beat T | T optimal with one file | FD |
| 8 | **Factor λ on the model cost** (TI-2/3) | [Barron and Cover 1991](https://isl.stanford.edu/~cover/papers/transIT/1034barr.pdf), [Zhang 2006](https://arxiv.org/abs/math/0702653) papers | with 2 files or fewer, λ = 1 picks structures that cost more held out than λ = 2 | λ = 1 as good | FD |
| 9 | **Relations: margin against e-BH** (FL-4.5, RE-7/17/26, TI-10/11/12/13) | [BinaryInferno](https://www.ndss-symposium.org/wp-content/uploads/2023-131-paper.pdf), [Wang and Ramdas 2022](https://arxiv.org/abs/2009.02824) papers | false discoveries under 0.05 with e-BH, above it with a margin of 4 bits | the margin holds 0.05 | FDN |
| 10 | **What is determinable** (TI-21) | [Le Cam](https://www.stat.cmu.edu/~siva/teaching/709/lec15.pdf) lecture notes; [Bretagnolle–Huber](https://en.wikipedia.org/wiki/Bretagnolle%E2%80%93Huber_inequality) secondary | n·KL between rival typings under 3.3 bits for most header fields at 5 files | most are determinable | FD |
| 11 | **Cross-writing** (SE-3.1/5.5/6.1/6.5, FL-1.3) | [Khanzadeh 2026](https://arxiv.org/abs/2609.32247) abstract; [Locatello 2019](https://arxiv.org/abs/1811.12359) paper | some near-optimal candidates disagree with T under intervention; regrouped free fields do not | none disagrees | FDW |
| 12 | **One-field mutation flatters** (SE-5.2/5.3, RE-22/23, DD-12) | [Arefin 2026](https://arxiv.org/abs/2607.08959) paper | precision after one changed field > after k fields > by whole generation | the three agree | FDW |
| 13 | **Entropy threshold, null regions** (TI-20, RE-12/28) | [De Gaspari 2020](https://arxiv.org/abs/2010.07754), [BinaryInferno](https://www.ndss-symposium.org/wp-content/uploads/2023-131-paper.pdf) papers | entropy at 7.0 tells compressed from encrypted under 70 % below 4 KiB | a fixed threshold separates | NFD |
| 14 | **Opaque code, dominant payloads** (FL-2.4/5.4, TI-7/8/9) | [Vereshchagin and Vitányi 2004](https://arxiv.org/abs/cs/0204037) paper | for media and archives, a stronger opaque code changes the cheapest structure | ranking independent of it | FD |
| 15 | **Code of the structure, proxies** (FL-2.2/2.3) | [Lan 2024](https://aclanthology.org/2024.acl-long.713) extract | a gallery-trained code changes the winner in over 10 % of comparisons | rankings stable | FD |
| 16 | **Misspecified column models** (TI-4/5/15/16) | [Grünwald and van Ommen 2017](https://arxiv.org/abs/1412.3730) paper, in part | a mixture of column models beats the best single one by over log2(models) + 10 bits | never by more than the naming bits | FD |
| 17 | **Shorter is not always better** (TI-6, FL-2.5) | [Adriaans and Vitányi 2009](https://arxiv.org/abs/cs/0612095) paper | small decreases of cost often lower agreement with T | agreement monotone in cost | FD, search |
| 18 | **Selection bias, variance** (RE-25, SE-2.5/3.5/5.4, FL-4.6) | [Gideoni 2026](https://arxiv.org/abs/2602.16805) paper | the gap between selection score and re-score grows with the candidates | no gap | FDW, search |
| 19 | **Measuring a judge by intervention** (SE-3.2/3.3/3.4/6.3/6.4) | [Suter 2019](https://arxiv.org/abs/1811.00007) paper; [Le Priol 2021](https://arxiv.org/abs/2005.09136) abstract | merged candidates lose disentanglement, split ones completeness; compression gain ranks otherwise | it ranks the same | FDW |
| 20 | **Declared relations, redundancy** (DD-4/6/9/13, SE-1.5) | [IPG](https://arxiv.org/abs/2304.04859), [FormatFuzzer](https://arxiv.org/abs/2109.11277) papers | relations shorten descriptions; an edit with relations recomputed re-parses in 90 % of formats | relational form longer | DFW |
| 21 | **Files independent given the description** (SE-4.1/4.2/4.3/4.4) | [Janzing and Schölkopf 2010](https://arxiv.org/abs/0804.3678) paper, in part | mutual information between the trees of two files, by a compressor, is lowest under T | no lower than opaque | FD |
| 22 | **Segmentation signals on files** (RE-1/2/3/4/8/9/10/11/18, FL-5.1/5.2/5.3, FL-6.1/6.2/6.3/6.4/6.5) | [NEMESYS](https://www.usenix.org/system/files/conference/woot18/woot18-paper-kleber.pdf), [Jin 2006](https://aclanthology.org/P06-2056.pdf), [Carrascosa 2011](https://www.mdpi.com/1999-4893/4/4/262) papers | bit congruence beats chance on big-endian integers only; grammar rules under 0.4 F1 | grammar rules beat fixed cuts | FDN |
| 23 | **Memorisation: transformed formats** (SE-2.4, RE-13, FL-3.5, TI-17) | [LLM-SRBench](https://arxiv.org/abs/2504.10415) abstract; [SEMPRE](https://arxiv.org/pdf/2610.31844) paper | a learnt proposer does worse on T' (fields reordered, byte order flipped) than on T; enumeration does not | equal rates | FDW, model |
| 24 | **Extrapolation of a learnt detector** (FL-3.1/3.2/3.3/3.4) | [Delétang 2023](https://arxiv.org/abs/2207.02098) extract; [Butoi 2025](https://proceedings.iclr.cc/paper_files/paper/2025/file/7256b2c07b6980aca382eb41606501c2-Paper-Conference.pdf) paper | over 95 % on counts of 1 to 40, a transformer under 70 % on 41 to 500 | flat across sizes | DW, model |
| 25 | **Search cost, rankings, library** (SE-1.3/1.4/2.1/2.2) | [Orseau 2018](https://arxiv.org/abs/1811.10928), [Ullrich and Hack](https://compilers.cs.uni-saarland.de/papers/ullrich_sorting_kernels.pdf) extracts | the ranking of search strategies changes with budget | one strategy dominates | DF, search |
| 26 | **Similarity by compression** (TI-18/19, RE-30) | [Cebrián 2005](https://www.intlpress.com/site/pub/files/_fulltext/journals/cis/2005/0005/0004/CIS-2005-0005-0004-a001.pdf), [FiFTy](https://arxiv.org/pdf/1908.06148) papers | compression distance groups file types no better than byte 4-grams | it does better | FD |
