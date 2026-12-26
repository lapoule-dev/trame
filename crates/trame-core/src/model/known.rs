//! Structures written by hand in the model, each with something that a
//! Kaitai description cannot say ([`super::enrich`]).
//!
//! They show what each enrichment is for, and every engine reads them, and
//! writes them but for [`record_in_json`]: what stands under a layer that is
//! a syntax is read, and not written yet. [`json`], [`yaml`] and [`lines`] read what the plans of the same
//! syntaxes in [`crate::plan::known`] read; the first two say what each piece
//! is worth too, so that a file is the data it writes.

use super::{
    Algorithm, Alphabet, Attr, Codec, Constant, Endian, Extent, Instance, InstanceBody, Knob,
    Layer, Level, Library, Meaning, Number, Param, Quantity, Region, Relation, Repeat, Setting,
    Size, Switch, Text, Type, ValueType, What,
};
use crate::expr::{Expr, parse};
use crate::hash::Hash;
use crate::plan::ByteSet;
use crate::prim::{Kind, Order, Prim};

/// Every structure of this module, with its name.
pub fn all() -> Vec<(&'static str, Library)> {
    vec![
        ("png", png()),
        ("json", json()),
        ("yaml", yaml()),
        ("lines", lines()),
        ("record in json", record_in_json()),
        ("names", names()),
        ("part known", part_known()),
        ("lists", lists()),
        ("records", records()),
    ]
}

fn expr(text: &str) -> Expr {
    parse(text).expect("an expression")
}

/// A type whose parameters are whole numbers.
fn ty(id: &str, params: &[&str], seq: Vec<Attr>) -> Type {
    let param = |id: &&str| Param {
        id: id.to_string(),
        ty: Some(ValueType::Number(Number::Default {
            kind: Kind::Signed,
            bytes: 4,
        })),
        enum_name: None,
    };
    Type {
        id: id.into(),
        params: params.iter().map(param).collect(),
        seq,
        ..Type::default()
    }
}

/// A field nothing refers to.
fn plain(what: What) -> Attr {
    Attr::new(what)
}

fn named(id: &str, what: What) -> Attr {
    Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    }
}

fn user(name: &str, args: &[&str]) -> What {
    What::User {
        path: vec![name.into()],
        args: args.iter().map(|arg| expr(arg)).collect(),
    }
}

fn number(bytes: usize) -> What {
    What::Number(match bytes {
        1 => Number::Exact(Prim::from_name("u1").expect("in the table")),
        _ => Number::Default {
            kind: Kind::Unsigned,
            bytes,
        },
    })
}

fn sized(attr: Attr, size: Size) -> Attr {
    let extent = Extent::Sized {
        size,
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..attr
    }
}

fn bytes(count: &str) -> Size {
    Size::Bytes(expr(count))
}

fn related(attr: Attr, relation: Relation) -> Attr {
    Attr {
        relation: Some(relation),
        ..attr
    }
}

fn layered(attr: Attr, codec: Codec, level: Level) -> Attr {
    Attr {
        layers: vec![Layer::new(codec, level)],
        ..attr
    }
}

