//! `process` above the grammar of Kaitai: on a composite, on what a use
//! gives for a type parameter, on as many elements as read, and on text.
//!
//! What a description of Kaitai says with `process` is tested from
//! `trame-ksy`, where it can be written: here are the models that no
//! description writes.

use trame_core::expr::parse;
use trame_core::hash::Hash;
use trame_core::json::json;
use trame_core::lower::lower;
use trame_core::model::{
    Attr, Endian, Extent, Library, Number, Param, Process, Repeat, Size, Switch, Text, Type, What,
};
use trame_core::plan::{self, ByteSet};
use trame_core::prim::{Kind, Order, Prim};

fn ty(id: &str, params: &[&str], seq: Vec<Attr>) -> Type {
    let param = |id: &&str| Param {
        id: id.to_string(),
        ty: None,
        enum_name: None,
    };
    Type {
        id: id.into(),
        params: params.iter().map(param).collect(),
        endian: Some(Endian::Fixed(Order::Little)),
        seq,
        ..Type::default()
    }
}

fn named(id: &str, what: What) -> Attr {
    Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    }
}

/// An unsigned number of so many bytes, in the byte order of its type.
fn number(bytes: usize) -> What {
    match bytes {
        1 => What::Number(Number::Exact(Prim::U8)),
        _ => What::Number(Number::Default {
            kind: Kind::Unsigned,
            bytes,
        }),
    }
}

fn sized(attr: Attr, size: &str) -> Attr {
    let extent = Extent::Sized {
        size: Size::Bytes(parse(size).unwrap()),
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..attr
    }
}

/// Each byte xored with a key, before the field is read.
fn xored(attr: Attr, key: &str) -> Attr {
    Attr {
        process: Some(Process::Xor(parse(key).unwrap())),
        ..attr
    }
}

/// Lower-case letters, one at least.
fn word() -> What {
    What::Text(Text::Run {
        set: ByteSet::span(b'a', b'z'),
        min: 1,
        max: None,
    })
}

/// A string after its length, which counts `extra` bytes besides the text.
fn string_after_length() -> Type {
    let text = What::Str {
        encoding: Some("UTF-8".into()),
        zero_ended: false,
    };
    let seq = vec![
        named("length", number(2)),
        sized(named("text", text), "length - extra"),
    ];
    ty("string_after_length", &["extra"], seq)
}

/// Anything, in so many bytes that are xored with a key.
fn hidden() -> Type {
    let value = sized(named("value", What::TypeParam("value".into())), "length");
    let seq = vec![named("length", number(1)), xored(value, "0x20")];
    Type {
        type_params: vec!["value".into()],
        ..ty("hidden", &[], seq)
    }
}

/// A library whose first description is made with the hashes of these
/// composites.
fn using<const N: usize>(composites: [Type; N], root: impl Fn([Hash; N]) -> Type) -> Library {
    let mut library = Library::alone(Type::default());
    let hashes = composites.map(|composite| library.define(composite));
    library.roots[0] = root(hashes);
    library
}

fn refused(library: &Library) -> Vec<String> {
    let all = lower(library).expect_err("refused");
    all.iter().map(|one| one.to_string()).collect()
}

/// The data that the plan of a structure finds in an input, when it
/// matches all of it.
fn data(library: &Library, input: &[u8]) -> Option<String> {
    let lowered = lower(library).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        panic!("{refused:?}")
    });
    let parsed = plan::run(&lowered.plan, input).unwrap()?;
    assert_eq!(parsed.end, input.len());
    Some(json(&lowered, &parsed, input).unwrap())
}

