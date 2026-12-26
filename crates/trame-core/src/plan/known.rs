//! Plans written by hand for layouts and syntaxes that are known.
//!
//! They exercise the engines on real bytes: a binary layout driven by
//! lengths, a binary layout driven by markers, one driven by positions, an
//! encoding, two syntaxes and plain text. They are also the seed of the library that search will
//! draw from: recognising that a region is base64 or JSON is a plan like
//! any other.
//!
//! Each plan delimits; none of them decodes. They say which bytes are which
//! field and refuse what does not follow the layout.

use super::build::*;
use super::{ByteSet, Num, Op, Plan, Rule};
use crate::prim::Prim;

fn plan(fields: &[&str], rules: Vec<Rule>) -> Plan {
    Plan {
        rules,
        fields: fields.iter().map(|name| name.to_string()).collect(),
    }
}

fn rule(name: &str, params: usize, slots: usize, body: Op) -> Rule {
    Rule {
        name: name.into(),
        params,
        slots,
        body,
        gives: Vec::new(),
    }
}

const SPACE: ByteSet = ByteSet::of(b" ");
const DIGIT: ByteSet = ByteSet::span(b'0', b'9');

fn newline() -> Op {
    choice([lit(b"\r\n"), lit(b"\n")])
}

/// PNG: a signature, then chunks, each with a length, a type, data and a
/// checksum. The checksum is delimited, not verified.
pub fn png() -> Plan {
    const SIGNATURE: u32 = 0;
    const CHUNK: u32 = 1;
    const LENGTH: u32 = 2;
    const TYPE: u32 = 3;
    const DATA: u32 = 4;
    const CRC: u32 = 5;
    let file = seq([
        field(SIGNATURE, lit(b"\x89PNG\r\n\x1a\n")),
        many1(call(1, [])),
        end(),
    ]);
    let chunk = field(
        CHUNK,
        seq([
            field(LENGTH, keep(Prim::U32Be, 0)),
            field(TYPE, skip(4)),
            field(DATA, skip(slot(0))),
            field(CRC, prim(Prim::U32Be)),
        ]),
    );
    plan(
        &["signature", "chunk", "length", "type", "data", "crc"],
        vec![rule("png", 0, 0, file), rule("chunk", 0, 1, chunk)],
    )
}

/// RIFF, the container of WAV: a size that bounds everything after it, a
/// form type, then chunks padded to an even length.
pub fn riff() -> Plan {
    const SIZE: u32 = 0;
    const FORM: u32 = 1;
    const CHUNK: u32 = 2;
    const ID: u32 = 3;
    const DATA: u32 = 4;
    let file = seq([
        lit(b"RIFF"),
        field(SIZE, keep(Prim::U32Le, 0)),
        sub(slot(0), seq([field(FORM, skip(4)), many(call(1, []))])),
        end(),
    ]);
    let chunk = field(
        CHUNK,
        seq([
            field(ID, skip(4)),
            field(SIZE, keep(Prim::U32Le, 0)),
            field(DATA, skip(slot(0))),
            skip(slot(0) & 1),
        ]),
    );
    plan(
        &["size", "form", "chunk", "id", "data"],
        vec![rule("riff", 0, 1, file), rule("chunk", 0, 1, chunk)],
    )
}

/// JPEG: segments introduced by a marker. Most carry a length; the scan
/// that follows a start-of-scan segment has none and runs to the next
/// marker that is neither a stuffed `ff 00` nor a restart marker.
pub fn jpeg() -> Plan {
    const SOI: u32 = 0;
    const SEGMENT: u32 = 1;
    const MARKER: u32 = 2;
    const LENGTH: u32 = 3;
    const PAYLOAD: u32 = 4;
    const SCAN: u32 = 5;
    const EOI: u32 = 6;
    let restart = ByteSet::span(0xd0, 0xd7);
    let sized = || {
        seq([
            field(LENGTH, keep(Prim::U16Be, 1)),
            // The length counts itself: under 2, what is left to skip is
            // negative, and that fails.
            field(PAYLOAD, skip(slot(1) - 2)),
        ])
    };
    let scan = many(choice([
        bytes1(ByteSet::of(&[0xff]).inverted()),
        lit(&[0xff, 0x00]),
        seq([lit(&[0xff]), byte(restart)]),
    ]));
    let file = seq([
        field(SOI, lit(&[0xff, 0xd8])),
        many(call(1, [])),
        field(EOI, lit(&[0xff, 0xd9])),
        end(),
    ]);
    let segment = field(
        SEGMENT,
        seq([
            lit(&[0xff]),
            field(MARKER, keep(Prim::U8, 0)),
            switch(
                slot(0),
                [
                    case(0x01, seq([])),
                    cases(0xd0, 0xd7, seq([])),
                    cases(0xd8, 0xd9, fail()),
                    case(0xda, seq([sized(), field(SCAN, scan)])),
                    cases(0xc0, 0xfe, sized()),
                ],
            ),
        ]),
    );
    plan(
        &[
            "soi", "segment", "marker", "length", "payload", "scan", "eoi",
        ],
        vec![rule("jpeg", 0, 0, file), rule("segment", 0, 2, segment)],
    )
}