/// A PNG file whose compressed data is in one `IDAT` chunk. The length of a
/// chunk is that of its data, and its checksum is over its type and its
/// data.
pub fn png() -> Library {
    let length = Relation::is(Quantity::Len(Region::field("data")));
    let checksum = Relation::is(Quantity::checksum(
        Algorithm::Crc32,
        Region::span("type", "data"),
    ));
    let tag = What::Str {
        encoding: Some("ASCII".into()),
        zero_ended: false,
    };
    let data = What::Switch(Switch {
        on: expr("type"),
        cases: vec![(Some(expr("\"IDAT\"")), user("compressed", &[]))],
    });
    let chunk = ty(
        "chunk",
        &[],
        vec![
            related(named("length", number(4)), length),
            sized(named("type", tag), bytes("4")),
            sized(named("data", data), bytes("length")),
            related(named("crc", number(4)), checksum),
        ],
    );
    // Encoders differ by these: each file records its own.
    let recorded = |knob| Setting { knob, value: None };
    let settings = [Knob::Effort, Knob::Window, Knob::Memory, Knob::Strategy];
    let pixels = sized(named("pixels", What::Bytes), Size::ToEnd);
    let level = Level::Exact(settings.map(recorded).to_vec());
    let compressed = ty("compressed", &[], vec![layered(pixels, Codec::Zlib, level)]);
    let chunks = Attr {
        repeat: Some(Repeat::ToEnd),
        ..named("chunks", user("chunk", &[]))
    };
    let signature = What::Magic(b"\x89PNG\r\n\x1a\n".to_vec());
    let seq = vec![named("signature", signature), chunks];
    Library::alone(Type {
        endian: Some(Endian::Fixed(Order::Big)),
        types: vec![chunk, compressed],
        ..ty("png", &[], seq)
    })
}

// Pieces of text.

const SPACE: ByteSet = ByteSet::of(b" ");
const DIGIT: ByteSet = ByteSet::span(b'0', b'9');

fn lit(bytes: &[u8]) -> What {
    What::Magic(bytes.to_vec())
}

/// The longest run of a class, `min` bytes at least.
fn run(set: ByteSet, min: u64) -> What {
    let max = None;
    What::Text(Text::Run { set, min, max })
}

/// So many bytes of a class.
fn exactly(set: ByteSet, count: u64) -> What {
    What::Text(Text::Run {
        set,
        min: count,
        max: Some(count),
    })
}

fn choice<const N: usize>(alternatives: [Attr; N]) -> What {
    What::Text(Text::Choice(alternatives.into()))
}

fn either<const N: usize>(alternatives: [What; N]) -> What {
    choice(alternatives.map(plain))
}

fn opt(attr: Attr) -> What {
    choice([attr, plain(lit(b""))])
}

fn ahead(what: What) -> What {
    What::Text(Text::Ahead(Box::new(what)))
}

fn not(what: What) -> What {
    What::Text(Text::Not(Box::new(what)))
}

/// The end of the content: no byte can be read.
fn end() -> What {
    not(exactly(ByteSet::EMPTY.inverted(), 1))
}

fn many(min: u64, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Many { min }),
        ..attr
    }
}

fn when(cond: &str, attr: Attr) -> Attr {
    Attr {
        cond: Some(expr(cond)),
        ..attr
    }
}

fn newline() -> What {
    either([lit(b"\r\n"), lit(b"\n")])
}

fn means(attr: Attr, meaning: Meaning) -> Attr {
    Attr {
        means: Some(meaning),
        ..attr
    }
}

/// These bytes, which are worth this.
fn is(bytes: &[u8], value: Constant) -> Attr {
    means(plain(lit(bytes)), Meaning::Is(value))
}

/// These bytes, which stand for this text.
fn stands(bytes: &[u8], text: &str) -> Attr {
    is(bytes, Constant::Str(text.into()))
}

/// A character written as its number, after these bytes and in so many
/// digits of base 16.
fn by_number(id: &str, before: &[u8], digits: u64) -> Type {
    let hex = DIGIT.and_span(b'a', b'f').and_span(b'A', b'F');
    let digits = means(plain(exactly(hex, digits)), Meaning::Number { base: 16 });
    ty(id, &[], vec![plain(lit(before)), digits])
}

/// What an escape begins: a character by its number.
fn character(id: &str) -> Attr {
    means(plain(user(id, &[])), Meaning::Char)
}

/// Text between quotes: runs of these bytes, and what stands for something
/// else.
fn quoted(id: &str, quote: &[u8], bytes: ByteSet, other: Attr) -> Type {
    let inside = many(0, plain(choice([plain(run(bytes, 1)), other])));
    let inside = means(inside, Meaning::Text);
    ty(id, &[], vec![plain(lit(quote)), inside, plain(lit(quote))])
}