#[test]
fn a_composite_is_read_in_the_bytes_decoded_for_its_field() {
    let library = using([string_after_length()], |[string]| {
        let body = What::Composite {
            hash: string,
            args: vec![parse("extra").unwrap()],
            types: vec![],
        };
        let seq = vec![
            named("extra", number(1)),
            named("size", number(1)),
            xored(sized(named("body", body), "size"), "0x20"),
            named("after", number(1)),
        ];
        ty("t", &[], seq)
    });
    // `\x05\0abc` xored with 0x20, in six bytes: the composite need not
    // fill them, and its length counts the two bytes that say it.
    let input = b"\x02\x06\x25\x20ABC\xff\x07";
    assert_eq!(
        data(&library, input).as_deref(),
        Some(r#"{"extra":2,"size":6,"body":{"length":5,"text":"abc"},"after":7}"#)
    );
    // As they stand the bytes say a length that they do not hold.
    let plain = using([string_after_length()], |[string]| {
        let body = What::Composite {
            hash: string,
            args: vec![parse("extra").unwrap()],
            types: vec![],
        };
        let seq = vec![
            named("extra", number(1)),
            named("size", number(1)),
            sized(named("body", body), "size"),
            named("after", number(1)),
        ];
        ty("t", &[], seq)
    });
    assert_eq!(data(&plain, input), None);
    assert_eq!(
        data(&plain, b"\x02\x06\x05\0abc\xff\x07").as_deref(),
        Some(r#"{"extra":2,"size":6,"body":{"length":5,"text":"abc"},"after":7}"#)
    );
}

#[test]
fn what_a_use_gives_is_read_in_the_bytes_that_the_composite_decodes() {
    let inner = || {
        ty(
            "inner",
            &[],
            vec![named("x", number(1)), named("y", number(2))],
        )
    };
    let over = |given: What| {
        using([hidden()], |[hidden]| {
            let held = What::Composite {
                hash: hidden,
                args: vec![],
                types: vec![given.clone()],
            };
            Type {
                types: vec![inner()],
                ..ty(
                    "t",
                    &[],
                    vec![named("held", held), named("after", number(1))],
                )
            }
        })
    };
    // A type: its fields are found in the decoded bytes.
    let of_type = over(What::User {
        path: vec!["inner".into()],
        args: vec![],
    });
    assert_eq!(
        data(&of_type, b"\x03\x21\x22\x20\x09").as_deref(),
        Some(r#"{"held":{"length":3,"value":{"x":1,"y":2}},"after":9}"#)
    );
    // The structure must be in them: two bytes are one too few.
    assert_eq!(data(&of_type, b"\x02\x21\x22\x20\x09"), None);
    // A number is not bytes, nor a type: Kaitai decodes for those alone.
    // The use that gives it is the one refused.
    assert_eq!(
        refused(&over(number(1))),
        ["hidden<u1>/value: process/on a number"]
    );
}

#[test]
fn each_of_as_many_elements_as_read_is_decoded() {
    let pairs = Attr {
        repeat: Some(Repeat::Many { min: 1 }),
        ..xored(sized(named("pairs", What::Bytes), "2"), "0x20")
    };
    let root = ty("t", &[], vec![pairs, named("last", number(1))]);
    let library = Library::alone(root);
    assert_eq!(
        data(&library, b"ABCD\x07").as_deref(),
        Some(r#"{"pairs":["6162","6364"],"last":7}"#)
    );
    // One element at least, of two bytes.
    assert_eq!(data(&library, b"A"), None);
}

#[test]
fn a_decoded_field_is_found_where_text_takes_a_field_out_before_it() {
    // What is read ahead is no field of the plan: the fields that follow
    // are numbered again, those in decoded bytes as the others.
    let ahead = named("ahead", What::Text(Text::Ahead(Box::new(word()))));
    let seq = vec![
        ahead,
        xored(sized(named("body", What::Bytes), "2"), "0x20"),
        named("after", number(1)),
    ];
    let library = Library::alone(ty("t", &[], seq));
    assert_eq!(
        data(&library, b"ab\x07").as_deref(),
        Some(r#"{"body":"4142","after":7}"#)
    );
    assert_eq!(data(&library, b"AB\x07"), None);
}

#[test]
fn text_is_read_in_the_decoded_bytes_of_a_type() {
    // A type that is text, read in bytes that are counted and decoded: the
    // data is the text that the bytes decode to, not what stands in the
    // file at the same places.
    let over = |words: Type| {
        let body = What::User {
            path: vec![words.id.clone()],
            args: vec![],
        };
        let seq = vec![
            named("size", number(1)),
            xored(sized(named("body", body), "size"), "0x20"),
            named("after", number(1)),
        ];
        Library::alone(Type {
            types: vec![words],
            ..ty("t", &[], seq)
        })
    };
    let space = What::Magic(b" ".to_vec());
    let named_words = ty(
        "words",
        &[],
        vec![
            named("first", word()),
            Attr::new(space.clone()),
            named("second", word()),
        ],
    );
    let input = b"\x05AB\x00CD\x07";
    assert_eq!(
        data(&over(named_words), input).as_deref(),
        Some(r#"{"size":5,"body":{"first":"ab","second":"cd"},"after":7}"#)
    );
    // Nothing has a name: the field is the text it read.
    let bare = ty(
        "words",
        &[],
        vec![Attr::new(word()), Attr::new(space), Attr::new(word())],
    );
    assert_eq!(
        data(&over(bare.clone()), input).as_deref(),
        Some(r#"{"size":5,"body":"ab cd","after":7}"#)
    );
    // What is text once decoded is not text as it stands.
    assert_eq!(data(&over(bare), b"\x05ab cd\x07"), None);
}

#[test]
fn text_is_not_decoded() {
    // A piece of text is not counted: it has no bytes to decode before it
    // is read.
    let one = |attr: Attr| refused(&Library::alone(ty("t", &[], vec![attr])));
    assert_eq!(
        one(xored(named("word", word()), "0x20")),
        ["t/word: process/on text"]
    );
    // Nor is text that is one of several types, in bytes that are
    // counted: text is read in neither.
    let choice = What::Switch(Switch {
        on: parse("1").unwrap(),
        cases: vec![(Some(parse("1").unwrap()), word())],
    });
    assert_eq!(
        one(xored(sized(named("word", choice), "4"), "0x20")),
        [
            "t/word: process/on text",
            "t/word: text/in bytes that are counted or ended"
        ]
    );
    // An alternative says how it is decoded, and is refused by that name.
    let alternatives = |process| {
        let alternative = Attr {
            process: Some(process),
            ..named("low", word())
        };
        named("word", What::Text(Text::Choice(vec![alternative])))
    };
    assert_eq!(
        one(alternatives(Process::Xor(parse("0x20").unwrap()))),
        ["t/word: process/xor"]
    );
    assert_eq!(one(alternatives(Process::Zlib)), ["t/word: process/zlib"]);
}