/// Base64 with the standard alphabet (RFC 4648), padded, on one line or
/// broken into lines. Whether the unused bits of a padded group are zero is
/// not checked.
pub fn base64() -> Plan {
    const GROUPS: u32 = 0;
    const PADDED: u32 = 1;
    let digit = ByteSet::span(b'A', b'Z')
        .and_span(b'a', b'z')
        .and_span(b'0', b'9')
        .and_bytes(b"+/");
    let group = seq([byte(digit), byte(digit), byte(digit), byte(digit)]);
    let padded = choice([
        seq([byte(digit), byte(digit), lit(b"==")]),
        seq([byte(digit), byte(digit), byte(digit), lit(b"=")]),
    ]);
    let file = seq([
        many(choice([field(GROUPS, many1(group)), newline()])),
        opt(field(PADDED, padded)),
        many(newline()),
        end(),
    ]);
    plan(&["groups", "padded"], vec![rule("base64", 0, 0, file)])
}

/// JSON (RFC 8259). Strings are delimited and their escapes checked; that
/// they hold valid UTF-8 is not.
pub fn json() -> Plan {
    const OBJECT: u32 = 0;
    const ARRAY: u32 = 1;
    const KEY: u32 = 2;
    const STRING: u32 = 3;
    const NUMBER: u32 = 4;
    const LITERAL: u32 = 5;
    const VALUE: usize = 1;
    const OBJECT_RULE: usize = 2;
    const ARRAY_RULE: usize = 3;
    const TEXT: usize = 4;
    let ws = || bytes(ByteSet::of(b" \t\n\r"));
    let hex = ByteSet::span(b'0', b'9')
        .and_span(b'a', b'f')
        .and_span(b'A', b'F');
    let plain = ByteSet::span(0x00, 0x1f).and_bytes(b"\"\\").inverted();
    let number = || {
        field(
            NUMBER,
            seq([
                opt(lit(b"-")),
                choice([
                    lit(b"0"),
                    seq([byte(ByteSet::span(b'1', b'9')), bytes(DIGIT)]),
                ]),
                opt(seq([lit(b"."), bytes1(DIGIT)])),
                opt(seq([
                    byte(ByteSet::of(b"eE")),
                    opt(byte(ByteSet::of(b"+-"))),
                    bytes1(DIGIT),
                ])),
            ]),
        )
    };
    let file = seq([ws(), call(VALUE, []), ws(), end()]);
    let value = switch(
        peek(0),
        [
            case(i64::from(b'{'), call(OBJECT_RULE, [])),
            case(i64::from(b'['), call(ARRAY_RULE, [])),
            case(i64::from(b'"'), field(STRING, call(TEXT, []))),
            case(i64::from(b'-'), number()),
            cases(i64::from(b'0'), i64::from(b'9'), number()),
            case(i64::from(b't'), field(LITERAL, lit(b"true"))),
            case(i64::from(b'f'), field(LITERAL, lit(b"false"))),
            case(i64::from(b'n'), field(LITERAL, lit(b"null"))),
        ],
    );
    let member = || {
        seq([
            field(KEY, call(TEXT, [])),
            ws(),
            lit(b":"),
            ws(),
            call(VALUE, []),
        ])
    };
    let object = field(
        OBJECT,
        seq([
            lit(b"{"),
            ws(),
            choice([
                lit(b"}"),
                seq([
                    member(),
                    many(seq([ws(), lit(b","), ws(), member()])),
                    ws(),
                    lit(b"}"),
                ]),
            ]),
        ]),
    );
    let array = field(
        ARRAY,
        seq([
            lit(b"["),
            ws(),
            choice([
                lit(b"]"),
                seq([
                    call(VALUE, []),
                    many(seq([ws(), lit(b","), ws(), call(VALUE, [])])),
                    ws(),
                    lit(b"]"),
                ]),
            ]),
        ]),
    );
    let escape = choice([
        byte(ByteSet::of(b"\"\\/bfnrt")),
        seq([lit(b"u"), byte(hex), byte(hex), byte(hex), byte(hex)]),
    ]);
    let text = seq([
        lit(b"\""),
        many(choice([bytes1(plain), seq([lit(b"\\"), escape])])),
        lit(b"\""),
    ]);
    plan(
        &["object", "array", "key", "string", "number", "literal"],
        vec![
            rule("json", 0, 0, file),
            rule("value", 0, 0, value),
            rule("object", 0, 0, object),
            rule("array", 0, 0, array),
            rule("text", 0, 0, text),
        ],
    )
}