/// JSON (RFC 8259): its values nest through types that refer to each
/// other. A file is the value it writes.
pub fn json() -> Library {
    let ws = || plain(run(ByteSet::of(b" \t\n\r"), 0));
    let of = |name: &str| plain(user(name, &[]));
    let unescaped = ByteSet::span(0x00, 0x1f).and_bytes(b"\"\\").inverted();
    let value = choice([
        means(of("object"), Meaning::Map),
        means(of("array"), Meaning::List),
        of("string"),
        means(of("number"), Meaning::Number { base: 10 }),
        is(b"true", Constant::Bool(true)),
        is(b"false", Constant::Bool(false)),
        is(b"null", Constant::Null),
    ]);
    let member = vec![of("string"), ws(), plain(lit(b":")), ws(), of("value")];
    // What an object and an array hold: nothing, or a first one, then others
    // after commas.
    let held = |close: &[u8], one: &str, more: &str, some: &str| {
        let inside = plain(either([lit(close), user(some, &[])]));
        let next = vec![ws(), plain(lit(b",")), ws(), of(one)];
        let all = vec![of(one), many(0, of(more)), ws(), plain(lit(close))];
        (inside, ty(more, &[], next), ty(some, &[], all))
    };
    let (members, next_member, some_members) = held(b"}", "member", "next_member", "members");
    let (items, next_item, some_items) = held(b"]", "value", "next_item", "items");
    let object = vec![plain(lit(b"{")), ws(), members];
    let array = vec![plain(lit(b"[")), ws(), items];
    let escape = choice([
        stands(b"\\\"", "\""),
        stands(b"\\\\", "\\"),
        stands(b"\\/", "/"),
        stands(b"\\b", "\u{8}"),
        stands(b"\\f", "\u{c}"),
        stands(b"\\n", "\n"),
        stands(b"\\r", "\r"),
        stands(b"\\t", "\t"),
        character("unicode"),
    ]);
    let number = vec![
        plain(opt(plain(lit(b"-")))),
        plain(either([lit(b"0"), user("whole", &[])])),
        plain(opt(of("fraction"))),
        plain(opt(of("exponent"))),
    ];
    let whole = vec![
        plain(exactly(ByteSet::span(b'1', b'9'), 1)),
        plain(run(DIGIT, 0)),
    ];
    let fraction = vec![plain(lit(b".")), plain(run(DIGIT, 1))];
    let exponent = vec![
        plain(exactly(ByteSet::of(b"eE"), 1)),
        plain(opt(plain(exactly(ByteSet::of(b"+-"), 1)))),
        plain(run(DIGIT, 1)),
    ];
    let file = vec![ws(), of("value"), ws(), plain(end())];
    Library::alone(Type {
        types: vec![
            ty("value", &[], vec![plain(value)]),
            ty("object", &[], object),
            ty("member", &[], member),
            next_member,
            some_members,
            ty("array", &[], array),
            next_item,
            some_items,
            quoted("string", b"\"", unescaped, of("escape")),
            ty("escape", &[], vec![plain(escape)]),
            by_number("unicode", b"\\u", 4),
            ty("number", &[], number),
            ty("whole", &[], whole),
            ty("fraction", &[], fraction),
            ty("exponent", &[], exponent),
        ],
        ..ty("json", &[], file)
    })
}

