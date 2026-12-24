# The demonstration on Parquet

A selective reader.

## 11.2 A demonstration: a selective reader of Parquet

Decision of the maintainer (2026-12-23): once all of Kaitai is implemented,
trame is used, as a demonstration, to build an extractor of Parquet files
that takes parameters. The name of a column, the index of a column and the
identifier of a row group are each optional, alone or together, and only the
data they select is extracted. It uses the tools that exist as much as
possible.

What this asks of trame, and what is missing, is in point 83.

## Point 83. The demonstration on Parquet (11.2)

Readings of the decision of
2026-12-23, to confirm:
- all of Kaitai is implemented, for this purpose, when it can be
  read: writing comes later (point 82);
- the name of a column, its index and the row group are parameters of
  the first type, given when the file is parsed. That makes the
  parameters of the first type part of trame, not of the extractor.

Looked for in the repository: no description of Parquet or of the
compact protocol of Thrift, which its metadata are written in; the
gallery has the variable-length integers (`vlq_base128_le`); no
Parquet file in the corpus. `trame-codec` has gzip, Zstandard and
LZ4, and no Snappy; a codec chosen by a value of the file is not
possible yet: it is step 4 of 11.1.