/// A subset of YAML, the block style that emitters write: mappings and
/// sequences nested by indentation, plain and quoted scalars on one line,
/// comments, an optional `---`. A document may be one value alone. Of the
/// flow collections, only those that hold nothing are in it, `[]` and `{}`.
/// Block scalars, anchors and tags are outside it.
pub fn yaml() -> Plan {
    const MAP: u32 = 0;
    const SEQ: u32 = 1;
    const KEY: u32 = 2;
    const VALUE: u32 = 3;
    const ITEM: u32 = 4;
    const COMMENT: u32 = 5;
    const BLOCK: usize = 1;
    const MAP_RULE: usize = 2;
    const SEQ_RULE: usize = 3;
    const MAP_ENTRY: usize = 4;
    const SEQ_ENTRY: usize = 5;
    let line = ByteSet::of(b"\r\n").inverted();
    let word = ByteSet::of(b"\r\n ").inverted();
    let word_start = ByteSet::of(b"\r\n #").inverted();
    let eol = || choice([newline(), end()]);
    let after = || choice([byte(ByteSet::of(b" \r\n")), end()]);
    let comment = || field(COMMENT, seq([lit(b"#"), bytes(line)]));
    let trailing = || seq([bytes(SPACE), opt(comment())]);
    let blank = || seq([bytes(SPACE), opt(comment()), newline()]);
    let quoted = || {
        choice([
            seq([
                lit(b"'"),
                many(choice([
                    bytes1(ByteSet::of(b"'\r\n").inverted()),
                    lit(b"''"),
                ])),
                lit(b"'"),
            ]),
            seq([
                lit(b"\""),
                many(choice([
                    bytes1(ByteSet::of(b"\"\\\r\n").inverted()),
                    seq([lit(b"\\"), byte(line)]),
                ])),
                lit(b"\""),
            ]),
        ])
    };
    let plain = || {
        seq([
            not(byte(ByteSet::of(b"#'\"[]{}&*!|>%@`,"))),
            many1(choice([
                bytes1(word),
                seq([bytes1(SPACE), ahead(byte(word_start))]),
            ])),
        ])
    };
    let scalar = || choice([quoted(), plain()]);
    // A list or a mapping that holds nothing, or a scalar.
    let value = |id: u32| {
        choice([
            field(SEQ, seq([lit(b"["), bytes(SPACE), lit(b"]")])),
            field(MAP, seq([lit(b"{"), bytes(SPACE), lit(b"}")])),
            field(id, scalar()),
        ])
    };
    let key = || {
        choice([
            quoted(),
            seq([not(lit(b"\t")), bytes1(ByteSet::of(b"\r\n:#").inverted())]),
        ])
    };
    // Exactly as many spaces as the slot says.
    let indent = |slot_index: usize| seq([times(slot(slot_index), byte(SPACE)), not(byte(SPACE))]);
    // Slot 2 receives the indentation of the next line that is not blank.
    let measure = || {
        ahead(seq([
            many(blank()),
            set(1, super::Num::Pos),
            bytes(SPACE),
            set(2, super::Num::Pos - slot(1)),
        ]))
    };
    let lines = |entry: usize, indent_slot: usize| {
        let one = || seq([indent(indent_slot), call(entry, [slot(indent_slot)])]);
        (one(), many(choice([blank(), one()])))
    };

    // A document that is one value: no entry of a mapping or of a list, and no
    // line between two documents.
    let entry = || choice([lit(b"-"), lit(b"---"), lit(b"..."), seq([key(), lit(b":")])]);
    let alone = seq([
        many(blank()),
        not(seq([entry(), after()])),
        value(VALUE),
        trailing(),
        eol(),
    ]);
    let file = seq([
        many(blank()),
        opt(seq([lit(b"---"), bytes(SPACE), newline()])),
        choice([call(BLOCK, [num(0)]), alone]),
        many(blank()),
        trailing(),
        end(),
    ]);
    let block = choice([call(SEQ_RULE, [slot(0)]), call(MAP_RULE, [slot(0)])]);
    let (first, rest) = lines(MAP_ENTRY, 0);
    let map = field(MAP, seq([many(blank()), first, rest]));
    let (first, rest) = lines(SEQ_ENTRY, 0);
    let sequence = field(SEQ, seq([many(blank()), first, rest]));
    let map_entry = seq([
        field(KEY, key()),
        lit(b":"),
        choice([
            seq([bytes1(SPACE), value(VALUE), trailing(), eol()]),
            seq([
                trailing(),
                eol(),
                opt(seq([
                    measure(),
                    choice([
                        seq([check(slot(2).above(slot(0))), call(BLOCK, [slot(2)])]),
                        seq([check(slot(2).is(slot(0))), call(SEQ_RULE, [slot(0)])]),
                    ]),
                ])),
            ]),
        ]),
    ]);
    // After "- ", slot 2 is the column where the item starts: what an item
    // that is itself a mapping or a sequence is indented by.
    let (_, more_entries) = lines(MAP_ENTRY, 2);
    let (_, more_items) = lines(SEQ_ENTRY, 2);
    let seq_entry = seq([
        lit(b"-"),
        choice([
            seq([
                set(1, super::Num::Pos),
                bytes1(SPACE),
                set(2, slot(0) + 1 + (super::Num::Pos - slot(1))),
                choice([
                    seq([
                        ahead(seq([lit(b"-"), after()])),
                        field(SEQ, seq([call(SEQ_ENTRY, [slot(2)]), more_items])),
                    ]),
                    seq([
                        ahead(seq([key(), lit(b":"), after()])),
                        field(MAP, seq([call(MAP_ENTRY, [slot(2)]), more_entries])),
                    ]),
                    seq([value(ITEM), trailing(), eol()]),
                ]),
            ]),
            seq([
                trailing(),
                eol(),
                opt(seq([
                    measure(),
                    check(slot(2).above(slot(0))),
                    call(BLOCK, [slot(2)]),
                ])),
            ]),
        ]),
    ]);
    plan(
        &["map", "seq", "key", "value", "item", "comment"],
        vec![
            rule("yaml", 0, 0, file),
            rule("block", 1, 1, block),
            rule("map", 1, 1, map),
            rule("seq", 1, 1, sequence),
            rule("map entry", 1, 3, map_entry),
            rule("seq entry", 1, 3, seq_entry),
        ],
    )
}