/// One document of the block style of YAML that emitters write, with what
/// the core schema of YAML 1.2 says each scalar is. A type that reads lines
/// is given the number of spaces they start with, `n`. A list or a mapping
/// that holds nothing is `[]` or `{}`, and a document may be one value alone,
/// which starts and ends as a line does.
///
/// It is the part of YAML that [`crate::plan::known::yaml`] reads, but for
/// what that plan takes and YAML refuses (a collection of the flow style
/// read as text, a key in the value of a key, quotes that do not end) and
/// for the tabs, colons and hashes that YAML has inside a line.
///
/// A scalar is on one line, that of its key or of its dash. Without quotes
/// it ends before spaces that end the line, before a comment, and before a
/// colon that a space follows: what it is worth is only known there
/// ([`yaml_scalars`]). A key given twice is there twice: YAML has it that
/// keys are unique, and leaves it to who builds the map.
pub fn yaml() -> Library {
    let line = ByteSet::of(b"\r\n").inverted();
    let of = |name: &str| plain(user(name, &[]));
    let of_n = |name: &str| plain(user(name, &["n"]));
    let eol = || plain(either([lit(b"\r\n"), lit(b"\n"), end()]));
    let comment = || plain(opt(of("comment")));
    let scalar = || of("scalar");
    let blanks = || many(0, of("blank"));
    let list = |attr: Attr| means(attr, Meaning::List);
    let map = |attr: Attr| means(attr, Meaning::Map);
    let measured = || named("next", ahead(user("measured", &[])));
    // What stands on one line: a list or a mapping there holds nothing.
    let no_item = || list(of("empty_list"));
    let no_entry = || map(of("empty_map"));
    let value = || plain(choice([no_item(), no_entry(), scalar()]));
    let nothing_in = |id: &str, open: &[u8], close: &[u8]| {
        let inside = plain(run(WHITE, 0));
        ty(id, &[], vec![plain(lit(open)), inside, plain(lit(close))])
    };
    // Entries at one indentation, blank lines between them. The first may
    // follow something on its line.
    let entries = |id: &str, before: Vec<Attr>, first: &str, line: &str| {
        let more = plain(choice([of_n(line), of("blank")]));
        ty(
            id,
            &["n"],
            [before, vec![of_n(first), many(0, more)]].concat(),
        )
    };
    // No line of a document starts as its end or as the next one does.
    let indented = |id: &str, entry: &str| {
        let edge = plain(not(user("edge", &[])));
        ty(id, &["n"], vec![edge, of_n("indent"), of_n(entry)])
    };
    // What follows on the lines below, and nothing when it is not there.
    let below = |id: &str, deeper: &str| {
        let deeper = plain(choice([of_n(deeper), is(b"", Constant::Null)]));
        ty(id, &["n"], vec![of("trailing"), eol(), deeper])
    };
    let deeper = || {
        when(
            "next.spaces.length > n",
            plain(user("block", &["next.spaces.length"])),
        )
    };
    let level = when("next.spaces.length == n", list(of_n("sequence")));

    let file = vec![
        blanks(),
        plain(opt(of("marker"))),
        plain(choice([plain(user("block", &["0"])), of("alone")])),
        blanks(),
        // The last line may lack its end.
        plain(run(WHITE, 0)),
        comment(),
        plain(end()),
    ];
    let mut types = vec![
        ty(
            "blank",
            &[],
            vec![plain(run(WHITE, 0)), comment(), plain(newline())],
        ),
        ty("trailing", &[], vec![plain(opt(of("gap")))]),
        ty("gap", &[], vec![plain(run(WHITE, 1)), comment()]),
        ty("comment", &[], vec![plain(lit(b"#")), plain(run(line, 0))]),
        ty(
            "marker",
            &[],
            vec![plain(lit(b"---")), of("trailing"), plain(newline())],
        ),
        ty(
            "edge",
            &[],
            vec![plain(either([lit(b"---"), lit(b"...")])), of("after")],
        ),
        // Exactly `n` spaces.
        ty(
            "indent",
            &["n"],
            vec![
                Attr {
                    repeat: Some(Repeat::Times(expr("n"))),
                    ..plain(exactly(SPACE, 1))
                },
                plain(not(exactly(SPACE, 1))),
            ],
        ),
        // The spaces the next line that is not blank starts with.
        ty(
            "measured",
            &[],
            vec![blanks(), named("spaces", run(SPACE, 0))],
        ),
        ty(
            "block",
            &["n"],
            vec![plain(choice([
                list(of_n("sequence")),
                map(of_n("mapping")),
            ]))],
        ),
        // A document that is one value, which starts its line.
        ty(
            "alone",
            &[],
            vec![
                blanks(),
                plain(choice([
                    no_item(),
                    no_entry(),
                    of("single"),
                    of("double"),
                    of("bare"),
                ])),
                of("trailing"),
                eol(),
            ],
        ),
        ty(
            "bare",
            &[],
            vec![
                plain(not(user("edge", &[]))),
                plain(either(
                    ["constant", "number", "text"].map(|name| user(name, &[])),
                )),
            ],
        ),
        nothing_in("empty_list", b"[", b"]"),
        nothing_in("empty_map", b"{", b"}"),
        entries("mapping", vec![blanks()], "map_line", "map_line"),
        entries("sequence", vec![blanks()], "seq_line", "seq_line"),
        indented("map_line", "map_entry"),
        indented("seq_line", "seq_entry"),
        ty(
            "map_entry",
            &["n"],
            vec![
                scalar(),
                plain(run(WHITE, 0)),
                plain(lit(b":")),
                plain(choice([of("value_here"), of_n("value_below")])),
            ],
        ),
        ty(
            "value_here",
            &[],
            vec![plain(run(WHITE, 1)), value(), of("trailing"), eol()],
        ),
        below("value_below", "deeper_or_level"),
        ty(
            "deeper_or_level",
            &["n"],
            vec![measured(), plain(choice([deeper(), level]))],
        ),
        ty(
            "seq_entry",
            &["n"],
            vec![
                plain(lit(b"-")),
                plain(choice([of_n("item_here"), of_n("item_below")])),
            ],
        ),
        below("item_below", "deeper"),
        ty(
            "deeper",
            &["n"],
            vec![measured(), plain(choice([deeper()]))],
        ),
        ty(
            "item_here",
            &["n"],
            vec![plain(choice([of_n("item_of_items"), of("item_of_one")]))],
        ),
        // An item that is itself a mapping or a sequence is indented by the
        // column it starts at: only spaces are before it.
        ty(
            "item_of_items",
            &["n"],
            vec![
                named("spaces", ahead(run(SPACE, 0))),
                plain(run(SPACE, 1)),
                plain(choice([
                    list(plain(user("compact_seq", &["n + 1 + spaces.length"]))),
                    map(plain(user("compact_map", &["n + 1 + spaces.length"]))),
                ])),
            ],
        ),
        ty(
            "item_of_one",
            &[],
            vec![plain(run(WHITE, 1)), value(), of("trailing"), eol()],
        ),
        entries("compact_seq", vec![], "seq_entry", "seq_line"),
        entries("compact_map", vec![], "map_entry", "map_line"),
    ];
    types.extend(yaml_scalars());
    Library::alone(Type {
        types,
        ..ty("yaml", &[], file)
    })
}

