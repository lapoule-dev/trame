//! What the scorer does with each thing that a description may say: every
//! construct of the model, and every node of an expression in every place
//! where one may stand.
//!
//! Each is a small description with files made for it. What the scorer does
//! with it is one of the cases of [`Is`], and the tables hold which.

use trame_cli::{Engine, Parser};
use trame_core::expr::Expr;
use trame_core::model::{Attr, Extent, Library, Size, Switch, What, known};
use trame_score::{Files, NoScore, Score, free_bits_parser, score, score_parser, score_where_read};
use trame_testing::lowering::library;
use trame_testing::model::{named, number, ty};

/// What the scorer does with something that a description says.
#[derive(Clone, Copy, Debug)]
enum Is {
    /// A rule uses it: the files cost fewer bits than under the same
    /// description with these words changed for those, which says the same
    /// without it, and fewer are left free.
    Fewer(&'static str, &'static str),
    /// It is paid without being used, or it says nothing: the files cost
    /// the same bits as under the same description with these words
    /// changed for those.
    Same(&'static str, &'static str),
    /// It is scored, and each byte is paid by a leaf that reads it.
    Scored,
    /// It is scored, and bytes are left to what no leaf paid, or leaves pay
    /// nothing: how many bytes no leaf paid, how many leaves were found
    /// with a byte that was paid, how many with bytes that are not in the
    /// file.
    Left(u64, u64, u64),
    /// The scorer has no rule for it, and stops: what it names holds these
    /// words.
    Stops(&'static str),
    /// It is not possible on the files: why holds these words.
    Refused(&'static str),
}
use Is::{Fewer, Left, Refused, Same, Scored, Stops};

/// The score of a description on files that are all seen.
fn scored(library: &Library, files: &[&[u8]]) -> Result<Score, NoScore> {
    let files = Files {
        seen: files,
        held: &[],
    };
    score(library, &files)
}

/// A description written as Kaitai writes one, named `t` when it does not
/// say its name.
fn described(text: &str) -> Library {
    match text.starts_with("meta:") {
        true => library(text),
        false => library(&format!("meta: {{id: t}}\n{text}")),
    }
}

/// What is left to what no leaf paid, and the leaves that pay nothing.
fn left(score: &Score) -> (u64, u64, u64) {
    (
        score.gaps.bytes,
        score.repeated_leaves,
        score.outside_leaves,
    )
}

/// Holds that every engine gives the score that the reference engine gave.
#[track_caller]
fn the_same_by_every_engine(name: &str, library: &Library, files: &[&[u8]], score: &Score) {
    let files = Files {
        seen: files,
        held: &[],
    };
    // Files may be left out, and none is: which are read is paid.
    let expected = score_where_read(library, &files).expect("a rule for everything");
    let expected = expected.score;
    assert_eq!(
        (&expected.fields, expected.data_bits),
        (&score.fields, score.data_bits),
        "{name}"
    );
    for engine in Engine::ALL {
        let parser = Parser::new(library, engine).expect("a parser");
        let partial = score_parser(&parser, &files).expect("a rule for everything");
        assert!(partial.not_read.is_empty(), "{name}: {engine:?}");
        assert_eq!(partial.score, expected, "{name}: {engine:?}");
    }
}

/// Holds that the scorer does this with a description on files.
#[track_caller]
fn holds(name: &str, text: &str, files: &[&[u8]], is: Is) {
    let library = described(text);
    let found = scored(&library, files);
    let other = |from: &str, to: &str| {
        assert!(text.contains(from), "{name}: `{from}` is not in it");
        let other = described(&text.replacen(from, to, 1));
        scored(&other, files).unwrap_or_else(|why| panic!("{name}, without: {why}"))
    };
    match (is, found) {
        (Stops(words), Err(NoScore::Unscored(why))) => {
            assert!(why.construct.contains(words), "{name}: {why}");
            assert!(why.at.starts_with("t"), "{name}: {why}");
        }
        (Refused(words), Err(NoScore::Impossible(why))) => {
            assert!(why.to_string().contains(words), "{name}: {why}");
        }
        (Stops(_) | Refused(_), Ok(_)) => panic!("{name}: it has a score"),
        (_, Err(why)) => panic!("{name}: {why}"),
        (Fewer(from, to), Ok(score)) => {
            let other = other(from, to);
            assert!(score.data_bits < other.data_bits, "{name}: {score:?}");
            let free = [&score, &other].map(|one| one.structure.free_bits);
            assert!(free[0] < free[1], "{name}: {free:?}");
            the_same_by_every_engine(name, &library, files, &score);
        }
        (Same(from, to), Ok(score)) => {
            let other = other(from, to);
            assert_eq!(score.data_bits, other.data_bits, "{name}");
            assert_eq!(score.structure, other.structure, "{name}");
            the_same_by_every_engine(name, &library, files, &score);
        }
        (Scored, Ok(score)) => {
            assert_eq!(left(&score), (0, 0, 0), "{name}");
            the_same_by_every_engine(name, &library, files, &score);
        }
        (Left(gaps, repeated, outside), Ok(score)) => {
            assert_eq!(left(&score), (gaps, repeated, outside), "{name}");
            the_same_by_every_engine(name, &library, files, &score);
        }
    }
}

/// Each construct of a description: its name, the description, files that
/// it reads, and what the scorer does with it.
#[rustfmt::skip]
const CONSTRUCTS: &[(&str, &str, &[&[u8]], Is)] = &[
    ("contents", "seq:\n  - {id: magic, contents: AB}\n  - {id: rest, size-eos: true}", &[b"AB\x01", b"AB\x02\x03"], Fewer("contents: AB", "size: 2")),
    ("contents under a repeat", "seq:\n  - {id: magic, contents: AB, repeat: expr, repeat-expr: 2}", &[b"ABAB", b"ABAB"], Fewer("contents: AB", "size: 2")),
    ("contents in a type used twice", "seq:\n  - {id: a, type: mark}\n  - {id: n, type: u1}\n  - {id: b, type: mark}\ntypes:\n  mark:\n    seq:\n      - {id: magic, contents: AB}", &[b"AB\x01AB", b"AB\x02AB"], Fewer("contents: AB", "size: 2")),
    ("contents in a type that a switch chooses", "seq:\n  - {id: tag, type: u1}\n  - id: body\n    type:\n      switch-on: tag\n      cases:\n        1: one\n        2: two\ntypes:\n  one:\n    seq:\n      - {id: magic, contents: AB}\n  two:\n    seq:\n      - {id: n, type: u2be}", &[b"\x01AB", b"\x02xy", b"\x01AB"], Fewer("contents: AB", "size: 2")),
    ("bytes of a size", "seq:\n  - {id: body, size: 2}", &[b"ab", b"cd"], Scored),
    ("bytes sized by a field", "seq:\n  - {id: n, type: u1}\n  - {id: body, size: n}", &[b"\x02ab", b"\x01c"], Scored),
    ("bytes to the end", "seq:\n  - {id: body, size-eos: true}", &[b"ab", b"c"], Scored),
    ("bytes to a terminator", "seq:\n  - {id: body, terminator: 0}\n  - {id: rest, size-eos: true}", &[b"ab\x00x", b"c\x00"], Left(2, 0, 0)),
    ("bytes to a terminator kept", "seq:\n  - {id: body, terminator: 0, include: true}\n  - {id: rest, size-eos: true}", &[b"ab\x00x", b"c\x00"], Scored),
    ("bytes to a terminator left", "seq:\n  - {id: body, terminator: 0, consume: false}\n  - {id: rest, size-eos: true}", &[b"ab\x00x", b"c\x00"], Scored),
    ("bytes to a terminator or the end", "seq:\n  - {id: body, terminator: 0, eos-error: false}", &[b"ab\x00", b"c"], Left(1, 0, 0)),
    ("bytes of a size cut at a terminator", "seq:\n  - {id: body, size: 4, terminator: 0}", &[b"ab\x00x", b"c\x00yz"], Scored),
    ("bytes of a size without their padding", "seq:\n  - {id: body, size: 4, pad-right: 0x20}", &[b"ab  ", b"c   "], Scored),
    ("text of a size", "seq:\n  - {id: s, type: str, size: 2, encoding: ASCII}", &[b"ab", b"cd"], Scored),
    ("text in UTF-8", "seq:\n  - {id: s, type: str, size: 2, encoding: UTF-8}", &[b"ab", b"\xc3\xa9"], Scored),
    ("text in UTF-16", "seq:\n  - {id: s, type: str, size: 4, encoding: UTF-16LE}", &[b"a\x00b\x00", b"c\x00d\x00"], Scored),
    ("text to a zero", "seq:\n  - {id: s, type: strz, encoding: ASCII}\n  - {id: rest, size-eos: true}", &[b"ab\x00x", b"c\x00"], Left(2, 0, 0)),
    ("a number", "seq:\n  - {id: n, type: u2be}", &[b"\x00\x01", b"\x00\x02"], Scored),
    ("a number with a sign", "seq:\n  - {id: n, type: s4le}", &[b"\xff\xff\xff\xff", b"\x02\x00\x00\x00"], Scored),
    ("a number of eight bytes", "seq:\n  - {id: n, type: u8le}", &[b"\xff\xff\xff\xff\xff\xff\xff\xff", b"\x02\x00\x00\x00\x00\x00\x00\x00"], Scored),
    ("a float of four bytes", "seq:\n  - {id: n, type: f4le}", &[b"\x00\x00\x80\x3f", b"\x00\x00\x00\x40"], Scored),
    ("a float of eight bytes", "seq:\n  - {id: n, type: f8be}", &[b"\x3f\xf0\x00\x00\x00\x00\x00\x00", b"\x40\x00\x00\x00\x00\x00\x00\x00"], Scored),
    ("a number in the order of its type", "meta: {id: t, endian: be}\nseq:\n  - {id: n, type: u2}", &[b"\x00\x01", b"\x00\x02"], Scored),
    ("an order chosen by a field that is not read yet", "meta:\n  id: t\n  endian:\n    switch-on: order\n    cases:\n      1: le\n      2: be\nseq:\n  - {id: order, type: u1}\n  - {id: n, type: u2}", &[b"\x01\x01\x00", b"\x02\x00\x01"], Refused("no parser")),
    ("bits", "seq:\n  - {id: high, type: b3}\n  - {id: low, type: b13}", &[b"\xa5\x80", b"\xa5\x00"], Scored),
    ("bits from the lowest", "meta: {id: t, bit-endian: le}\nseq:\n  - {id: high, type: b3}\n  - {id: low, type: b13}", &[b"\xa5\x80", b"\xa5\x00"], Scored),
    ("a truth of one bit", "seq:\n  - {id: flag, type: b1}\n  - {id: other, type: b7}", &[b"\x80", b"\x01"], Scored),
    ("a structure", "seq:\n  - {id: head, type: head}\n  - {id: rest, size-eos: true}\ntypes:\n  head:\n    seq:\n      - {id: n, type: u1}", &[b"\x01ab", b"\x02"], Scored),
    ("a structure of a size", "seq:\n  - {id: head, type: head, size: 2}\ntypes:\n  head:\n    seq:\n      - {id: n, type: u1}", &[b"\x01a", b"\x02b"], Left(2, 0, 0)),
    ("a structure to a terminator", "seq:\n  - {id: head, type: head, terminator: 0}\ntypes:\n  head:\n    seq:\n      - {id: n, type: u1}", &[b"\x01a\x00", b"\x02\x00"], Left(3, 0, 0)),
    ("a structure that is handed a value", "seq:\n  - {id: n, type: u1}\n  - {id: body, type: sub(n + 1)}\ntypes:\n  sub:\n    params:\n      - {id: len, type: u1}\n    seq:\n      - {id: body, size: len}", &[b"\x01ab", b"\x00c"], Scored),
    ("a structure whose parent is said", "seq:\n  - {id: n, type: u1}\n  - {id: mid, type: mid}\ntypes:\n  mid:\n    seq:\n      - {id: low, type: low, parent: _parent}\n  low:\n    seq:\n      - {id: body, size: _parent.n}", &[b"\x01a", b"\x02bc"], Scored),
    ("a type that a value chooses", "seq:\n  - {id: tag, type: u1}\n  - id: body\n    type:\n      switch-on: tag\n      cases:\n        1: one\n        _: two\ntypes:\n  one:\n    seq:\n      - {id: n, type: u1}\n  two:\n    seq:\n      - {id: n, type: u2be}", &[b"\x01\x07", b"\x02xy", b"\x01\x07"], Scored),
    ("a type that a value chooses in bytes of a size", "seq:\n  - {id: tag, type: u1}\n  - id: body\n    size: 2\n    type:\n      switch-on: tag\n      cases:\n        1: one\ntypes:\n  one:\n    seq:\n      - {id: n, type: u1}", &[b"\x01\x07z", b"\x02xy", b"\x01\x07z"], Left(2, 0, 0)),
    ("an enum on a field", "seq:\n  - {id: n, type: u1, enum: kind}\nenums:\n  kind:\n    1: one\n    2: two", &[b"\x01", b"\x02", b"\x03"], Same(", enum: kind", "")),
    ("valid: in-enum", "seq:\n  - {id: n, type: u1, enum: kind, valid: {in-enum: true}}\nenums:\n  kind:\n    1: one\n    2: two", &[b"\x01", b"\x02", b"\x01"], Fewer(", valid: {in-enum: true}", "")),
    ("valid: a constant", "seq:\n  - {id: n, type: u1, valid: 7}", &[b"\x07", b"\x07"], Fewer(", valid: 7", "")),
    ("valid: eq", "seq:\n  - {id: a, type: u1}\n  - {id: n, type: u1, valid: {eq: a + 1}}", &[b"\x07\x08", b"\x01\x02"], Fewer(", valid: {eq: a + 1}", "")),
    ("valid: eq on bytes", "seq:\n  - {id: n, size: 2, valid: {eq: '[65, 66]'}}", &[b"AB", b"AB"], Fewer(", valid: {eq: '[65, 66]'}", "")),
    ("valid: eq on text", "seq:\n  - {id: n, type: str, size: 2, encoding: ASCII, valid: {eq: '\"AB\"'}}", &[b"AB", b"AB"], Stops("`valid` on text")),
    ("valid: min", "seq:\n  - {id: n, type: u1, valid: {min: 250}}", &[b"\xfa", b"\xfb", b"\xfa"], Fewer(", valid: {min: 250}", "")),
    ("valid: max", "seq:\n  - {id: n, type: u1, valid: {max: 3}}", &[b"\x01", b"\x02", b"\x01"], Fewer(", valid: {max: 3}", "")),
    ("valid: min and max", "seq:\n  - {id: n, type: u1, valid: {min: 1, max: 2}}", &[b"\x01", b"\x02", b"\x01"], Fewer(", valid: {min: 1, max: 2}", "")),
    ("valid: any-of", "seq:\n  - {id: n, type: u1, valid: {any-of: [1, 2, 9]}}", &[b"\x01", b"\x02", b"\x01"], Fewer(", valid: {any-of: [1, 2, 9]}", "")),
    ("valid: expr", "seq:\n  - {id: n, type: u1, valid: {expr: _ % 2 == 1}}", &[b"\x01", b"\x03", b"\x01"], Stops("`valid/expr`")),
    ("repeat: expr", "seq:\n  - {id: n, type: u1}\n  - {id: all, type: u1, repeat: expr, repeat-expr: n}", &[b"\x02ab", b"\x01c"], Scored),
    ("repeat: eos", "seq:\n  - {id: all, type: u1, repeat: eos}", &[b"ab", b"c"], Scored),
    ("repeat: until", "seq:\n  - {id: all, type: u1, repeat: until, repeat-until: _ == 0}\n  - {id: rest, size-eos: true}", &[b"ab\x00x", b"c\x00"], Scored),
    ("repeat: structures", "seq:\n  - {id: all, type: pair, repeat: eos}\ntypes:\n  pair:\n    seq:\n      - {id: a, type: u1}\n      - {id: b, type: u1}", &[b"abcd", b"ef"], Scored),
    ("if", "seq:\n  - {id: n, type: u1}\n  - {id: more, type: u1, if: n == 1}\n  - {id: rest, size-eos: true}", &[b"\x01ab", b"\x00c"], Scored),
    ("an instance that is computed", "seq:\n  - {id: n, type: u1}\n  - {id: body, size: twice}\ninstances:\n  twice:\n    value: n * 2", &[b"\x01ab", b"\x00"], Scored),
    ("an instance that is computed under a condition", "seq:\n  - {id: n, type: u1}\ninstances:\n  twice:\n    value: n * 2\n    if: n > 0", &[b"\x01", b"\x00"], Scored),
    ("an instance at a position", "seq:\n  - {id: at, type: u1}\n  - {id: rest, size-eos: true}\ninstances:\n  far:\n    pos: at\n    type: u1", &[b"\x02ab", b"\x01c"], Stops("an instance that is read at a position")),
    ("an instance at a position that is asked for", "seq:\n  - {id: at, type: u1}\n  - {id: body, size: far}\n  - {id: rest, size-eos: true}\ninstances:\n  far:\n    pos: at\n    type: u1", &[b"\x02\x01\x01", b"\x01\x00"], Stops("an instance that is read at a position")),
    ("an instance in another stream", "seq:\n  - {id: at, type: u1}\n  - {id: sub, type: sub, size: 1}\n  - {id: rest, size-eos: true}\ntypes:\n  sub:\n    seq:\n      - {id: x, type: u1}\n    instances:\n      far:\n        io: _root._io\n        pos: _root.at\n        type: u1", &[b"\x02ab", b"\x01c"], Stops("an instance that is read in a stream")),
    ("an instance with no position", "seq:\n  - {id: n, type: u1}\ninstances:\n  next:\n    type: u1", &[b"\x01", b"\x02"], Stops("an instance that is read")),
    ("process: xor by a constant", "seq:\n  - {id: body, size: 2, process: xor(0x20)}", &[b"ab", b"cd"], Stops("`process: xor`")),
    ("process: xor by a constant, a structure", "seq:\n  - {id: body, size: 2, process: xor(0x20), type: pair}\ntypes:\n  pair:\n    seq:\n      - {id: a, type: u1}\n      - {id: b, type: u1}", &[b"ab", b"cd"], Stops("`process: xor`")),
    ("process: xor by a field", "seq:\n  - {id: key, type: u1}\n  - {id: body, size: 2, process: xor(key)}", &[b"\x20ab", b"\x01cd"], Stops("`process: xor`")),
    ("process: rol", "seq:\n  - {id: body, size: 2, process: rol(1)}", &[b"ab", b"cd"], Stops("`process: rol`")),
    ("process: ror", "seq:\n  - {id: body, size: 2, process: ror(1)}", &[b"ab", b"cd"], Stops("`process: ror`")),
    ("process: zlib", "seq:\n  - {id: body, size-eos: true, process: zlib}", &[b"\x78\x9c\x4b\x4c\x4a\x06\x00\x02\x4d\x01\x27", b"\x78\x9c\x4b\x4c\x4a\x06\x00\x02\x4d\x01\x27"], Stops("`process: zlib`")),
    ("relation: len", "seq:\n  - {id: n, type: u1, -relation: {len: body}}\n  - {id: body, size: n}\n  - {id: rest, size-eos: true}", &[b"\x02abx", b"\x01c"], Stops("a relation: a length")),
    ("relation: count", "seq:\n  - {id: n, type: u1, -relation: {count: all}}\n  - {id: all, type: u1, repeat: expr, repeat-expr: n}", &[b"\x02ab", b"\x01c"], Stops("a relation: a count")),
    ("relation: offset", "seq:\n  - {id: at, type: u1, -relation: {offset: body}}\n  - {id: pad, size: at - 1}\n  - {id: body, size-eos: true}", &[b"\x02ab", b"\x01c"], Stops("a relation: an offset")),
    ("relation: checksum", "seq:\n  - {id: body, size: 2}\n  - {id: sum, type: u4be, -relation: {checksum: crc32, field: body}}", &[b"ab\x9e\x83\x48\x6d", b"ab\x9e\x83\x48\x6d"], Stops("a relation: a checksum")),
    ("layers: hex", "seq:\n  - {id: body, size: 4, -layers: [hex]}", &[b"6162", b"6364"], Stops("a layer: hex")),
    ("layers: hex, a structure", "seq:\n  - {id: body, size: 4, type: pair, -layers: [hex]}\ntypes:\n  pair:\n    seq:\n      - {id: a, type: u1}\n      - {id: b, type: u1}", &[b"6162", b"6364"], Stops("a layer: hex")),
    ("layers: with what its encoder was told", "seq:\n  - {id: body, size: 4, type: pair, -layers: [{codec: base64, padding: true}]}\ntypes:\n  pair:\n    seq:\n      - {id: a, type: u1}\n      - {id: b, type: u1}", &[b"YWI=", b"Y2Q="], Stops("a layer: base64")),
    ("layers: chosen by a value", "seq:\n  - {id: how, type: u1}\n  - {id: body, size: 4, -layers: [{switch-on: how, cases: {0: none, 1: hex}}]}", &[b"\x016162", b"\x00abcd"], Stops("a layer that a value chooses")),
    ("joined", "seq:\n  - {id: parts, size: 2, repeat: eos}\ninstances:\n  all:\n    -join: parts\n    type: u4be", &[b"abcd", b"efgh"], Stops("an instance that is read")),
    ("bytes that nothing explains", "seq:\n  - {id: n, type: u1}\n  - {id: body, size: 2, -opaque: true}", &[b"\x01ab", b"\x02cd"], Same(", -opaque: true", "")),
    ("a type that nothing defines", "meta: {id: t, ks-opaque-types: true}\nseq:\n  - {id: body, type: elsewhere}", &[b"ab", b"cd"], Refused("no parser")),
    ("parameters on the first type", "meta: {id: t}\nparams:\n  - {id: len, type: u1}\nseq:\n  - {id: body, size: len}", &[b"ab", b"cd"], Refused("no parser")),
    ("a type that nothing reaches", "seq:\n  - {id: n, type: u1}\ntypes:\n  unused:\n    seq:\n      - {id: s, size: 2, process: rol(1)}", &[b"\x01", b"\x02"], Scored),
    ("a number in an order that a value chooses", "seq:\n  - {id: order, type: u1}\n  - {id: body, type: sub}\ntypes:\n  sub:\n    meta:\n      endian:\n        switch-on: _parent.order\n        cases:\n          1: le\n          2: be\n    seq:\n      - {id: n, type: u2}", &[b"\x01\x01\x00", b"\x02\x00\x01"], Scored),
    ("valid on each of a repeat", "seq:\n  - {id: all, type: u1, repeat: eos, valid: {max: 9}}", &[b"\x01\x02", b"\x03"], Fewer(", valid: {max: 9}", "")),
    ("valid eq on each of a repeat", "seq:\n  - {id: all, type: u1, repeat: eos, valid: {eq: _index}}", &[b"\x00\x01", b"\x00"], Stops("`valid/eq` with a name that is not a field read before")),
    ("text to a zero in UTF-16", "seq:\n  - {id: s, type: strz, encoding: UTF-16LE}\n  - {id: rest, size-eos: true}", &[b"a\x00\x00\x00x", b"\x00\x00"], Left(4, 0, 0)),
    ("an instance that some files are without", "seq:\n  - {id: at, type: u1}\n  - {id: rest, size-eos: true}\ninstances:\n  far:\n    pos: at\n    type: u2be", &[b"\x01abc", b"\x09ab"], Stops("an instance that is read")),
    ("an instance of a repeat", "seq:\n  - {id: rest, size-eos: true}\ninstances:\n  far:\n    pos: 0\n    type: u1\n    repeat: expr\n    repeat-expr: 2", &[b"abc", b"dab"], Stops("an instance that is read")),
    ("a relation that does not hold", "seq:\n  - {id: n, type: u1, -relation: {len: rest}}\n  - {id: rest, size-eos: true}", &[b"\x02ab", b"\x07c"], Stops("a relation: a length")),
    ("valid eq its own field", "seq:\n  - {id: n, type: u1, valid: {eq: n}}", &[b"\x02", b"\x07"], Stops("`valid/eq` with a name that is not a field read before")),
    ("valid eq an instance over the same bytes", "seq:\n  - {id: n, type: u1, valid: {eq: again}}\ninstances:\n  again:\n    pos: 0\n    type: u1", &[b"\x02", b"\x07"], Stops("`valid/eq` with a name that is not a field read before")),
    ("valid eq through an instance", "seq:\n  - {id: n, type: u1, valid: {eq: same - 1}}\ninstances:\n  same:\n    value: n + 1", &[b"\x02", b"\x07"], Stops("`valid/eq` with a name that is not a field read before")),
    ("valid on a float", "seq:\n  - {id: n, type: f4le, valid: {eq: 0.0}}", &[b"\x00\x00\x00\x00", b"\x00\x00\x00\x80"], Stops("`valid/eq` on a float")),
    ("valid eq on text that a zero cuts", "seq:\n  - {id: s, type: str, size: 4, terminator: 0, encoding: ASCII, valid: {eq: '\"ab\"'}}", &[b"ab\x00x", b"ab\x00y"], Stops("`valid` on text")),
    ("valid eq on text in UTF-16", "seq:\n  - {id: s, type: str, size: 4, encoding: UTF-16LE, valid: {eq: '\"ab\"'}}", &[b"a\x00b\x00", b"a\x00b\x00"], Stops("`valid` on text")),
    ("valid min on text", "seq:\n  - {id: s, type: str, size: 2, encoding: ASCII, valid: {min: '\"ab\"'}}", &[b"ab", b"ac"], Stops("`valid` on text")),
    ("valid any-of on bytes", "seq:\n  - {id: s, size: 2, valid: {any-of: ['[65, 66]', '[67, 68]']}}", &[b"AB", b"CD"], Stops("`valid/any-of`")),
    ("switch on a string", "seq:\n  - {id: tag, type: str, size: 1, encoding: ASCII}\n  - id: body\n    type:\n      switch-on: tag\n      cases:\n        '\"a\"': one\n        '\"b\"': two\ntypes:\n  one:\n    seq:\n      - {id: n, type: u1}\n  two:\n    seq:\n      - {id: n, type: u2be}", &[b"a\x07", b"bxy"], Scored),
    ("two cases of one type", "seq:\n  - {id: tag, type: u1}\n  - id: body\n    type:\n      switch-on: tag\n      cases:\n        1: u2be\n        2: u2be\n        3: u1", &[b"\x01ab", b"\x02ab", b"\x03a"], Scored),
    ("repeat of bytes of a size", "seq:\n  - {id: parts, size: 2, repeat: eos}", &[b"abcd", b"ef"], Scored),
];

#[test]
fn each_construct_is_held() {
    for (name, text, files, is) in CONSTRUCTS {
        holds(name, text, files, *is);
    }
}

/// Every file of four bytes at most, or as long as those of the table, made
/// of a few bytes: those of the files of the table and some that are near.
fn around(files: &[&[u8]]) -> Vec<Vec<u8>> {
    let mut bytes: Vec<u8> = files.concat();
    bytes.extend([0, 1, 2, 3]);
    bytes.sort_unstable();
    bytes.dedup();
    let of = |length: usize| bytes.len().pow(length as u32);
    let mut all = Vec::new();
    for length in 0..=5 {
        // Every one of the least, or as many of them as are gone through
        // in no more time.
        let step = of(length).div_ceil(2000);
        for mut number in (0..of(length)).step_by(step) {
            let mut file = Vec::new();
            for _ in 0..length {
                file.push(bytes[number % bytes.len()]);
                number /= bytes.len();
            }
            all.push(file);
        }
    }
    all.extend(files.iter().map(|file| file.to_vec()));
    all.sort_unstable();
    all.dedup();
    all
}

/// Under the code of what a description allows, the files of one length
/// that it reads share one at most, whatever the construct: and none costs
/// more than its bytes.
#[test]
fn the_files_that_each_construct_reads_share_one_at_most() {
    let mut held = 0;
    for (name, text, files, is) in CONSTRUCTS {
        if matches!(is, Stops(_) | Refused(_)) {
            continue;
        }
        let library = described(text);
        let parser = Parser::new(&library, Engine::Reference).expect("a parser");
        let all = around(files);
        let slices: Vec<&[u8]> = all.iter().map(|file| &file[..]).collect();
        let free = free_bits_parser(&parser, &slices).expect("a rule for everything");
        let mut shares = [0.0; 16];
        for (file, free) in all.iter().zip(free) {
            let Some(free) = free else { continue };
            assert!(free <= 8.0 * file.len() as f64 + 1e-9, "{name}: {file:?}");
            shares[file.len()] += (-free).exp2();
            held += 1;
        }
        assert!(
            shares.iter().all(|share| *share <= 1.0 + 1e-9),
            "{name}: {shares:?}"
        );
        assert!(shares.iter().any(|share| *share > 0.0), "{name}");
    }
    assert!(held > 10_000, "{held}");
}

/// An expression for each node that an expression has, which is worth 2
/// where the first field of the description, `a`, is 2. The node that it is
/// for is the one that the others hang from, or stand under.
const NODES: &[(&str, &str)] = &[
    ("Int", "2"),
    ("Float", "2.0.to_i"),
    ("Str", "\"ab\".length"),
    ("Bool", "true.to_i + 1"),
    ("Name", "a"),
    ("EnumLit", "kind::two.to_i"),
    ("Array", "[1, 2].size"),
    ("Unary", "-(-2)"),
    ("Binary", "a + 0"),
    ("Ternary", "a == 2 ? 2 : 3"),
    ("Member", "_root.a"),
    ("Call", "\"abc\".substring(0, 2).length"),
    ("Index", "[2, 3][0]"),
    ("Cast", "a.as<u1>"),
    ("SizeOf", "sizeof<u2>"),
    ("Interp", "f\"x{a}\".length"),
];

/// Each place where an expression may stand: its name, what follows the
/// first field in the sequence, what follows the sequence, and a file. `E`
/// is where the expression goes.
#[rustfmt::skip]
const PLACES: &[(&str, &str, &str, &[u8])] = &[
    ("size", "  - {id: body, size: 'E'}\n", "", b"\x02xy"),
    ("repeat-expr", "  - {id: body, type: u2be, repeat: expr, repeat-expr: 'E'}\n", "", b"\x02wxyz"),
    ("repeat-until", "  - {id: body, type: u1, repeat: until, repeat-until: '_ == (E)'}\n", "", b"\x02\x05\x02"),
    ("if", "  - {id: body, type: u1, if: '(E) == 2'}\n", "", b"\x02\x07"),
    ("switch-on", "  - id: body\n    type:\n      switch-on: 'E'\n      cases:\n        2: one\n", "types:\n  one:\n    seq:\n      - {id: n, type: u1}\n", b"\x02\x07"),
    ("case", "  - id: body\n    type:\n      switch-on: a\n      cases:\n        'E': one\n", "types:\n  one:\n    seq:\n      - {id: n, type: u1}\n", b"\x02\x07"),
    ("valid/eq", "  - {id: body, type: u1, valid: {eq: 'E'}}\n", "", b"\x02\x02"),
    ("valid/min", "  - {id: body, type: u1, valid: {min: 'E'}}\n", "", b"\x02\x05"),
    ("valid/max", "  - {id: body, type: u1, valid: {max: 'E'}}\n", "", b"\x02\x01"),
    ("valid/any-of", "  - {id: body, type: u1, valid: {any-of: ['E', 7]}}\n", "", b"\x02\x07"),
    ("valid/expr", "  - {id: body, type: u1, valid: {expr: '_ >= (E)'}}\n", "", b"\x02\x05"),
    ("instance/value", "  - {id: body, size: v}\n", "instances:\n  v:\n    value: 'E'\n", b"\x02xy"),
    ("instance/if", "  - {id: body, size: v}\n", "instances:\n  v:\n    value: 2\n    if: '(E) == 2'\n", b"\x02xy"),
    ("instance/pos", "  - {id: body, size: far}\n", "instances:\n  far:\n    pos: '(E) - 2'\n    type: u1\n", b"\x02xy"),
    ("argument", "  - {id: body, type: 'sub(E)'}\n", "types:\n  sub:\n    params:\n      - {id: n, type: u1}\n    seq:\n      - {id: body, size: n}\n", b"\x02xy"),
    ("process", "  - {id: body, size: 2, process: 'xor(E)'}\n", "", b"\x02xy"),
];

/// The description of a place, with an expression in it.
fn placed(seq: &str, after: &str, expr: &str) -> String {
    let fill = |text: &str| text.replace('E', expr);
    let kinds = "enums:\n  kind:\n    2: two\n";
    let first = "seq:\n  - {id: a, type: u1}\n";
    format!("{first}{}{}{kinds}", fill(seq), fill(after))
}

/// What the scorer does with a node of an expression in a place.
fn node_is(place: &str, node: &str) -> Is {
    match place {
        // The field is free when its expression is made of literals, of
        // the fields before it and of arithmetic on them.
        "valid/eq" => match node {
            "Int" | "Name" | "Unary" | "Binary" => Fewer(", valid: {eq: 'E'}", ""),
            _ => Stops("`valid/eq` with "),
        },
        // A bound or a value of a list is a constant, whatever its nodes
        // are: an expression that names something has no score.
        "valid/min" | "valid/max" | "valid/any-of" => match node {
            "Name" | "EnumLit" | "Binary" | "Ternary" | "Member" | "Cast" | "SizeOf" | "Interp" => {
                Stops("that is not a constant")
            }
            _ => Scored,
        },
        "valid/expr" => Stops("`valid/expr`"),
        "instance/pos" => Stops("an instance that is read at a position"),
        "process" => Stops("`process: xor`"),
        // Known: the run evaluates it, and nothing is paid for it.
        _ => Scored,
    }
}

#[test]
fn each_node_of_an_expression_is_held_in_each_place() {
    for (place, seq, after, file) in PLACES {
        for (node, expr) in NODES {
            let name = format!("{node} in {place}");
            let is = match node_is(place, node) {
                Fewer(from, to) => (from.replace('E', expr), to),
                Same(from, to) => (from.replace('E', expr), to),
                _ => (String::new(), ""),
            };
            let is = match (node_is(place, node), &is) {
                (Fewer(..), (from, to)) => Fewer(from.clone().leak(), to),
                (Same(..), (from, to)) => Same(from.clone().leak(), to),
                (other, _) => other,
            };
            holds(&name, &placed(seq, after, expr), &[file], is);
        }
    }
}

/// The stream that an instance is read from is an expression too: one that
/// is worth a stream.
#[test]
fn an_expression_that_is_a_stream_is_held() {
    let text = "seq:\n  - {id: at, type: u1}\n  - {id: sub, type: sub, size: 1}\n  - {id: rest, size-eos: true}\ntypes:\n  sub:\n    seq:\n      - {id: x, size: far}\n    instances:\n      far:\n        io: E\n        pos: 0\n        type: u1";
    for io in ["_root._io", "_parent._io", "_io"] {
        let name = format!("io: {io}");
        let stops = Stops("an instance that is read in a stream");
        holds(&name, &text.replace('E', io), &[b"\x01\x01b"], stops);
    }
}

/// A constant that is one case of a choice, beside bytes of which nothing
/// is said.
fn constant_as_a_case(case: What) -> Library {
    let choice = What::Switch(Switch {
        on: Expr::Name("tag".into()),
        cases: vec![(Some(Expr::Int(1)), case), (None, What::Bytes)],
    });
    let body = Attr {
        extent: Some(Extent::Sized {
            size: Size::Bytes(Expr::Int(2)),
            terminator: None,
            pad_right: None,
        }),
        ..named("body", choice)
    };
    Library::alone(ty("t", vec![named("tag", number("u1")), body]))
}

/// What the scorer has no rule for in a description, on these files.
#[track_caller]
fn stops(library: &Library, files: &[&[u8]]) -> String {
    match scored(library, files) {
        Err(NoScore::Unscored(why)) => why.construct,
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_no_description_of_kaitai_says_is_held() {
    // A constant as a case, beside bytes: nothing says which a leaf is.
    let files: [&[u8]; 3] = [b"\x01AB", b"\x02xy", b"\x01AB"];
    let constant = constant_as_a_case(What::Magic(b"AB".to_vec()));
    assert_eq!(
        stops(&constant, &files),
        "`contents` as a case of a `switch-on`"
    );
    assert!(scored(&constant_as_a_case(What::Bytes), &files).is_ok());
    // Lines, each to its end: the ends are bytes that no field has.
    let lines: [&[u8]; 2] = [b"ab\ncd\n", b"x\nyz"];
    let score = scored(&known::lines(), &lines).unwrap();
    assert_eq!(left(&score), (3, 0, 0));
    the_same_by_every_engine("lines", &known::lines(), &lines, &score);
    // Composites: a list after its count, of numbers and of texts.
    let lists: [&[u8]; 1] = [b"\x01\x00\x00\x00\x00\x07\x01\x00\x02\x00ab"];
    assert_eq!(stops(&known::lists(), &lists), "a relation: a count");
    // A structure of which a part is known, and the rest is bytes.
    let part: [&[u8]; 1] = [b"\x01\x00abcdefghijkl\x02\x00"];
    let score = scored(&known::part_known(), &part).unwrap();
    assert_eq!(left(&score), (0, 0, 0));
}

/// What the rules say of a description, without any file.
fn rule(text: &str) -> Result<(), String> {
    trame_score::ruled(&described(text)).map_err(|why| why.to_string())
}

#[test]
fn what_has_no_rule_is_named_with_the_field_where_it_stands() {
    // Everything here has a rule.
    let ruled = "seq:\n  - {id: magic, contents: AB}\n  - {id: n, type: u1, valid: 7}\n  - {id: m, type: u1, valid: {eq: n + 1}}\n  - {id: body, type: sub(n), repeat: expr, repeat-expr: n, if: n > 0}\n  - {id: rest, size-eos: true}\ntypes:\n  sub:\n    params:\n      - {id: len, type: u1}\n    seq:\n      - {id: body, size: len}\ninstances:\n  twice:\n    value: n * 2";
    assert_eq!(rule(ruled), Ok(()));
    // What is said without a rule, and where.
    let named = |text: &str, construct: &str, at: &str| {
        let why = rule(text).expect_err(construct);
        let words = format!("the scorer has no rule for {construct}, in {at}");
        assert_eq!(why, words, "{text}");
    };
    named(
        "seq:\n  - {id: a, type: u1}\n  - {id: n, type: u1, valid: {min: a}}",
        "`valid/min` that is not a constant",
        "t/n",
    );
    named(
        "seq:\n  - {id: n, type: u1, valid: {max: '\"a\"'}}",
        "`valid/max` that is not a whole number",
        "t/n",
    );
    named(
        "seq:\n  - {id: n, type: f4le, valid: {min: 1}}",
        "`valid/min` on a float",
        "t/n",
    );
    named(
        "seq:\n  - {id: n, type: u1, valid: {expr: _ > 1}}",
        "`valid/expr`",
        "t/n",
    );
    named(
        "seq:\n  - {id: a, type: sub}\ntypes:\n  sub:\n    seq:\n      - {id: s, size: 2, process: rol(1)}",
        "`process: rol`",
        "t::sub/s",
    );
    named(
        "seq:\n  - {id: n, type: u1}\ninstances:\n  far:\n    pos: 0\n    type: u1",
        "an instance that is read at a position (`pos`)",
        "t/far",
    );
    named(
        "seq:\n  - {id: a, type: u1}\n  - {id: n, type: u1, valid: {eq: 'a == 2 ? 2 : 3'}}",
        "`valid/eq` with a choice (`?:`)",
        "t/n",
    );
    named(
        "seq:\n  - {id: n, type: f4le, valid: {eq: 0.0}}",
        "`valid/eq` on a float",
        "t/n",
    );
    // A type that nothing reaches is not read, and says nothing.
    let unused = "seq:\n  - {id: n, type: u1}\ntypes:\n  unused:\n    seq:\n      - {id: s, size: 2, process: rol(1)}";
    assert_eq!(rule(unused), Ok(()));
    // A description without a parser is said to be impossible elsewhere.
    let unread = "seq:\n  - {id: n, type: u2}";
    assert_eq!(rule(unread), Ok(()));
}
