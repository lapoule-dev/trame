# Decisions

Every decision of the maintainer since the brief was first written, and the
section or the point that holds it. They were taken on 2026-12-22 when the row
gives no other date.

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
| Before the design of the judge, a stage of research: theorems checked again by experiment, hypotheses validated or refuted, on formats that exist and the DSL as it is; metrics from statistics and machine learning (2026-12-26) | 6, `research/README.md` |
| Before going further, recent scientific hypotheses from the theory of languages and from information theory are verified or refuted, in Jupyter; a review of the literature comes first (2026-12-26) | `research/README.md` |
| The judge gives four answers kept apart: gates, cost, acceptance, confidence. A search sees the first two alone (2026-12-26) | 6 |
| Rather than a judge, a scorer, with several criteria (2026-12-26) | 6 |
| A search gives candidates, not one candidate (2026-12-26) | 1, 8 |
| A search, whichever it is, uses the scores of the several criteria and their combination, with a criterion to stop or a system of optimisation, to select candidates and predict the tree of likelihood (2026-12-26) | 8 |
| What is shown of the candidates shows only what is possible: an impossible format is not shown (2026-12-26) | 1, 8, 8.0 |
| The cost that the judge gives is the size of a real message, not only a formula (2026-12-24) | 6.2 |
| Files and compiled formats are spread over machines, scatter-gather; discovery is distributed over processes and hosts; an operator for Kubernetes is wished for (2026-12-24) | 8.4 |
| A `process` written outside the description is accepted in Rust (2026-12-23) | point 84 |
| Once all of Kaitai is implemented, a demonstration: a selective reader of Parquet (2026-12-23) | 11.2 |
| Pull requests to Kaitai once all is finished and the judge is built and tested, without annotation of Claude (2026-12-24) | 11.4 |
| How a construct behaves is read from the documentation of Kaitai, its tests, then its code: read, not ported (2026-12-23) | 5.2 |
| What Kaitai implements and uses is implemented, documented or not (2026-12-23) | 5.2 |
| An opaque type is given as a function in Rust, as a `process` is (2026-12-23) | point 84 |
| A function in Rust is handed a structure as its data, as in the JSON, an array of them as their list, a stream as its bytes and the current position (2026-12-24) | point 106 |
| A text in JSON or YAML gives the data itself (2026-12-23) | 5.9 |
| The benchmark of the README gives the actual values, without writing JSON (2026-12-23) | 5.9 |
| The reading of Kaitai is finished first, with the benchmark on the values; then a pass over the optimised engine and its native kernels (2026-12-23) | 11.3 |
| The pass over the optimised engine aims at a batch of files of one format, extracted as fast as can be (2026-12-24) | 11.3 |
| Before what follows, the repository is refactored, in the order of point 113: less repetition, more productive for an agent, fewer tokens (2026-12-24) | 11.3, point 113 |
| `cargo-mutants` runs once every ten PRs, on the two engines only (2026-12-23) | `CLAUDE.md`, Tests |
| An instance that cannot be read is left out and told: the file matches | 5.2 |
| A codec is trame's own when measured faster, a proven crate otherwise, behind one interface | 5.6 |
| A composite takes types as parameters, in the model before the engines read composites | 5.7 |
| Kaitai's gallery and test suite are git submodules, pinned: nothing of them is copied | 5.2 |
| Every definition of those two repositories is read and lowered: the gate of step 2 | 5.2, 11.1 |
| The target for the brief is a tree, by subject (2026-12-24) | `BRIEF.md` |
| GitHub runs the checks on `main` alone (2026-12-24) | point 113 |
| The tests are refactored too: no duplicates, and properties held for inputs drawn at random (2026-12-24) | point 113 |
| The tests run with a crate made to run them faster, and are tagged (2026-12-24) | point 113 |
| No test rests on how fast the code runs: that depends on the machine (2026-12-24) | point 113 |
| The known formats are in one graph under any array of bytes, computed from their descriptions (2026-12-24) | `brief/formats.md` |
| A file that a format reads is read by all that is above it in the graph, and what a description checks at a position is followed (2026-12-24) | `brief/formats.md` |
| Kaitai is finished first, with floats, when a plan is compiled, the README and the demonstration on Parquet (2026-12-25) | 11.3 |
| A format that is known always runs compiled, and its compiled code is packaged in the app (2026-12-25) | 5.8 |
| The texts of the licences go with the formats that a build carries (2026-12-25) | 5.8 |
| The reader of Parquet is `trame parse` with the options of Parquet, and no command of its own (2026-12-25) | 11.2 |
| The README shows what the command prints for known formats and for Parquet (2026-12-25) | `README.md` |
| Lists, LZ4 and the encodings by differences of Parquet are read (2026-12-25) | 11.2 |
| `trame parse` prints every row of a format unless it is told otherwise (2026-12-25) | 11.2 |
| Writing files back is done now (2026-12-25) | 5.10 |
| The core of writing is independent of JSON (2026-12-25) | 5.10 |
| Writing is complete now: elements added and taken away, a file made from values, each field written from its value, JSON, YAML and Parquet written, the functions of `process` undone, checksums (2026-12-25) | 5.10 |
| Two engines write, as two read: one of reference and one compiled, equivalent to the one that reads (2026-12-25) | 5.10 |
| For every format, what is read can be made again, and that is checked (2026-12-25) | 5.10 |
| Nothing is done in silence, and what is written can be relied on (2026-12-25) | 5.10 |
| `trame parse` reads a file while it comes, as a capture of a network does, and the commands follow one another in a pipe (2026-12-25) | point 119 |
| Writing JSON, YAML or WAV far behind the parsers made for them is not acceptable, given the goal (2026-12-26) | 13 |
| What makes a format faster is general: a kernel may be for one shape of the grammar, and names no format (2026-12-26) | 13 |
| A format is expressed in the DSL, and it is the execution of the DSL that is optimised (2026-12-26) | 13 |
| Parquet goes through the DSL of trame, and so does the grammar of Thrift: no code specialised for a format (2026-12-26) | 13, 11.2, point 125 |
| It is checked regularly that what was asked for is implemented, and that work that was done is used again (2026-12-26) | `CLAUDE.md`, 11.5 |
| No work is put off to a later date any more: it goes on (2026-12-26) | 11.3 |
| A part of trame optimises plans: the search, after the judge, rests on it (2026-12-26) | 5.11 |
| The order: layers, then the optimiser of plans, then Parquet (2026-12-26) | 11.3 |
| The commands on the corpus become `trame corpus` (2026-12-26) | 10 |
| A first scorer with several criteria is worked out, with a first search (2026-12-26) | points 129, 130 |
| The scorer and the first search are written in Rust, not in Python (2026-12-26) | points 129, 130 |
| The first search is tried on sets of 1, 20 and 200 JPEG files, the Kaitai descriptions ignored while searching, and its result is shown (2026-12-26) | point 130 |
| What is shown holds the score of the Kaitai description of JPEG, as the baseline (2026-12-26) | point 130 |
| The files of the JPEG sets are correct JPEG files, and on 200 of them the prediction should be perfect (2026-12-26) | points 131, 134 |
| The same is tried on some 2000 IP packets, all very different, and what it takes to discover their format is done by generic algorithms (2026-12-26) | point 134 |
| A test tells whether the first bytes of JPEG are recognised: better so, but not compulsory (2026-12-26) | point 134 |
| The search advances on a battery of 50 generated formats and on the whole of what trame can describe (2026-12-26) | points 134, 135 |
| Layers and composite operators work in writing (2026-12-26) | 5.10 |
| JSON and YAML used as layers are read and written (2026-12-26) | 5.10 |
| The scorer covers every expression: one it does not handle makes the scorer fail, and the search (2026-12-26) | point 132 |
| Precision counts, and not only compression: a structure that 2000 packets agree on cannot be ignored (2026-12-26) | point 132 |
| The more a construction is repeated, from file to file or inside a file, the more it weighs; what cannot be the work of chance is scored high (2026-12-27) | point 132 |
| That principle is generic: JSON is an example of it (2026-12-27) | point 132 |
| The scorer is calibrated once every structure has its price: on many formats, the greatest score found is that of the closest to the true one (2026-12-27) | point 133 |
| A distance between file formats is built, better computed with files of the formats at hand (2026-12-27) | point 133 |
| The README says where the scorer stands and which hypotheses are to be shown (2026-12-27) | point 137 |