/// What separates two things on a line of YAML.
const WHITE: ByteSet = ByteSet::of(b" \t");

/// The scalars of YAML that are on one line, `scalar`, each with what it
/// is worth: text between quotes, and without quotes what the core schema
/// says, looked for in its order, which is text when it is nothing else.
fn yaml_scalars() -> Vec<Type> {
    let of = |name: &str| plain(user(name, &[]));
    let one = |set: &[u8]| exactly(ByteSet::of(set), 1);
    let break_after = ByteSet::of(b" \t\r\n");
    let word = ByteSet::of(b" \t\r\n:").inverted();
    let hex = DIGIT.and_span(b'a', b'f').and_span(b'A', b'F');
    let in_base = |id: &str, before: &[u8], set: ByteSet, base: u32| {
        let digits = means(plain(run(set, 1)), Meaning::Number { base });
        ty(id, &[], vec![plain(lit(before)), digits])
    };
    let mut words = Vec::new();
    for (texts, value) in [
        (["null", "Null", "NULL"], Constant::Null),
        (["true", "True", "TRUE"], Constant::Bool(true)),
        (["false", "False", "FALSE"], Constant::Bool(false)),
    ] {
        words.extend(texts.map(|text| is(text.as_bytes(), value.clone())));
    }
    words.push(is(b"~", Constant::Null));
    let mut numbers = vec![of("base_16"), of("base_8")];
    for (sign, negative) in [("", false), ("+", false), ("-", true)] {
        let infinite = Constant::Infinite { negative };
        let texts = ["inf", "Inf", "INF"].map(|text| format!("{sign}.{text}"));
        numbers.extend(texts.map(|text| is(text.as_bytes(), infinite.clone())));
    }
    numbers.extend(["nan", "NaN", "NAN"].map(|text| {
        let text = format!(".{text}");
        is(text.as_bytes(), Constant::NotANumber)
    }));
    numbers.push(means(of("decimal"), Meaning::Number { base: 10 }));
    // A word is looked at only where its first byte may start it.
    let known = |id: &str, first: ByteSet, words: Vec<Attr>| {
        let words = What::Text(Text::Choice(words));
        let seq = vec![plain(ahead(exactly(first, 1))), plain(words), of("ended")];
        ty(id, &[], seq)
    };
    let not_first = ByteSet::of(b" \t#'\"[]{}&*!|>%@`,");
    let escape = choice([
        stands(b"\\\"", "\""),
        stands(b"\\\\", "\\"),
        stands(b"\\n", "\n"),
        stands(b"\\t", "\t"),
        stands(b"\\\t", "\t"),
        stands(b"\\/", "/"),
        stands(b"\\r", "\r"),
        stands(b"\\0", "\0"),
        stands(b"\\a", "\u{7}"),
        stands(b"\\b", "\u{8}"),
        stands(b"\\v", "\u{b}"),
        stands(b"\\f", "\u{c}"),
        stands(b"\\e", "\u{1b}"),
        stands(b"\\ ", " "),
        stands(b"\\N", "\u{85}"),
        stands(b"\\_", "\u{a0}"),
        stands(b"\\L", "\u{2028}"),
        stands(b"\\P", "\u{2029}"),
        character("by_2"),
        character("by_4"),
        character("by_8"),
    ]);
    vec![
        ty(
            "scalar",
            &[],
            vec![plain(either(
                ["single", "double", "constant", "number", "text"].map(|name| user(name, &[])),
            ))],
        ),
        quoted(
            "single",
            b"'",
            ByteSet::of(b"'\r\n").inverted(),
            stands(b"''", "'"),
        ),
        quoted(
            "double",
            b"\"",
            ByteSet::of(b"\"\\\r\n").inverted(),
            of("escape"),
        ),
        ty("escape", &[], vec![plain(escape)]),
        by_number("by_2", b"\\x", 2),
        by_number("by_4", b"\\u", 4),
        by_number("by_8", b"\\U", 8),
        known("constant", ByteSet::of(b"nNtTfF~"), words),
        known("number", DIGIT.and_bytes(b"+-."), numbers),
        in_base("base_16", b"0x", hex, 16),
        in_base("base_8", b"0o", ByteSet::span(b'0', b'7'), 8),
        ty(
            "decimal",
            &[],
            vec![
                plain(opt(plain(one(b"+-")))),
                plain(either([user("whole", &[]), user("fraction", &[])])),
                plain(opt(of("exponent"))),
            ],
        ),
        ty(
            "whole",
            &[],
            vec![plain(run(DIGIT, 1)), plain(opt(of("point")))],
        ),
        ty("point", &[], vec![plain(lit(b".")), plain(run(DIGIT, 0))]),
        ty(
            "fraction",
            &[],
            vec![plain(lit(b".")), plain(run(DIGIT, 1))],
        ),
        ty(
            "exponent",
            &[],
            vec![
                plain(one(b"eE")),
                plain(opt(plain(one(b"+-")))),
                plain(run(DIGIT, 1)),
            ],
        ),
        // Where a scalar without quotes ends.
        ty(
            "ended",
            &[],
            vec![plain(ahead(either([
                lit(b"\n"),
                lit(b"\r\n"),
                user("colon", &[]),
                user("spaced", &[]),
                end(),
            ])))],
        ),
        ty(
            "spaced",
            &[],
            vec![
                plain(run(WHITE, 1)),
                plain(either([
                    lit(b"\n"),
                    lit(b"\r\n"),
                    lit(b"#"),
                    user("colon", &[]),
                    end(),
                ])),
            ],
        ),
        ty("colon", &[], vec![plain(lit(b":")), of("after")]),
        ty(
            "after",
            &[],
            vec![plain(either([exactly(break_after, 1), end()]))],
        ),
        ty(
            "text",
            &[],
            vec![
                plain(not(exactly(not_first, 1))),
                plain(not(user("indicator", &[]))),
                means(
                    many(
                        1,
                        plain(either([
                            run(word, 1),
                            user("inner_white", &[]),
                            user("inner_colon", &[]),
                        ])),
                    ),
                    Meaning::Text,
                ),
            ],
        ),
        ty("indicator", &[], vec![plain(one(b"-?:")), of("after")]),
        ty(
            "inner_white",
            &[],
            vec![
                plain(run(WHITE, 1)),
                plain(not(user("colon", &[]))),
                plain(ahead(exactly(ByteSet::of(b" \t\r\n#").inverted(), 1))),
            ],
        ),
        ty(
            "inner_colon",
            &[],
            vec![
                plain(lit(b":")),
                plain(ahead(exactly(break_after.inverted(), 1))),
            ],
        ),
    ]
}

