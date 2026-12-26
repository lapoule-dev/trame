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
  read: writing is another matter, and came after (point 121);
- the name of a column, its index and the row group are parameters of
  the first type, given when the file is parsed. That makes the
  parameters of the first type part of trame, not of the extractor.

Decision of the maintainer (2026-12-25): the reader of Parquet is
`trame parse` itself, with the options of Parquet, and no command of its own.
What it prints is in the README.

```sh
trame parse --format parquet [--column NAME] [--column-index N] [--row-group N] FILE...
```

As built (2026-12-25), to confirm. It is a module of `crates/trame-cli`,
`parquet`, which the library gives too. Parquet is among the known formats of
every build, in place of `formats/parquet.ksy`, which gives its footer as
bytes; the machine code for its metadata is in the pack of a build that
has one, under the name `parquet/thrift_compact`, and is made at the start
otherwise: a small file takes 2 ms for the whole process against 12.

- Trame reads the metadata: `thrift_compact.ksy` describes a structure of
  the compact protocol of Thrift, which is what the footer and the header of
  each page are. The parser is compiled, as that of a known format.
- The selection is made from what the parser gives, not by the parameters
  of the first type: this departs from the reading above. A description that
  took the selection as parameters was built first, and gave the same
  values. It read each structure of the footer again for every value that it
  looked for by its number, and took 50 ms for a footer of 4.6 KB, where the
  structure read once, and looked up in Rust, takes 0.2 ms. What
  descriptions lack for this is a way to find the element of a list that has
  a given number.
- Of a file on disk, the footer and the chunks selected are read, and
  nothing else.
- Pages are decompressed by `trame-codec`, which now has Snappy (`snap`),
  and their values are read in Rust into one array for each column.
- One line for each file, `{"row_groups":[...]}`, as for any other format. The
  options are refused with another format, and `--engine` with this one.
- A row group is told by its position. A name and an index given together
  must be those of the same column.

- Everything is given by default. Columns in lists, LZ4 and the encodings by
  differences were added for that (2026-12-25, asked by the maintainer): one
  column that is not read refuses the file, unless others are selected.
- A column in lists gives, for each depth, which lists are there and where
  each ends, as Arrow does, and nested lists in JSON. The name of a group
  selects every column in it, so that `tags` stands for `tags.list.element`.
- `LZ4` is read as Hadoop writes it, or as a frame, or as one block: writers
  did the three under that name.

Refused by name: Brotli and LZO, the encoding ALP, levels in BIT_PACKED, which
nothing writes any more, encryption, a chunk kept in another file.

Tests hold it to the `parquet` crate: on tables drawn at random, written by
that crate, the values are the ones it reads, and what is not selected may
be spoilt without a change. The files of `apache/parquet-testing` (commit
dd09f35, not kept here) were read beside pyarrow 27.0.0 once: see the pull
request.

## Point 121. Writing Parquet (5.10)

As built (2026-12-26), to confirm. `parquet::write` gives a file from
columns, `parquet::change` a file again with other values and rows,
`parquet::from_lines` one from what `trame parse` prints.

```sh
trame write --format parquet --set PATH=VALUE... FILE
trame write --format parquet --from VALUES FILE
```

**A path** is `[ROW].COLUMN[I]`, a row under 0 being counted from the end, or
the path in what is printed, `row_groups[0].columns[1].values[2]`. `PATH=VALUE`
is a text; `PATH:=VALUE` is JSON, for a null or a list.

**A new file** has no codec, pages of version 1 of 1 MiB and 20,000 rows at
most, statistics and a page index, unless it is said otherwise. A column has a
dictionary when that is shorter, which is looked at once a quarter of its
values are seen. With `--from`, the file that is named gives the schema and how
each column is written.

**A changed file** has the columns that nothing changes in copied, byte for
byte. The others are written again in the way that they were. A row that is
added goes to the row group of the row that it stands before, and a row group
without a row left is taken out.

**Refused**: columns that do not agree with the schema or with one another,
values that a type or its meaning has no room for, a value changed twice or
in a row that is taken out, a null where the schema says that something is
there, a wrong page checksum in a column that is written again, an encrypted
file, a chunk kept in another file, a codec that is not written (Brotli, LZO).

**Told**: a number that is rounded, with both values; what a column that is
written again loses (Bloom filter, statistics of places, count of different
values, fields that nothing here knows); rows no longer said to be sorted;
what the footer says under names and that stays though rows come or go; a
wrong checksum in a column that is copied.

**Not told**: the text of a JSON, a BSON or an enum is not looked at, and a
changed file is still said to be made by its first writer.

Tests hold it to the `parquet` crate, which reads what is written, on tables
drawn at random. Once, with the 110 files of `apache/parquet-testing` (commit
dd09f35, not kept here): the 74 that are read were written in three ways,
changed, and made again from what is printed of them, and pyarrow 27.0.0 read
the same values wherever it reads the original right (see the pull request).
