//! Structures written by hand in the model, each with something that a
//! Kaitai description cannot say ([`super::enrich`]).
//!
//! They show what each enrichment is for, and are what the engines are to
//! read and write. [`json`], [`yaml`] and [`lines`] say what the plans of
//! the same syntaxes in [`crate::plan::known`] say.

use super::{
    Algorithm, Alphabet, Attr, Codec, Endian, Extent, Instance, InstanceBody, Knob, Layer, Level,
    Library, Number, Param, Quantity, Region, Relation, Repeat, Setting, Size, Switch, Text, Type,
    ValueType, What,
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
    let checksum = Relation::is(Quantity::Checksum {
        algorithm: Algorithm::Crc32,
        region: Region::span("type", "data"),
    });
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

/// JSON (RFC 8259): its values nest through types that refer to each
/// other.
pub fn json() -> Library {
    let ws = || plain(run(ByteSet::of(b" \t\n\r"), 0));
    let hex = DIGIT.and_span(b'a', b'f').and_span(b'A', b'F');
    let unescaped = ByteSet::span(0x00, 0x1f).and_bytes(b"\"\\").inverted();
    let value = choice([
        named("object", user("object", &[])),
        named("array", user("array", &[])),
        named("string", user("text", &[])),
        named("number", user("number", &[])),
        named(
            "literal",
            either([lit(b"true"), lit(b"false"), lit(b"null")]),
        ),
    ]);
    let member = vec![
        named("key", user("text", &[])),
        ws(),
        plain(lit(b":")),
        ws(),
        named("value", user("value", &[])),
    ];
    // What an object and an array hold: nothing, or a first one, then others
    // after commas.
    let held = |close: &[u8], one: &str, more: &str, some: &str| {
        let inside = choice([plain(lit(close)), plain(user(some, &[]))]);
        let next = vec![ws(), plain(lit(b",")), ws(), named("next", user(one, &[]))];
        let all = vec![
            named("first", user(one, &[])),
            many(0, named("others", user(more, &[]))),
            ws(),
            plain(lit(close)),
        ];
        (inside, ty(more, &[], next), ty(some, &[], all))
    };
    let (members, next_member, some_members) = held(b"}", "member", "next_member", "members");
    let (items, next_item, some_items) = held(b"]", "value", "next_item", "items");
    let object = vec![plain(lit(b"{")), ws(), named("members", members)];
    let array = vec![plain(lit(b"[")), ws(), named("items", items)];
    let text = vec![
        plain(lit(b"\"")),
        many(0, plain(either([run(unescaped, 1), user("escape", &[])]))),
        plain(lit(b"\"")),
    ];
    let escape = vec![
        plain(lit(b"\\")),
        plain(either([
            exactly(ByteSet::of(b"\"\\/bfnrt"), 1),
            user("unicode", &[]),
        ])),
    ];
    let unicode = vec![plain(lit(b"u")), plain(exactly(hex, 4))];
    let number = vec![
        plain(opt(plain(lit(b"-")))),
        plain(either([lit(b"0"), user("whole", &[])])),
        plain(opt(plain(user("fraction", &[])))),
        plain(opt(plain(user("exponent", &[])))),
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
    let file = vec![ws(), named("value", user("value", &[])), ws(), plain(end())];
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
            ty("text", &[], text),
            ty("escape", &[], escape),
            ty("unicode", &[], unicode),
            ty("number", &[], number),
            ty("whole", &[], whole),
            ty("fraction", &[], fraction),
            ty("exponent", &[], exponent),
        ],
        ..ty("json", &[], file)
    })
}