/// Lines of printable ASCII. The last one may lack its end.
pub fn lines() -> Library {
    let text = ByteSet::span(0x20, 0x7e).and_bytes(b"\t");
    let file = vec![
        many(0, named("lines", user("ended", &[]))),
        plain(opt(named("line", run(text, 1)))),
        plain(end()),
    ];
    let ended = vec![named("line", run(text, 0)), plain(newline())];
    Library::alone(Type {
        types: vec![ty("ended", &[], ended)],
        ..ty("ascii_lines", &[], file)
    })
}

/// A JSON file whose member `payload` is a string, in base64, of a record in
/// binary: a layer above a structure, and one inside it.
pub fn record_in_json() -> Library {
    let settings = [(Knob::Padding, "true"), (Knob::LineWidth, "0")];
    let settings = settings.map(|(knob, value)| Setting {
        knob,
        value: Some(expr(value)),
    });
    let record = layered(
        sized(plain(user("record", &[])), Size::ToEnd),
        Codec::Base64(Alphabet::Standard),
        Level::Exact(settings.to_vec()),
    );
    let payload = Instance {
        id: "payload".into(),
        body: InstanceBody::Read {
            pos: None,
            io: Some(expr("_io[\"payload\"]")),
            attr: Box::new(record),
        },
    };
    let document = Type {
        instances: vec![payload],
        ..ty("document", &[], vec![])
    };
    let record = vec![named("id", number(2)), named("size", number(4))];
    let document_field = sized(named("document", user("document", &[])), Size::ToEnd);
    let seq = vec![layered(document_field, Codec::Json, Level::Tree)];
    Library::alone(Type {
        endian: Some(Endian::Fixed(Order::Little)),
        types: vec![document, ty("record", &[], record)],
        ..ty("record_in_json", &[], seq)
    })
}

