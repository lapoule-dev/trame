# What awaits the maintainer

Decisions that nobody else can take.

## Point 1. Final list of enrichments

After the M0 report: the final list of enrichments, and trame's own
syntax for stored structures.

## Point 2. Store of the corpus

Which store holds the corpus, the list of real formats, and where each
file and its licence come from.

## Point 3. The `.ksy` export

Priority of the `.ksy` export against a native Rust parser generator.

## Point 4. Thresholds of the milestones

Confirmation of the milestone thresholds.

## Point 131. Files that are not of the format (8.0, point 130)

A candidate is possible when it reads every file seen. One file that is not
of the format is then enough to forbid the right description: the search
keeps only what that file allows too, which is close to nothing.

This is what the first 200 JPEG files showed. They came from the tests of
decoders, where some files are wrong on purpose: one was cut short and one
had bytes where the format has none. Because of these 2 files of 200, the
chain of segments of the format was never proposed.

**Decision of the maintainer (2026-12-26).** The files of the experiment are
correct JPEG files, and on 200 of them the prediction should be perfect. The
files were drawn again: the head of `corpus/jpeg.tsv` says what correct
means there.

**Still open, and not needed for now.** What a search does when some of the
files it is given are not of the format and nobody says which. Three ways,
none chosen:

1. nothing: the files are cleaned before a search, as now;
2. a description may leave files aside: each is then paid in full, as bytes
   with no structure, and is named with the result, and a bound says how
   many may be left;
3. a candidate has to read a share of the files only.

Proposed when the need comes: the second, as a file left aside costs its
bytes and is told.