/// ZIP, read as it is meant to be: from its end. The last record says where
/// the directory is, and each entry of the directory says where its member
/// starts. Members are delimited, not unpacked.
///
/// A file with a comment after its last record, or one in the 64-bit
/// layout, is not matched.
pub fn zip() -> Plan {
    const LAST: u32 = 0;
    const COUNT: u32 = 1;
    const DIRECTORY: u32 = 2;
    const ENTRY: u32 = 3;
    const NAME: u32 = 4;
    const MEMBER: u32 = 5;
    const DATA: u32 = 6;
    // Slots of the file: its length, the number of entries, the size of
    // the directory and where it starts.
    let last = seq([
        lit(b"PK\x05\x06"),
        // Which disk this is, which one holds the directory, and how many
        // entries are on this one.
        skip(6),
        field(COUNT, keep(Prim::U16Le, 1)),
        keep(Prim::U32Le, 2),
        keep(Prim::U32Le, 3),
        // No comment.
        lit(b"\0\0"),
        end(),
    ]);
    let entries = seq([times(slot(1), call(1, [slot(0)])), end()]);
    let file = seq([
        set(0, Num::Pos + Num::Left),
        at(slot(0) - 22, slot(0), field(LAST, last)),
        at(slot(3), slot(3) + slot(2), field(DIRECTORY, entries)),
        skip(Num::Left),
    ]);
    // Slots of an entry: the length of the file, the packed size of the
    // member, the lengths of its name, of its extra field and of its
    // comment, and where the member starts.
    let entry = field(
        ENTRY,
        seq([
            lit(b"PK\x01\x02"),
            // Versions, flags, method, time, date and checksum.
            skip(16),
            keep(Prim::U32Le, 1),
            // The size once unpacked.
            skip(4),
            keep(Prim::U16Le, 2),
            keep(Prim::U16Le, 3),
            keep(Prim::U16Le, 4),
            // Disk and attributes.
            skip(8),
            keep(Prim::U32Le, 5),
            field(NAME, skip(slot(2))),
            skip(slot(3) + slot(4)),
            at(slot(5), slot(0), call(2, [slot(1)])),
        ]),
    );
    // Slots of a member: its packed size, as its entry says it, then the
    // lengths of its name and of its extra field.
    let member = field(
        MEMBER,
        seq([
            lit(b"PK\x03\x04"),
            // Version, flags, method, time, date, checksum and both sizes.
            skip(22),
            keep(Prim::U16Le, 1),
            keep(Prim::U16Le, 2),
            field(NAME, skip(slot(1))),
            skip(slot(2)),
            field(DATA, skip(slot(0))),
        ]),
    );
    plan(
        &[
            "last",
            "count",
            "directory",
            "entry",
            "name",
            "member",
            "data",
        ],
        vec![
            rule("zip", 0, 4, file),
            rule("entry", 1, 6, entry),
            rule("member", 1, 3, member),
        ],
    )
}