/// A string after its length, a composite: `extra` is what its length
/// counts besides its text.
fn string_after_length() -> Type {
    let length = Relation {
        value: expr("_[0] + extra"),
        ..Relation::is(Quantity::Len(Region::field("text")))
    };
    let text = What::Str {
        encoding: Some("UTF-8".into()),
        zero_ended: false,
    };
    Type {
        endian: Some(Endian::Fixed(Order::Little)),
        ..ty(
            "string_after_length",
            &["extra"],
            vec![
                related(named("length", number(2)), length),
                sized(named("text", text), bytes("length - extra")),
            ],
        )
    }
}

/// Two strings, each after its length.
pub fn names() -> Library {
    let mut library = Library::alone(Type::default());
    let hash = library.define(string_after_length());
    let used = |id: &str, extra: &str| {
        let (args, types) = (vec![expr(extra)], Vec::new());
        named(id, What::Composite { hash, args, types })
    };
    // The second length counts its own two bytes.
    let seq = vec![used("first", "0"), used("second", "2")];
    library.roots[0] = ty("names", &[], seq);
    library
}

/// A composite that is given types.
fn generic(id: &str, type_params: &[&str], seq: Vec<Attr>) -> Type {
    Type {
        endian: Some(Endian::Fixed(Order::Little)),
        type_params: type_params.iter().map(|name| name.to_string()).collect(),
        ..ty(id, &[], seq)
    }
}