/// The block style of YAML that emitters write, as the plan of
/// [`crate::plan::known::yaml`] reads it. A type that reads lines is given
/// the number of spaces they start with, `n`.
pub fn yaml() -> Library {
    let line = ByteSet::of(b"\r\n").inverted();
    let word = ByteSet::of(b"\r\n ").inverted();
    let word_start = ByteSet::of(b"\r\n #").inverted();
    let not_plain = ByteSet::of(b"#'\"[]{}&*!|>%@`,");
    let of = |name: &str| plain(user(name, &[]));
    let of_n = |name: &str| plain(user(name, &["n"]));
    let eol = || plain(either([lit(b"\r\n"), lit(b"\n"), end()]));
    let comment = || plain(opt(named("comment", user("comment", &[]))));
    let scalar = || either(["single", "double", "unquoted"].map(|name| user(name, &[])));
    let key = || either(["single", "double", "bare_key"].map(|name| user(name, &[])));
    let blanks = || many(0, of("blank"));
    let measured = || named("next", ahead(user("measured", &[])));
    // Entries at one indentation, blank lines between them. The first may
    // follow something on its line.
    let entries = |id: &str, before: Attr, first: &str, line: &str| {
        let more = plain(choice([of("blank"), of_n(line)]));
        ty(id, &["n"], vec![before, of_n(first), many(0, more)])
    };
    let indented = |id: &str, entry: &str| ty(id, &["n"], vec![of_n("indent"), of_n(entry)]);
    // What follows on the lines below, when it is there.
    let below = |id: &str, deeper: &str| {
        let deeper = plain(opt(of_n(deeper)));
        ty(id, &["n"], vec![of("trailing"), eol(), deeper])
    };
    let deeper = || {
        when(
            "next.spaces.length > n",
            plain(user("block", &["next.spaces.length"])),
        )
    };
    let level = when(
        "next.spaces.length == n",
        named("seq", user("sequence", &["n"])),
    );
    let quoted = |id: &str, quote: &[u8], plain_bytes: ByteSet, other: What| {
        let inside = either([run(plain_bytes, 1), other]);
        let inside = many(0, plain(inside));
        ty(id, &[], vec![plain(lit(quote)), inside, plain(lit(quote))])
    };

    let file = vec![
        blanks(),
        plain(opt(of("marker"))),
        plain(user("block", &["0"])),
        blanks(),
        of("trailing"),
        plain(end()),
    ];
    let types = vec![
        ty(
            "blank",
            &[],
            vec![plain(run(SPACE, 0)), comment(), plain(newline())],
        ),
        ty("trailing", &[], vec![plain(run(SPACE, 0)), comment()]),
        ty("comment", &[], vec![plain(lit(b"#")), plain(run(line, 0))]),
        ty(
            "marker",
            &[],
            vec![plain(lit(b"---")), plain(run(SPACE, 0)), plain(newline())],
        ),
        quoted("single", b"'", ByteSet::of(b"'\r\n").inverted(), lit(b"''")),
        quoted(
            "double",
            b"\"",
            ByteSet::of(b"\"\\\r\n").inverted(),
            user("escape", &[]),
        ),
        ty(
            "escape",
            &[],
            vec![plain(lit(b"\\")), plain(exactly(line, 1))],
        ),
        ty(
            "unquoted",
            &[],
            vec![
                plain(not(exactly(not_plain, 1))),
                many(1, plain(either([run(word, 1), user("inner_spaces", &[])]))),
            ],
        ),
        ty(
            "inner_spaces",
            &[],
            vec![plain(run(SPACE, 1)), plain(ahead(exactly(word_start, 1)))],
        ),
        ty(
            "bare_key",
            &[],
            vec![
                plain(not(lit(b"\t"))),
                plain(run(ByteSet::of(b"\r\n:#").inverted(), 1)),
            ],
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
                named("seq", user("sequence", &["n"])),
                named("map", user("mapping", &["n"])),
            ]))],
        ),
        entries("mapping", blanks(), "map_line", "map_line"),
        entries("sequence", blanks(), "seq_line", "seq_line"),
        indented("map_line", "map_entry"),
        indented("seq_line", "seq_entry"),
        ty(
            "map_entry",
            &["n"],
            vec![
                named("key", key()),
                plain(lit(b":")),
                plain(choice([of("value_here"), of_n("value_below")])),
            ],
        ),
        ty(
            "value_here",
            &[],
            vec![
                plain(run(SPACE, 1)),
                named("value", scalar()),
                of("trailing"),
                eol(),
            ],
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
        // An item that is itself a mapping or a sequence is indented by the
        // column it starts at.
        ty(
            "item_here",
            &["n"],
            vec![
                named("spaces", run(SPACE, 1)),
                plain(choice([
                    named("seq", user("compact_seq", &["n + 1 + spaces.length"])),
                    named("map", user("compact_map", &["n + 1 + spaces.length"])),
                    of("scalar_item"),
                ])),
            ],
        ),
        entries(
            "compact_seq",
            plain(ahead(user("dash", &[]))),
            "seq_entry",
            "seq_line",
        ),
        entries(
            "compact_map",
            plain(ahead(user("key_colon", &[]))),
            "map_entry",
            "map_line",
        ),
        ty("dash", &[], vec![plain(lit(b"-")), of("after")]),
        ty(
            "key_colon",
            &[],
            vec![plain(key()), plain(lit(b":")), of("after")],
        ),
        ty(
            "after",
            &[],
            vec![plain(either([exactly(ByteSet::of(b" \r\n"), 1), end()]))],
        ),
        ty(
            "scalar_item",
            &[],
            vec![named("item", scalar()), of("trailing"), eol()],
        ),
    ];
    Library::alone(Type {
        types,
        ..ty("yaml", &[], file)
    })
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