/// Lines of printable ASCII, ended by a line feed with or without a
/// carriage return. The last line may lack its end.
pub fn ascii_lines() -> Plan {
    const LINE: u32 = 0;
    let text = ByteSet::span(0x20, 0x7e).and_bytes(b"\t");
    let file = seq([
        many(seq([field(LINE, bytes(text)), newline()])),
        opt(field(LINE, bytes1(text))),
        end(),
    ]);
    plan(&["line"], vec![rule("lines", 0, 0, file)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Error, MAX_DEPTH, Parsed, run as run_plan};

    const PNG: &[u8] = include_bytes!("../../tests/data/tiny.png");
    const WAV: &[u8] = include_bytes!("../../tests/data/tiny.wav");
    const JPEG: &[u8] = include_bytes!("../../tests/data/tiny.jpg");
    const BASE64: &[u8] = include_bytes!("../../tests/data/tiny.png.b64");
    const JSON: &[u8] = include_bytes!("../../tests/data/sample.json");
    const COMPACT_JSON: &[u8] = include_bytes!("../../tests/data/compact.json");
    const YAML: &[u8] = include_bytes!("../../tests/data/sample.yaml");
    const LICENCE: &[u8] = include_bytes!("../../../../LICENSE");
    const ZIP: &[u8] = include_bytes!("../../tests/data/tiny.zip");

    fn parse(plan: &Plan, input: &[u8]) -> Option<Parsed> {
        run_plan(plan, input).unwrap()
    }

    fn matches(plan: &Plan, input: &[u8]) -> bool {
        parse(plan, input).is_some_and(|parsed| parsed.end == input.len())
    }

    /// The bytes of every span of one field, in order.
    fn field_bytes<'a>(plan: &Plan, input: &'a [u8], name: &str) -> Vec<&'a [u8]> {
        let field = plan
            .fields
            .iter()
            .position(|field| field == name)
            .expect("no such field") as u32;
        let parsed = parse(plan, input).expect("no match");
        let of_field = parsed.spans.iter().filter(|span| span.field == field);
        of_field
            .map(|span| &input[span.start as usize..span.end as usize])
            .collect()
    }

    fn texts<'a>(plan: &Plan, input: &'a [u8], name: &str) -> Vec<&'a str> {
        let bytes = field_bytes(plan, input, name);
        bytes
            .into_iter()
            .map(|bytes| std::str::from_utf8(bytes).unwrap())
            .collect()
    }

    /// Lengths of the beginnings of `input` that the plan matches whole.
    fn matching_prefixes(plan: &Plan, input: &[u8]) -> Vec<usize> {
        (0..=input.len())
            .filter(|&len| matches(plan, &input[..len]))
            .collect()
    }

    #[test]
    fn every_plan_passes_the_check() {
        for plan in [
            png(),
            riff(),
            jpeg(),
            base64(),
            json(),
            yaml(),
            ascii_lines(),
            zip(),
        ] {
            assert_eq!(plan.check(), Ok(()), "{}", plan.rules[0].name);
        }
    }

    #[test]
    fn every_plan_stops_at_the_same_place_without_its_fields() {
        let plans = [
            png(),
            riff(),
            jpeg(),
            base64(),
            json(),
            yaml(),
            ascii_lines(),
            zip(),
        ];
        let samples = [
            PNG,
            WAV,
            JPEG,
            BASE64,
            JSON,
            COMPACT_JSON,
            YAML,
            LICENCE,
            ZIP,
        ];
        let mut matched = 0;
        for plan in &plans {
            let name = &plan.rules[0].name;
            let bare = plan.bare();
            assert_eq!(bare.check(), Ok(()), "{name}");
            for (index, sample) in samples.iter().enumerate() {
                let with = parse(plan, sample);
                let without = parse(&bare, sample);
                let end = with.as_ref().map(|parsed| parsed.end);
                let nothing = Parsed {
                    end: end.unwrap_or(0),
                    spans: Vec::new(),
                    streams: Vec::new(),
                };
                assert_eq!(without, end.map(|_| nothing), "{name} on sample {index}");
                // Every plan here records fields in the file it matches.
                matched += usize::from(with.is_some_and(|parsed| !parsed.spans.is_empty()));
            }
        }
        assert!(matched >= plans.len(), "{matched}");
    }

    #[test]
    fn every_plan_says_where_the_file_ends() {
        let samples = [
            (png(), PNG),
            (riff(), WAV),
            (jpeg(), JPEG),
            (base64(), BASE64),
            (json(), JSON),
            (yaml(), YAML),
            (ascii_lines(), LICENCE),
            (zip(), ZIP),
        ];
        for (plan, sample) in samples {
            let name = &plan.rules[0].name;
            let end = parse(&plan, sample).map(|parsed| parsed.end);
            assert_eq!(end, Some(sample.len()), "{name}");
            // One byte more that continues none of them: the plan itself
            // refuses, it does not stop early and leave the byte unread.
            for junk in [0x00, 0xff] {
                let longer = [sample, &[junk]].concat();
                assert_eq!(parse(&plan, &longer), None, "{name} then {junk:#04x}");
            }
        }
    }

    #[test]
    fn a_real_png_is_cut_into_its_chunks() {
        let plan = png();
        assert_eq!(texts(&plan, PNG, "type"), ["IHDR", "IDAT", "IEND"]);
        let sizes: Vec<usize> = field_bytes(&plan, PNG, "data")
            .iter()
            .map(|data| data.len())
            .collect();
        assert_eq!(sizes, [13, 28, 0]);
        assert_eq!(field_bytes(&plan, PNG, "crc")[0], [0x12, 0x16, 0xf1, 0x4d]);
        assert_eq!(field_bytes(&plan, PNG, "signature"), [&PNG[..8]]);
        let parsed = parse(&plan, PNG).unwrap();
        let chunks: Vec<_> = parsed
            .spans
            .iter()
            .filter(|span| span.field == 1)
            .map(|span| (span.start, span.end))
            .collect();
        assert_eq!(chunks, [(8, 33), (33, 73), (73, 85)]);
        // A file cut short matches only where a chunk ends.
        assert_eq!(matching_prefixes(&plan, PNG), [33, 73, 85]);
        let mut wrong = PNG.to_vec();
        wrong[1] = b'p';
        assert!(!matches(&plan, &wrong));
        wrong = [PNG, b"\0"].concat();
        assert!(!matches(&plan, &wrong));
    }

    #[test]
    fn a_real_zip_is_read_from_its_end() {
        let plan = zip();
        // The name in each entry of the directory, then in its member.
        let names = ["hello.txt", "hello.txt", "dir/rows.bin", "dir/rows.bin"];
        assert_eq!(texts(&plan, ZIP, "name"), names);
        let data = field_bytes(&plan, ZIP, "data");
        assert_eq!(data[0], b"hello, trame\n");
        // The second member is packed: 160 bytes in 25. An extra field
        // stands between its name and them.
        assert_eq!(data[1], &ZIP[100..125]);
        assert_eq!(field_bytes(&plan, ZIP, "count"), [[2, 0]]);
        // The fields in the order they are found, each with how many it
        // holds: a member is inside its entry and nowhere near it.
        let parsed = parse(&plan, ZIP).unwrap();
        let name = |span: &crate::plan::Span| plan.fields[span.field as usize].as_str();
        let found: Vec<_> = parsed
            .spans
            .iter()
            .map(|span| (name(span), span.start, span.end, span.inside))
            .collect();
        let expected = [
            ("last", 248, 270, 1),
            ("count", 258, 260, 0),
            ("directory", 125, 248, 10),
            ("entry", 125, 180, 4),
            ("name", 171, 180, 0),
            ("member", 0, 52, 2),
            ("name", 30, 39, 0),
            ("data", 39, 52, 0),
            // This entry has an extra field of 6 bytes and a comment of 4
            // after its name, and its member the same extra field.
            ("entry", 180, 248, 4),
            ("name", 226, 238, 0),
            ("member", 52, 125, 2),
            ("name", 82, 94, 0),
            ("data", 100, 125, 0),
        ];
        assert_eq!(found, expected);
        assert_eq!(parsed.end, ZIP.len());
        // Nothing shorter has its last record where the file ends.
        assert_eq!(matching_prefixes(&plan, ZIP), [ZIP.len()]);

        // A position that is not in the file is a file that does not match.
        let with = |at: usize, bytes: &[u8]| {
            let mut wrong = ZIP.to_vec();
            wrong[at..at + bytes.len()].copy_from_slice(bytes);
            wrong
        };
        // Where the directory starts: past the end, then at the end, where
        // its size no longer fits.
        assert!(!matches(&plan, &with(264, &[0xff; 4])));
        assert!(!matches(&plan, &with(264, &[14, 1, 0, 0])));
        // The size of the directory: one byte short of its entries, and
        // one byte more than they take.
        assert!(!matches(&plan, &with(260, &[122, 0, 0, 0])));
        assert!(!matches(&plan, &with(260, &[124, 0, 0, 0])));
        // Where a member starts: past the end, and somewhere that is not
        // the start of a member.
        assert!(!matches(&plan, &with(167, &[0xff; 4])));
        assert!(!matches(&plan, &with(167, &[1, 0, 0, 0])));
        // The packed size of the second member, which would run past the
        // end of the file.
        assert!(!matches(&plan, &with(200, &[200, 0, 0, 0])));
        // One entry more than the directory holds.
        assert!(!matches(&plan, &with(258, &[3, 0])));
        // With one entry fewer the directory is not used up.
        assert!(!matches(&plan, &with(258, &[1, 0])));
    }

    #[test]
    fn a_real_wav_is_cut_into_its_chunks() {
        let plan = riff();
        assert_eq!(texts(&plan, WAV, "form"), ["WAVE"]);
        assert_eq!(texts(&plan, WAV, "id"), ["fmt ", "data"]);
        let sizes: Vec<usize> = field_bytes(&plan, WAV, "data")
            .iter()
            .map(|data| data.len())
            .collect();
        assert_eq!(sizes, [16, 16]);
        assert_eq!(matching_prefixes(&plan, WAV), [WAV.len()]);
        // The size in the header bounds the chunks: one more or one less and nothing fits.
        for size in [0x33, 0x35] {
            let mut wrong = WAV.to_vec();
            wrong[4] = size;
            assert!(!matches(&plan, &wrong));
        }
        // A chunk of odd length is followed by one byte of padding.
        let odd = b"RIFF\x0e\0\0\0WAVEodd \x01\0\0\0\x07\0";
        assert!(matches(&plan, odd));
        assert!(!matches(&plan, &odd[..odd.len() - 1]));
    }

    #[test]
    fn a_real_jpeg_is_cut_into_its_segments() {
        let plan = jpeg();
        let markers: Vec<u8> = field_bytes(&plan, JPEG, "marker")
            .iter()
            .map(|marker| marker[0])
            .collect();
        assert_eq!(
            markers,
            [
                0xe0, 0xfe, 0xdb, 0xdb, 0xc0, 0xc4, 0xc4, 0xc4, 0xc4, 0xdd, 0xda
            ]
        );
        let lengths: Vec<usize> = field_bytes(&plan, JPEG, "payload")
            .iter()
            .map(|payload| payload.len() + 2)
            .collect();
        assert_eq!(lengths, [16, 14, 67, 67, 17, 28, 42, 23, 41, 4, 12]);
        assert_eq!(field_bytes(&plan, JPEG, "payload")[1], b"trame sample");
        // The scan holds stuffed bytes and restart markers, and stops before the end marker.
        let scan = field_bytes(&plan, JPEG, "scan")[0];
        assert_eq!(scan.len(), 1291);
        let pairs = |second: u8| {
            scan.windows(2)
                .filter(|pair| pair[0] == 0xff && pair[1] == second)
                .count()
        };
        assert_eq!((pairs(0x00), pairs(0xd0), pairs(0xd1)), (2, 1, 1));
        assert_eq!(field_bytes(&plan, JPEG, "eoi"), [&[0xff, 0xd9]]);
        assert_eq!(matching_prefixes(&plan, JPEG), [JPEG.len()]);
        // A length below two cannot hold itself.
        assert!(matches(&plan, &[0xff, 0xd8, 0xff, 0xe0, 0, 2, 0xff, 0xd9]));
        assert!(!matches(&plan, &[0xff, 0xd8, 0xff, 0xe0, 0, 1, 0xff, 0xd9]));
        assert!(matches(&plan, &[0xff, 0xd8, 0xff, 0xd9]));
        // Reserved markers, a start or an end marker inside, and ff as a
        // marker are no segments.
        for marker in [0x00, 0x02, 0xbf, 0xd8, 0xd9, 0xff] {
            let file = [0xff, 0xd8, 0xff, marker, 0, 2, 0xff, 0xd9];
            assert!(!matches(&plan, &file), "marker {marker:#04x}");
        }
        // Restart markers and TEM stand alone, without a length.
        for marker in [0x01, 0xd0, 0xd7] {
            let file = [0xff, 0xd8, 0xff, marker, 0xff, 0xd9];
            assert_eq!(field_bytes(&plan, &file, "marker"), [&[marker]]);
            assert_eq!(field_bytes(&plan, &file, "length"), [&[0u8; 0]; 0]);
            assert!(!matches(
                &plan,
                &[0xff, 0xd8, 0xff, marker, 0, 2, 0xff, 0xd9]
            ));
        }
    }

    #[test]
    fn real_base64_is_cut_into_lines_of_groups() {
        let plan = base64();
        let lines = texts(&plan, BASE64, "groups");
        assert_eq!(
            lines.iter().map(|line| line.len()).collect::<Vec<_>>(),
            [76, 76, 72]
        );
        assert!(lines[0].starts_with("iVBORw0KGgo"));
        assert_eq!(texts(&plan, BASE64, "padded"), ["YII="]);
        for good in [
            "",
            "QUJD",
            "QQ==",
            "QUI=",
            "QUJDQQ==\n",
            "QUJD\r\nQUJD\r\n",
            "+/+/",
        ] {
            assert!(matches(&plan, good.as_bytes()), "{good:?}");
        }
        for bad in [
            "QUJ",
            "Q===",
            "QQ=",
            "QUJD*UJD",
            "QQ==QUJD",
            "QQ==QQ==",
            "QUI=QUI=",
            "QUJD QUJD",
            "=",
            "QUJD\r",
        ] {
            assert!(!matches(&plan, bad.as_bytes()), "{bad:?}");
        }
    }

    #[test]
    fn real_json_is_cut_into_its_values() {
        let plan = json();
        let keys = [
            "name", "version", "ratio", "big", "ok", "nothing", "text", "control", "tags", "empty",
            "list", "map", "records", "id", "size", "id", "size", "nested",
        ];
        let quoted: Vec<String> = keys.iter().map(|key| format!("\"{key}\"")).collect();
        for file in [JSON, COMPACT_JSON] {
            assert!(matches(&plan, file));
            assert_eq!(texts(&plan, file, "key"), quoted);
            assert_eq!(
                texts(&plan, file, "number"),
                [
                    "3", "-0.0125", "6.02e+23", "1", "0", "2", "65535", "1", "2", "3"
                ]
            );
            assert_eq!(texts(&plan, file, "literal"), ["true", "null"]);
            assert_eq!(field_bytes(&plan, file, "object").len(), 5);
            assert_eq!(field_bytes(&plan, file, "array").len(), 6);
        }
        let strings = texts(&plan, COMPACT_JSON, "string");
        assert_eq!(strings[1], r#""a \"quoted\" word, a \\ and a tab\there""#);
        assert_eq!(strings[2], "\"\\u0001 and \\u00e9\"");
        assert_eq!(texts(&plan, JSON, "string")[2], "\"\\u0001 and \u{e9}\"");
        assert_eq!(field_bytes(&plan, COMPACT_JSON, "object")[0], COMPACT_JSON);
    }

    #[test]
    fn json_that_breaks_the_grammar_is_refused() {
        let plan = json();
        for good in [
            "0",
            "-0.5e-3",
            "\"\"",
            " [ ] ",
            "{\"a\":{\"b\":[null,true,false]}}",
            "\"\\u00e9\\n\"",
            "1E+2",
            "\t{}\r\n",
            "[[]]",
            "[1 , 2 ,3]",
            "{\"a\" : 1 , \"b\":2 ,\"c\": 3}",
            "\"\\uABCD\\uabcd\\u0189\"",
            "\"a\x7fb c\"",
        ] {
            assert!(matches(&plan, good.as_bytes()), "{good:?}");
        }
        for bad in [
            "",
            " ",
            "[1,]",
            "{\"a\":1,}",
            "01",
            "-",
            "1.",
            ".5",
            "1e",
            "+1",
            "\"\\x\"",
            "\"abc",
            "[1 2]",
            "tru",
            "nul",
            "{\"a\" 1}",
            "{a:1}",
            "\"a\\u12G4\"",
            "1 2",
            "\"a\nb\"",
            "[",
            "{",
            "]",
            "[1}",
            "{\"a\":}",
            "\"a\"\"b\"",
            "\"\\u12\"",
            "\"\\u123\"",
            "\"\\u00g0\"",
            "\"a\x1fb\"",
            "\"a\x00b\"",
        ] {
            assert!(!matches(&plan, bad.as_bytes()), "{bad:?}");
        }
    }

    #[test]
    fn json_nested_too_deep_is_an_error_not_a_crash() {
        let plan = json();
        let nested = |depth: usize| [vec![b'['; depth], vec![b']'; depth]].concat();
        // Every level under the bound matches, the first one over it is an
        // error, and so is anything deeper. Each level of JSON costs several
        // levels of operations, so the bound is met well before MAX_DEPTH.
        let refused = |depth: &usize| run_plan(&plan, &nested(*depth)).is_err();
        let first = (1..MAX_DEPTH)
            .find(refused)
            .expect("no depth of JSON is refused");
        assert!((1..first).all(|depth| matches(&plan, &nested(depth))));
        assert!(first > 100, "refused at {first} levels of JSON");
        assert_eq!(run_plan(&plan, &nested(first)), Err(Error::TooDeep));
        assert_eq!(run_plan(&plan, &vec![b'['; 1_000_000]), Err(Error::TooDeep));
    }

    #[test]
    fn real_yaml_is_cut_into_keys_values_and_items() {
        let plan = yaml();
        assert!(matches(&plan, YAML));
        let keys = [
            "name", "version", "ratio", "enabled", "nothing", "title", "quote", "empty", "tags",
            "limits", "depth", "calls", "inner", "a", "b", "records", "id", "kind", "id", "kind",
            "sizes", "more", "x", "matrix",
        ];
        assert_eq!(texts(&plan, YAML, "key"), keys);
        let values = [
            "trame",
            "3",
            "0.25",
            "true",
            "null",
            "'a: b'",
            "it's",
            "''",
            "64",
            "192",
            "1",
            "two words",
            "1",
            "u4le",
            "2",
            "str",
            "1",
        ];
        assert_eq!(texts(&plan, YAML, "value"), values);
        assert_eq!(
            texts(&plan, YAML, "item"),
            ["alpha", "beta", "1", "2", "3", "1", "2", "3", "4"]
        );
        assert_eq!(texts(&plan, YAML, "comment"), ["# written by PyYAML"]);
        // One mapping for the file, two nested ones, two records, one under "more".
        assert_eq!(field_bytes(&plan, YAML, "map").len(), 6);
        // tags, records, sizes, matrix and its two rows.
        assert_eq!(field_bytes(&plan, YAML, "seq").len(), 6);
    }

    #[test]
    fn yaml_outside_the_subset_or_badly_indented_is_refused() {
        let plan = yaml();
        for good in [
            "a: 1",
            "a: 1\n",
            "# only\na: 1\n",
            "a:\n  - x\n  - y\n",
            "a: 1 # why\n",
            "-\n  a: 1\n",
            "a:\n",
            "a:\nb: 1\n",
            "- 1\n- 2",
            "a:\n\n  b: 1\n\n# end\n",
            "---\na: 1\n",
            "\"a b\": 'c'\n",
            "a:   \n  b: 1\n",
            "a: b: c\n",
            "- - a\n  - b\n- c\n",
            "a: 1\r\nb: 2\r\n",
            "a: 'it''s'\n",
            "a: \"say \\\"hi\\\"\"\n",
            "-\n- a\n",
            "key value\n",
            "a:1\n",
            "# only\n[ ]\n",
            "a: []\nb: {} # c\n",
            "- {}\n- - []\n",
        ] {
            assert!(matches(&plan, good.as_bytes()), "{good:?}");
        }
        for bad in [
            "",
            "a:\n\tb: 1\n",
            "a: 1\n  b: 2\n",
            "key value\nb\n",
            "- a\nb: 1\n",
            "a: 1\n b: 2\n",
            "  a: 1\nb: 2\n",
            "a: 'open\n",
            "a: []b\n",
            "[]\n{}\n",
            "a: 1\n- b\n",
            "a:\n  b: 1\n c: 2\n",
            "-\na: 1\n",
            "a: 'it's'\n",
            "a: \"say \"hi\"\"\n",
        ] {
            assert!(!matches(&plan, bad.as_bytes()), "{bad:?}");
        }
        assert_eq!(texts(&plan, b"a: 'it''s'\n", "value"), ["'it''s'"]);
        assert_eq!(
            texts(&plan, b"a: \"\\\" #\" # c\n", "value"),
            ["\"\\\" #\""]
        );
        // What follows at the same indentation is the next entry, not a
        // block nested under the one before.
        let count = |input: &[u8], name: &str| field_bytes(&plan, input, name).len();
        assert_eq!(count(b"a:\nb: 1\n", "map"), 1);
        assert_eq!(count(b"a:\n  b: 1\n", "map"), 2);
        assert_eq!(count(b"-\n- a\n", "seq"), 1);
        assert_eq!(count(b"-\n  - a\n", "seq"), 2);
        assert_eq!(count(b"a: []\nb: [ ]\n", "seq"), 2);
        assert_eq!(texts(&plan, b"- { }\n", "map"), ["{ }"]);
        assert_eq!(texts(&plan, b"a b # c\n", "value"), ["a b"]);
        assert_eq!(texts(&plan, b"a: 1 # why\n", "value"), ["1"]);
        assert_eq!(texts(&plan, b"a: b # c\n", "comment"), ["# c"]);
        assert_eq!(texts(&plan, b"a: b#c  \n", "value"), ["b#c"]);
        assert_eq!(texts(&plan, b"a:\n  - x\n  - y\n", "item"), ["x", "y"]);
    }

    #[test]
    fn a_real_text_file_is_cut_into_lines() {
        let plan = ascii_lines();
        let lines = texts(&plan, LICENCE, "line");
        assert_eq!(lines.len(), 21);
        assert_eq!(lines[0], "MIT License");
        assert_eq!(lines[1], "");
        assert_eq!(
            lines.join("\n") + "\n",
            std::str::from_utf8(LICENCE).unwrap()
        );
        assert_eq!(texts(&plan, b"a\r\nb", "line"), ["a", "b"]);
        assert_eq!(texts(&plan, b"", "line"), [""; 0]);
        assert_eq!(texts(&plan, b"\n", "line"), [""]);
        assert_eq!(texts(&plan, b"a\tb\n", "line"), ["a\tb"]);
        assert!(matches(&plan, b" ~\n"));
        let bad = [
            &b"caf\xc3\xa9\n"[..],
            b"\0",
            b"a\rb\n",
            b"a\x7f\n",
            b"a\x1f\n",
        ];
        for bad in bad {
            assert!(!matches(&plan, bad), "{bad:?}");
        }
    }
}