/// A list of anything after its count, a composite.
fn list_after_count() -> Type {
    let count = Relation::is(Quantity::Count(expr("items")));
    let items = Attr {
        repeat: Some(Repeat::Times(expr("count"))),
        ..named("items", What::TypeParam("item".into()))
    };
    let seq = vec![related(named("count", number(2)), count), items];
    generic("list_after_count", &["item"], seq)
}

/// Anything after a tag and its length, a composite.
fn tag_length_value() -> Type {
    let length = Relation::is(Quantity::Len(Region::field("value")));
    let value = named("value", What::TypeParam("value".into()));
    let seq = vec![
        named("tag", number(1)),
        related(named("length", number(2)), length),
        sized(value, bytes("length")),
    ];
    generic("tag_length_value", &["value"], seq)
}

fn given(hash: Hash, types: Vec<What>) -> What {
    let args = Vec::new();
    What::Composite { hash, args, types }
}

/// Two lists, each after its count: one of numbers, and one of strings,
/// which are a composite themselves.
pub fn lists() -> Library {
    let mut library = Library::alone(Type::default());
    let list = library.define(list_after_count());
    let string = What::Composite {
        hash: library.define(string_after_length()),
        args: vec![expr("0")],
        types: Vec::new(),
    };
    let seq = vec![
        named("numbers", given(list, vec![number(4)])),
        named("strings", given(list, vec![string])),
    ];
    library.roots[0] = Type {
        endian: Some(Endian::Fixed(Order::Big)),
        ..ty("lists", &[], seq)
    };
    library
}

/// Two values, each after a tag and its length: one of a type of the
/// description, and one a list of bytes after its count.
pub fn records() -> Library {
    let mut library = Library::alone(Type::default());
    let record = library.define(tag_length_value());
    let list = library.define(list_after_count());
    let point = ty(
        "point",
        &[],
        vec![named("x", number(4)), named("y", number(4))],
    );
    let bytes = given(list, vec![number(1)]);
    let seq = vec![
        named("point", given(record, vec![user("point", &[])])),
        named("bytes", given(record, vec![bytes])),
    ];
    library.roots[0] = Type {
        endian: Some(Endian::Fixed(Order::Little)),
        types: vec![point],
        ..ty("records", &[], seq)
    };
    library
}

/// A header of which only the start and the end are known.
pub fn part_known() -> Library {
    let seq = vec![
        named("version", number(2)),
        sized(plain(What::Opaque), bytes("12")),
        named("count", number(2)),
    ];
    Library::alone(Type {
        endian: Some(Endian::Fixed(Order::Little)),
        ..ty("part_known", &[], seq)
    })
}
