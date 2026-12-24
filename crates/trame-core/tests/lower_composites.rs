//! Composites lowered from the model: a description used by its hash, with
//! the values and the types it is given.

mod by_hand;
mod composite_json;
#[allow(dead_code)]
mod text_inputs;

use composite_json::json_with_a_composite;
use text_inputs::{cut_and_altered, json_known, json_made};
use trame_core::expr::parse;
use trame_core::hash::Hash;
use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_GIVEN_DEPTH, MAX_USES, Reading, lower};
use trame_core::model::{
    Attr, Endian, Extent, Instance, InstanceBody, Library, Number, Param, Repeat, Size, Switch,
    Text, Type, What, known,
};
use trame_core::plan::{self, ByteSet, Error, MAX_DEPTH, Plan, Span};
use trame_core::prim::{Kind, Order, Prim};

// Structures.

fn ty(id: &str, params: &[&str], seq: Vec<Attr>) -> Type {
    let param = |id: &&str| Param {
        id: id.to_string(),
        ty: None,
        enum_name: None,
    };
    Type {
        id: id.into(),
        params: params.iter().map(param).collect(),
        seq,
        ..Type::default()
    }
}

/// A composite that is given types, read in little-endian.
fn generic(id: &str, type_params: &[&str], seq: Vec<Attr>) -> Type {
    Type {
        endian: Some(Endian::Fixed(Order::Little)),
        type_params: type_params.iter().map(|name| name.to_string()).collect(),
        ..ty(id, &[], seq)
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

fn user(name: &str, args: &[&str]) -> What {
    What::User {
        path: vec![name.into()],
        args: args.iter().map(|arg| parse(arg).unwrap()).collect(),
    }
}

fn param(name: &str) -> What {
    What::TypeParam(name.into())
}

fn given(hash: Hash, types: Vec<What>) -> What {
    let args = Vec::new();
    What::Composite { hash, args, types }
}

fn with(hash: Hash, args: &[&str], types: Vec<What>) -> What {
    let args = args.iter().map(|arg| parse(arg).unwrap()).collect();
    What::Composite { hash, args, types }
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

fn times(count: &str, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Times(parse(count).unwrap())),
        ..attr
    }
}

/// A string after its length: `extra` is what the length counts besides
/// the text. As the one of the model, without what says how its length
/// follows from its text, which nothing reads yet.
fn string_after_length() -> Type {
    let text = What::Str {
        encoding: Some("UTF-8".into()),
        zero_ended: false,
    };
    let seq = vec![
        named("length", number(2)),
        sized(named("text", text), "length - extra"),
    ];
    Type {
        endian: Some(Endian::Fixed(Order::Little)),
        ..ty("string_after_length", &["extra"], seq)
    }
}

/// A list of anything after its count.
fn list_after_count() -> Type {
    let seq = vec![
        named("count", number(2)),
        times("count", named("items", param("item"))),
    ];
    generic("list_after_count", &["item"], seq)
}

/// Anything after a tag and its length.
fn tag_length_value() -> Type {
    let seq = vec![
        named("tag", number(1)),
        named("length", number(2)),
        sized(named("value", param("value")), "length"),
    ];
    generic("tag_length_value", &["value"], seq)
}

/// A library whose first description is made with the hashes of these
/// composites.
fn using<const N: usize>(composites: [Type; N], root: impl Fn([Hash; N]) -> Type) -> Library {
    let mut library = Library::alone(Type::default());
    let hashes = composites.map(|composite| library.define(composite));
    library.roots[0] = root(hashes);
    library
}

fn big(root: Type) -> Type {
    Type {
        endian: Some(Endian::Fixed(Order::Big)),
        ..root
    }
}

fn lowered(library: &Library) -> Lowered {
    lower(library).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        panic!("{refused:?}")
    })
}

fn refused(library: &Library) -> Vec<String> {
    let all = lower(library).expect_err("refused");
    all.iter().map(|one| one.to_string()).collect()
}

/// The data that the plan of a structure finds in an input, when it
/// matches all of it.
fn data(library: &Library, input: &[u8]) -> Option<String> {
    let lowered = lowered(library);
    let parsed = plan::run(&lowered.plan, input).unwrap()?;
    assert_eq!(parsed.end, input.len());
    Some(json(&lowered, &parsed, input).unwrap())
}

/// The names of the rules of the plan of a structure.
fn rules(library: &Library) -> Vec<String> {
    let rules = lowered(library).plan.rules;
    rules.into_iter().map(|rule| rule.name).collect()
}

// What is read.

#[test]
fn a_composite_is_read_with_the_values_it_is_given() {
    let library = using([string_after_length()], |[string]| {
        let seq = vec![
            named("extra", number(1)),
            named("first", with(string, &["0"], vec![])),
            named("second", with(string, &["extra"], vec![])),
        ];
        ty("names", &[], seq)
    });
    // The second length counts its own two bytes: the use says so with a
    // value of the type that writes it.
    assert_eq!(
        data(&library, b"\x02\x03\0abc\x05\0xyz").as_deref(),
        Some(concat!(
            r#"{"extra":2,"first":{"length":3,"text":"abc"},"#,
            r#""second":{"length":5,"text":"xyz"}}"#,
        ))
    );
    assert_eq!(data(&library, b"\x02\x03\0abc\x05\0xy"), None);
    // Another value, another length of the text.
    let read = plan::run(&lowered(&library).plan, b"\x03\x03\0abc\x05\0xyz").unwrap();
    assert_eq!(read.map(|read| read.end), Some(10));
    // One composite, used twice: its rule is written once.
    assert_eq!(rules(&library), ["names", "string_after_length"]);
}

#[test]
fn a_type_parameter_reads_what_the_use_gives() {
    let library = using(
        [list_after_count(), string_after_length()],
        |[list, string]| {
            let seq = vec![
                named("numbers", given(list, vec![number(4)])),
                named("strings", given(list, vec![with(string, &["0"], vec![])])),
            ];
            big(ty("lists", &[], seq))
        },
    );
    // The count is read as the composite says, in little-endian, and the
    // numbers as the type that gives them does, in big-endian.
    let input = b"\x02\0\0\0\0\x01\0\0\x01\0\x01\0\x02\0hi";
    assert_eq!(
        data(&library, input).as_deref(),
        Some(concat!(
            r#"{"numbers":{"count":2,"items":[1,256]},"#,
            r#""strings":{"count":1,"items":[{"length":2,"text":"hi"}]}}"#,
        ))
    );
    assert_eq!(data(&library, &input[..input.len() - 1]), None);
    assert_eq!(
        rules(&library),
        [
            "lists",
            "list_after_count<u4be>",
            "list_after_count<string_after_length(0)>",
            "string_after_length",
        ]
    );
}

#[test]
fn each_type_parameter_reads_what_was_given_for_it() {
    let pair = || {
        let seq = vec![named("a", param("a")), named("b", param("b"))];
        generic("pair", &["a", "b"], seq)
    };
    let library = using([pair()], |[pair]| {
        let seq = vec![
            named("one", given(pair, vec![number(1), number(2)])),
            named("other", given(pair, vec![number(2), number(1)])),
        ];
        big(ty("t", &[], seq))
    });
    assert_eq!(
        data(&library, b"\x01\0\x02\0\x03\x04").as_deref(),
        Some(r#"{"one":{"a":1,"b":2},"other":{"a":3,"b":4}}"#)
    );
    assert_eq!(rules(&library), ["t", "pair<u1, u2be>", "pair<u2be, u1>"]);
}

#[test]
fn what_is_given_is_read_in_the_bytes_of_its_field() {
    let point = || {
        let seq = vec![named("x", number(2)), named("y", number(2))];
        ty("point", &[], seq)
    };
    let library = using(
        [tag_length_value(), list_after_count()],
        |[record, list]| {
            let seq = vec![
                named("point", given(record, vec![user("point", &[])])),
                named("bytes", given(record, vec![given(list, vec![number(1)])])),
                named("number", given(record, vec![number(2)])),
            ];
            Type {
                endian: Some(Endian::Fixed(Order::Little)),
                types: vec![point()],
                ..ty("records", &[], seq)
            }
        },
    );
    // A value need not fill the bytes that its length counts: the list
    // leaves one, and the number two.
    let input = b"\x01\x04\0\x01\0\x02\0\x02\x05\0\x02\0\xaa\xbb\xff\x03\x04\0\x07\0\xff\xff";
    assert_eq!(
        data(&library, input).as_deref(),
        Some(concat!(
            r#"{"point":{"tag":1,"length":4,"value":{"x":1,"y":2}},"#,
            r#""bytes":{"tag":2,"length":5,"value":{"count":2,"items":[170,187]}},"#,
            r#""number":{"tag":3,"length":4,"value":7}}"#,
        ))
    );
    // Nor may it pass them: a list of three in the bytes of two.
    let short = b"\x01\x04\0\x01\0\x02\0\x02\x04\0\x03\0\xaa\xbb\xff\x03\x04\0\x07\0\xff\xff";
    assert_eq!(data(&library, short), None);
    assert_eq!(
        rules(&library),
        [
            "records",
            "tag_length_value<records::point>",
            "tag_length_value<list_after_count<u1>>",
            "tag_length_value<u2le>",
            "list_after_count<u1>",
            "records::point",
        ]
    );
}

#[test]
fn the_same_composite_given_the_same_types_is_written_once() {
    let pair = || {
        // What it is given goes on to the list it uses.
        let list = Library::alone(list_after_count()).hash();
        let seq = vec![
            named("list", given(list, vec![param("a")])),
            named("one", param("a")),
        ];
        generic("pair", &["a"], seq)
    };
    let inner = |list: Hash| {
        let seq = vec![named("more", given(list, vec![number(2)]))];
        Type {
            endian: Some(Endian::Fixed(Order::Big)),
            ..ty("inner", &[], seq)
        }
    };
    let library = using([list_after_count(), pair()], |[list, pair]| {
        let seq = vec![
            named("first", given(list, vec![number(2)])),
            named("second", given(list, vec![number(2)])),
            named("pair", given(pair, vec![number(2)])),
            named("inner", user("inner", &[])),
        ];
        Type {
            endian: Some(Endian::Fixed(Order::Little)),
            types: vec![inner(list)],
            ..ty("t", &[], seq)
        }
    });
    // Four lists of numbers of two bytes: three in the byte order of the
    // first type, one in that of the type inside it.
    assert_eq!(
        rules(&library),
        [
            "t",
            "list_after_count<u2le>",
            "pair<u2le>",
            "t::inner",
            "list_after_count<u2be>",
        ]
    );
    let input = b"\x01\0\x01\0\0\0\x01\0\x02\0\x03\0\x01\0\0\x04";
    assert_eq!(
        data(&library, input).as_deref(),
        Some(concat!(
            r#"{"first":{"count":1,"items":[1]},"second":{"count":0,"items":[]},"#,
            r#""pair":{"list":{"count":1,"items":[2]},"one":3},"#,
            r#""inner":{"more":{"count":1,"items":[4]}}}"#,
        ))
    );
}

#[test]
fn a_composite_is_used_where_text_or_a_choice_of_types_holds_it() {
    let library = using([list_after_count()], |[list]| {
        let numbers = Attr::new(given(list, vec![number(1)]));
        let choice = What::Text(Text::Choice(vec![
            Attr::new(What::Magic(b"-".to_vec())),
            named("numbers", given(list, vec![number(1)])),
        ]));
        let either = What::Switch(Switch {
            on: parse("kind").unwrap(),
            cases: vec![
                (Some(parse("1").unwrap()), numbers.what),
                (None, user("empty", &[])),
            ],
        });
        let seq = vec![
            named("kind", number(1)),
            named("chosen", either),
            named("then", choice),
        ];
        Type {
            types: vec![ty("empty", &[], vec![])],
            ..ty("t", &[], seq)
        }
    });
    assert_eq!(
        data(&library, b"\x01\x02\0\x07\x08-").as_deref(),
        Some(r#"{"kind":1,"chosen":{"count":2,"items":[7,8]},"then":"2d"}"#)
    );
    assert_eq!(
        data(&library, b"\x02\x01\0\x09").as_deref(),
        Some(r#"{"kind":2,"chosen":{},"then":{"numbers":{"count":1,"items":[9]}}}"#)
    );
    assert_eq!(rules(&library).len(), 3);
}

#[test]
fn a_type_that_holds_itself_through_a_composite_goes_as_deep_as_the_engine() {
    // A tree: each node is a list of nodes.
    let library = using([list_after_count()], |[list]| {
        let node = ty(
            "node",
            &[],
            vec![named("children", given(list, vec![user("node", &[])]))],
        );
        Type {
            types: vec![node],
            ..ty("t", &[], vec![named("root", user("node", &[]))])
        }
    });
    assert_eq!(
        data(&library, b"\x02\0\0\0\x01\0\0\0").as_deref(),
        Some(concat!(
            r#"{"root":{"children":{"count":2,"items":["#,
            r#"{"children":{"count":0,"items":[]}},"#,
            r#"{"children":{"count":1,"items":[{"children":{"count":0,"items":[]}}]}}]}}}"#,
        ))
    );
    // Each node with one child, 100 000 deep: an error, and no crash.
    let lowered = lowered(&library);
    let deep = [1u8, 0].repeat(100_000);
    assert_eq!(plan::run(&lowered.plan, &deep), Err(Error::TooDeep));
    let nested = |depth: usize| [[1u8, 0].repeat(depth), vec![0, 0]].concat();
    let ends = |depth: usize| plan::run(&lowered.plan, &nested(depth)).map(|found| found.is_some());
    let first = (1..1_024)
        .find(|depth| ends(*depth).is_err())
        .expect("no depth is refused");
    assert!(first > 100, "{first}");
    assert_eq!(ends(first - 1), Ok(true));
    assert_eq!(ends(first), Err(Error::TooDeep));
}

#[test]
fn a_composite_starts_at_a_byte_and_shares_none() {
    let bits = |width: u8| What::Bits { width, order: None };
    let nibbles = || {
        let seq = vec![named("a", bits(4)), named("b", bits(4))];
        generic("nibbles", &[], seq)
    };
    let half = || generic("half", &[], vec![named("a", bits(4))]);
    // What the bits before it left of their byte is passed.
    let library = using([nibbles()], |[nibbles]| {
        let seq = vec![
            named("x", bits(4)),
            named("c", given(nibbles, vec![])),
            named("y", number(1)),
        ];
        ty("t", &[], seq)
    });
    assert_eq!(
        data(&library, b"\xa0\xbc\x07").as_deref(),
        Some(r#"{"x":10,"c":{"a":11,"b":12},"y":7}"#)
    );
    let library = using([wrap()], |[wrap]| {
        let seq = vec![
            named("x", bits(4)),
            named("c", given(wrap, vec![number(1)])),
            named("y", bits(4)),
        ];
        ty("t", &[], seq)
    });
    assert_eq!(
        data(&library, b"\xa0\x07\xb0").as_deref(),
        Some(r#"{"x":10,"c":{"x":7},"y":11}"#)
    );
    // What it leaves of its last byte is dropped by whole bytes after it,
    // and bits after it would go on in that byte: as for a type by name.
    let after = |next: What| {
        using([half()], |[half]| {
            let seq = vec![named("c", given(half, vec![])), named("y", next.clone())];
            ty("t", &[], seq)
        })
    };
    assert_eq!(
        data(&after(number(1)), b"\xa0\x07").as_deref(),
        Some(r#"{"c":{"a":10},"y":7}"#)
    );
    assert_eq!(
        refused(&after(bits(4))),
        ["t/c: bits/that end inside a byte of a shared stream"]
    );
}

/// A composite: rows of anything after their count and a width for each.
fn table() -> Type {
    let seq = vec![
        named("count", number(2)),
        times("count", named("widths", number(1))),
        times("count", named("rows", param("row"))),
    ];
    generic("table", &["row"], seq)
}

#[test]
fn the_parent_of_a_type_that_is_given_is_the_use_that_reads_it() {
    let row = |size: &str| ty("row", &[], vec![sized(named("cells", What::Bytes), size)]);
    let last = "_parent.widths[_parent.count - 1]";
    let library = using([table()], |[table]| {
        let seq = vec![
            named("first", given(table, vec![user("row", &[])])),
            named("second", given(table, vec![user("row", &[])])),
        ];
        Type {
            types: vec![row(last)],
            ..ty("t", &[], seq)
        }
    });
    // One use, written twice: each time the rows are as wide as the last
    // width of the table that reads them.
    assert_eq!(
        data(&library, b"\x02\0\x01\x02abcd\x01\0\x01e").as_deref(),
        Some(concat!(
            r#"{"first":{"count":2,"widths":[1,2],"rows":[{"cells":"6162"},{"cells":"6364"}]},"#,
            r#""second":{"count":1,"widths":[1],"rows":[{"cells":"65"}]}}"#,
        ))
    );
    assert_eq!(rules(&library), ["t", "table<t::row>", "t::row"]);
    // Given to two uses, the type has no one parent: what needs to know
    // which is refused, and what each reader can say for itself is not.
    let twice = |size: &str| {
        using([table(), list_after_count()], |[table, list]| {
            let seq = vec![
                named("table", given(table, vec![user("row", &[])])),
                named("list", given(list, vec![user("row", &[])])),
            ];
            Type {
                types: vec![row(size)],
                ..ty("t", &[], seq)
            }
        })
    };
    assert_eq!(
        refused(&twice(last)),
        ["t::row/cells: expr/element of an array"]
    );
    assert_eq!(
        data(&twice("_parent.count"), b"\x01\0\x07a\x02\0bcde").as_deref(),
        Some(concat!(
            r#"{"table":{"count":1,"widths":[7],"rows":[{"cells":"61"}]},"#,
            r#""list":{"count":2,"items":[{"cells":"6263"},{"cells":"6465"}]}}"#,
        ))
    );
}

#[test]
fn text_and_composites_meet_in_the_data() {
    // Anything, then as many more as there are commas.
    let separated = || {
        let next = vec![
            Attr::new(What::Magic(b",".to_vec())),
            named("item", param("item")),
        ];
        let more = Attr {
            repeat: Some(Repeat::Many { min: 0 }),
            ..named("others", user("next", &[]))
        };
        let mut separated = generic(
            "separated",
            &["item"],
            vec![named("first", param("item")), more],
        );
        separated.types = vec![ty("next", &[], next)];
        separated
    };
    let letters = What::Text(Text::Run {
        set: ByteSet::span(b'a', b'z'),
        min: 1,
        max: None,
    });
    let library = using([separated()], |[separated]| {
        let seq = vec![
            Attr::new(What::Magic(b"[".to_vec())),
            named("words", given(separated, vec![user("word", &[])])),
            Attr::new(What::Magic(b"]".to_vec())),
        ];
        Type {
            types: vec![ty("word", &[], vec![Attr::new(letters.clone())])],
            ..ty("t", &[], seq)
        }
    });
    // The use is text as its composite is given text: the brackets and
    // the commas are no fields, and a word, which holds no name, is one
    // string.
    assert_eq!(
        data(&library, b"[ab,c,def]").as_deref(),
        Some(r#"{"words":{"first":"ab","others":[{"item":"c"},{"item":"def"}]}}"#)
    );
    assert_eq!(
        data(&library, b"[ab]").as_deref(),
        Some(r#"{"words":{"first":"ab","others":[]}}"#)
    );
    assert_eq!(data(&library, b"[ab,]"), None);
    // The fields of a use are named after it: the repeated one is a field
    // and so is each of its elements.
    let fields = lowered(&library).plan.fields;
    assert_eq!(
        fields,
        [
            "t/words",
            "separated<t::word>/first",
            "separated<t::word>/others",
            "separated<t::word>/others",
            "separated<t::word>::next/item",
        ]
    );
    // What a text holds is found through a type parameter too: the
    // alternative has no name, so its choice is the string.
    let maybe = || {
        let either = What::Text(Text::Choice(vec![
            Attr::new(param("item")),
            Attr::new(What::Magic(b"-".to_vec())),
        ]));
        generic("maybe", &["item"], vec![named("x", either)])
    };
    let library = using([maybe()], |[maybe]| {
        let seq = vec![named("word", given(maybe, vec![user("word", &[])]))];
        Type {
            types: vec![ty("word", &[], vec![Attr::new(letters.clone())])],
            ..ty("t", &[], seq)
        }
    });
    assert_eq!(
        data(&library, b"ab").as_deref(),
        Some(r#"{"word":{"x":"ab"}}"#)
    );
    assert_eq!(
        data(&library, b"-").as_deref(),
        Some(r#"{"word":{"x":"-"}}"#)
    );
    // Given a number, it is text no more: every piece is a field.
    let library = using([separated()], |[separated]| {
        let seq = vec![named("bytes", given(separated, vec![number(1)]))];
        ty("t", &[], seq)
    });
    assert_eq!(
        data(&library, b"a,b").as_deref(),
        Some(r#"{"bytes":{"first":97,"others":[{"_unnamed0":"2c","item":98}]}}"#)
    );
}

// JSON written with a composite, against the plan written by hand.

/// Where a plan stops in an input, and what it finds there, each field in
/// the word that `named` has for it.
type Found = (usize, Vec<by_hand::Found>);

fn found(
    plan: &Plan,
    named: impl Fn(usize) -> Option<String>,
    input: &[u8],
) -> Result<Option<Found>, Error> {
    let parsed = plan::run(plan, input)?;
    Ok(parsed.map(|parsed| {
        let word = |span: &Span| {
            let word = named(span.field as usize)?;
            Some((word, span.start as usize, span.end as usize))
        };
        (parsed.end, parsed.spans.iter().filter_map(word).collect())
    }))
}

#[test]
fn json_written_with_a_composite_reads_what_the_plan_by_hand_reads() {
    let library = json_with_a_composite();
    let lowered = lowered(&library);
    let by_hand = plan::known::json();
    let (mut matched, mut not) = (0, 0);
    let meaning = |field: usize| match &lowered.fields[field].reading {
        Reading::Means(meaning) => Some(by_hand::word(meaning)),
        _ => None,
    };
    let name = |field: usize| Some(by_hand.fields[field].clone());
    // The two match the same inputs and stop at the same byte, and find the
    // same maps, lists and scalars at the same places.
    let mut agree = |input: &[u8]| {
        let shown = String::from_utf8_lossy(input);
        let ours = found(&lowered.plan, meaning, input);
        let ours = ours.unwrap_or_else(|error| panic!("{error}: {shown}"));
        let theirs = found(&by_hand, name, input);
        let theirs = theirs.unwrap_or_else(|error| panic!("{error}: {shown}"));
        let ours = ours.map(|(end, found)| (end, by_hand::of_the_model(found)));
        let theirs = theirs.map(|(end, found)| (end, by_hand::of_the_plan(input, found)));
        assert_eq!(ours, theirs, "{shown}");
        match theirs {
            Some(_) => matched += 1,
            None => not += 1,
        }
    };
    // What the tests of the plans use, two files written for these tests,
    // and 300 texts made from seed 1: each as it is, then cut and altered
    // at every place.
    let written = [text_inputs::MENU.to_vec(), text_inputs::EDGE.to_vec()];
    for input in [json_known(), written.to_vec(), json_made(1, 300)].concat() {
        cut_and_altered(&input, b"\"\\,}]0 e", &mut agree);
    }
    // The inputs of the three tests of JSON as the model writes it, which
    // count each input as it is twice: 318 that match and 32 that do not.
    let there = (2_672 + 2_449 + 17_774, 8_404 + 5_075 + 52_203);
    assert_eq!((matched, not), (there.0 - 318, there.1 - 32));
    assert_eq!((matched, not), (22_577, 65_650));
    // One use for the members and one for the values, each with the type
    // inside it.
    let names = rules(&library);
    let uses: Vec<&String> = names.iter().filter(|name| name.contains('<')).collect();
    assert_eq!(
        uses,
        [
            "held<json::value>",
            "held<json::value>::next",
            "held<json::member>",
            "held<json::member>::next",
        ]
    );
    // What the composite holds is a piece of the map or of the list that it
    // is used in, given the data of JSON as the model writes it.
    assert_eq!(
        data(&library, br#"{"a": [1, "b"], "c": {}}"#).as_deref(),
        Some(r#"{"a":[1,"b"],"c":{}}"#)
    );
}

#[test]
fn json_written_with_a_composite_nested_too_deep_is_an_error() {
    let lowered = lowered(&json_with_a_composite());
    let nested = |depth: usize| [vec![b'['; depth], vec![b']'; depth]].concat();
    let end = |input: &[u8]| plan::run(&lowered.plan, input).map(|read| read.map(|read| read.end));
    let ends = |depth: usize| end(&nested(depth));
    let first = (1..MAX_DEPTH)
        .find(|depth| ends(*depth).is_err())
        .expect("no depth of JSON is refused");
    // A level of JSON is one rule more than without the composite, which
    // gives up at 114.
    assert_eq!(first, 94);
    assert_eq!(ends(first - 1), Ok(Some(2 * (first - 1))));
    for depth in [first, first + 1, MAX_DEPTH, 100_000] {
        assert_eq!(ends(depth), Err(Error::TooDeep), "{depth}");
    }
    assert_eq!(end(&vec![b'['; 100_000]), Err(Error::TooDeep));
}

// What is refused.

#[test]
fn a_use_that_cannot_be_read_is_refused_by_name() {
    let one = |what: fn(Hash) -> What| {
        let library = using([list_after_count()], |[list]| {
            let inner = ty("inner", &["n"], vec![named("x", number(1))]);
            Type {
                types: vec![inner],
                ..ty(
                    "t",
                    &[],
                    vec![named("n", number(1)), named("x", what(list))],
                )
            }
        });
        refused(&library)
    };
    assert_eq!(
        one(|_| given(Hash::of(b"none"), vec![])),
        ["t/x: composite/not found"]
    );
    let types = ["t/x: composite/types that do not match its type parameters"];
    assert_eq!(one(|list| given(list, vec![])), types);
    assert_eq!(one(|list| given(list, vec![number(1), number(1)])), types);
    assert_eq!(
        one(|list| with(list, &["1"], vec![number(1)])),
        ["t/x: type/arguments that do not match its parameters"]
    );
    assert_eq!(
        one(|list| given(list, vec![What::Bytes])),
        ["t/x: composite/given what cannot be given"]
    );
    assert_eq!(
        one(|list| given(list, vec![user("nowhere", &[])])),
        ["t/x: type/not found"]
    );
    // Nothing carries a value from where the use is written to where the
    // type is read.
    assert_eq!(
        one(|list| given(list, vec![user("inner", &["n"])])),
        ["t/x: composite/type given with an argument that is not a constant"]
    );
    assert!(
        lower(&using([list_after_count()], |[list]| {
            let inner = ty("inner", &["n"], vec![named("x", number(1))]);
            let seq = vec![named("x", given(list, vec![user("inner", &["3"])]))];
            Type {
                types: vec![inner],
                ..ty("t", &[], seq)
            }
        }))
        .is_ok()
    );
    // The type that writes the use says no byte order.
    assert_eq!(
        one(|list| given(list, vec![number(2)])),
        ["t/x: type/number with no byte order"]
    );
    assert_eq!(
        one(|_| param("item")),
        ["t/x: composite/type parameter that is not declared"]
    );
}

#[test]
fn as_many_as_read_of_what_never_moves_is_refused_in_a_use_too() {
    // The rounds read ahead, and nothing else: the model knows it of the
    // composite, and the lowering of each of its uses.
    let ahead = What::Text(Text::Ahead(Box::new(What::Magic(b"-".to_vec()))));
    let rounds = Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        ..named("rounds", ahead)
    };
    let stuck = generic("stuck", &["a"], vec![rounds, named("x", param("a"))]);
    let library = using([stuck], |[stuck]| {
        ty("t", &[], vec![named("c", given(stuck, vec![number(1)]))])
    });
    assert_eq!(
        refused(&library),
        ["stuck<u1>/rounds: text/as many as read of what never moves forward"]
    );
}

#[test]
fn a_composite_takes_nothing_from_the_structure_around_it() {
    let around = |count: &str| {
        let composite = generic("c", &[], vec![times(count, named("x", number(1)))]);
        using([composite], |[c]| {
            let seq = vec![named("n", number(1)), named("c", given(c, vec![]))];
            ty("t", &[], seq)
        })
    };
    assert_eq!(
        refused(&around("_parent.n")),
        ["c/x: expr/_parent of a root"]
    );
    // Its first type is its own.
    assert_eq!(refused(&around("_root.n")), ["c/x: expr/name not found"]);
    // Nor a byte order: a number that says none has none.
    let library = using([ty("c", &[], vec![named("x", number(2))])], |[c]| {
        big(ty("t", &[], vec![named("c", given(c, vec![]))]))
    });
    assert_eq!(refused(&library), ["c/x: type/number with no byte order"]);
}

#[test]
fn what_a_composite_holds_is_not_a_value_yet() {
    let sized_by = |size: &str, what: fn([Hash; 3]) -> Attr| {
        using(
            [string_after_length(), list_after_count(), wrap()],
            |hashes| {
                let seq = vec![what(hashes), sized(named("rest", What::Bytes), size)];
                ty("t", &[], seq)
            },
        )
    };
    // The lowering names a structure by the type its field names: of a
    // composite it says what it says of a choice of types.
    let string = |[string, _, _]: [Hash; 3]| named("c", with(string, &["0"], vec![]));
    assert_eq!(
        refused(&sized_by("c.length", string)),
        ["t/rest: expr/field of a choice of types"]
    );
    let list = |[_, list, _]: [Hash; 3]| named("c", given(list, vec![number(1)]));
    assert_eq!(
        refused(&sized_by("c.items[0]", list)),
        ["t/rest: expr/element of an array"]
    );
    let wraps = |[_, _, wrap]: [Hash; 3]| times("2", named("c", given(wrap, vec![number(1)])));
    assert_eq!(
        refused(&sized_by("c[1].x", wraps)),
        ["t/rest: expr/field of a choice of types"]
    );
    // Nor is its size known.
    let wrapped = |[_, _, wrap]: [Hash; 3]| named("c", given(wrap, vec![number(1)]));
    assert_eq!(
        refused(&sized_by("c._sizeof", wrapped)),
        ["t/rest: expr/_sizeof of what has no fixed size"]
    );
    // A number that is given is read, and is no value either.
    let counted = generic(
        "counted",
        &["a"],
        vec![named("n", param("a")), times("n", named("x", number(1)))],
    );
    let library = using([counted], |[counted]| {
        ty("t", &[], vec![named("c", given(counted, vec![number(1)]))])
    });
    assert_eq!(
        refused(&library),
        ["counted<u1>/x: expr/a structure as a value"]
    );
}

#[test]
fn a_number_is_given_in_a_byte_order_that_is_known() {
    let chosen = Endian::Switch(Switch {
        on: parse("_parent.n").unwrap(),
        cases: vec![
            (Some(parse("1").unwrap()), Order::Big),
            (None, Order::Little),
        ],
    });
    let library = |what: What| {
        using([list_after_count()], |[list]| {
            let inner = Type {
                endian: Some(chosen.clone()),
                ..ty(
                    "inner",
                    &[],
                    vec![named("x", given(list, vec![what.clone()]))],
                )
            };
            let seq = vec![named("n", number(1)), named("inner", user("inner", &[]))];
            Type {
                types: vec![inner],
                ..ty("t", &[], seq)
            }
        })
    };
    assert_eq!(
        refused(&library(number(2))),
        ["t::inner/x: composite/number given under a byte order that a value chooses"]
    );
    // One that says its own is given as it is.
    let exact = What::Number(Number::Exact(Prim::U16Be));
    assert_eq!(
        data(&library(exact), b"\x00\x01\x00\x01\x02").as_deref(),
        Some(r#"{"n":0,"inner":{"x":{"count":1,"items":[258]}}}"#)
    );
}

#[test]
fn a_composite_that_nothing_uses_has_nothing_to_give_its_own() {
    // The first description is a composite: it is read with nothing given.
    // What it uses without its type parameters is read all the same.
    let body = using([list_after_count()], |[list]| {
        let seq = vec![
            named("x", param("a")),
            named("list", given(list, vec![number(1)])),
            named("lists", given(list, vec![param("a")])),
        ];
        generic("c", &["a"], seq)
    });
    assert_eq!(
        refused(&body),
        [
            "c/lists: composite/type parameter that nothing gives",
            "c/x: composite/type parameter that nothing gives",
        ]
    );
    // One that takes types, used by its name, is given none.
    let library = using([], |[]| {
        let inner = Type {
            type_params: vec!["a".into()],
            ..ty("inner", &[], vec![named("x", param("a"))])
        };
        Type {
            types: vec![inner],
            ..ty("t", &[], vec![named("x", user("inner", &[]))])
        }
    });
    assert_eq!(
        refused(&library),
        ["t::inner/x: composite/type parameter that is not declared"]
    );
}

#[test]
fn the_composites_of_the_model_are_refused_for_their_relations_only() {
    for (name, expected) in [
        (
            "names",
            &["string_after_length/length: enrich/relation"][..],
        ),
        (
            "lists",
            &[
                "list_after_count<string_after_length(0)>/count: enrich/relation",
                "list_after_count<u4be>/count: enrich/relation",
                "string_after_length/length: enrich/relation",
            ],
        ),
        (
            "records",
            &[
                "list_after_count<u1>/count: enrich/relation",
                "tag_length_value<list_after_count<u1>>/length: enrich/relation",
                "tag_length_value<records::point>/length: enrich/relation",
            ],
        ),
    ] {
        let all = known::all();
        let (_, library) = all.iter().find(|(known, _)| *known == name).unwrap();
        assert_eq!(refused(library), expected, "{name}");
    }
}

// Bounds.

/// A composite that reads what it is given, and nothing else.
fn wrap() -> Type {
    generic("wrap", &["t"], vec![named("x", param("t"))])
}

/// `depth` composites given to one another around a byte, the one that the
/// field holds being the first.
fn nested(depth: usize) -> Library {
    using([wrap()], |[wrap]| {
        let what = (0..depth).fold(number(1), |what, _| given(wrap, vec![what]));
        ty("t", &[], vec![named("x", what)])
    })
}

#[test]
fn composites_are_given_to_one_another_no_deeper_than_the_bound() {
    // To the bound, each use is a rule that calls the next.
    let deepest = nested(MAX_GIVEN_DEPTH);
    assert_eq!(rules(&deepest).len(), 1 + MAX_GIVEN_DEPTH);
    let innermost = format!("{{\"x\":{}7{}}}", "{\"x\":".repeat(32), "}".repeat(32));
    assert_eq!(data(&deepest, b"\x07"), Some(innermost));
    // Past it, the use is refused where it is written, however deep.
    for depth in [MAX_GIVEN_DEPTH + 1, 100, 2_000, 100_000] {
        let library = nested(depth);
        assert_eq!(
            refused(&library),
            ["t/x: composite/given more than 32 deep"],
            "{depth}"
        );
        // Letting go of it is what would run out of stack.
        std::mem::forget(library);
    }
}

/// `levels` composites, each using the next twice, with what it is given
/// wrapped in one way and in another. The last reads what it is given.
fn doubling(levels: usize) -> Library {
    let mut library = Library::alone(Type::default());
    // A composite is its content, whatever its name: the two differ by
    // the name of their field.
    let wraps = [("left", "x"), ("right", "y")].map(|(id, field)| {
        let wrap = generic(id, &["t"], vec![named(field, param("t"))]);
        library.define(wrap)
    });
    let mut next = library.define(generic("level0", &["t"], vec![named("z", param("t"))]));
    for level in 1..=levels {
        let side = |id: &str, wrap: Hash| {
            let wrapped = given(wrap, vec![param("t")]);
            named(id, given(next, vec![wrapped]))
        };
        let seq = vec![side("a", wraps[0]), side("b", wraps[1])];
        next = library.define(generic(&format!("level{level}"), &["t"], seq));
    }
    library.roots[0] = ty("t", &[], vec![named("x", given(next, vec![number(1)]))]);
    library
}

#[test]
fn a_library_has_no_more_uses_than_the_bound() {
    // Five levels: 1 + 2 + ... + 32 uses of the levels, and a wrap for
    // each use of a level under the first. What a level is given is five
    // wraps deep at the last, though no field writes more than two.
    let few = doubling(5);
    let names = rules(&few);
    assert_eq!(names.len(), 1 + 63 + 62);
    let deepest = "level0<left<left<left<left<left<u1>>>>>>";
    assert!(names.iter().any(|name| name == deepest), "{names:?}");
    let read = plan::run(&lowered(&few).plan, &[0; 32]).unwrap();
    assert_eq!(read.map(|read| read.end), Some(32));
    assert_eq!(plan::run(&lowered(&few).plan, &[0; 31]).unwrap(), None);
    // Twelve levels would be 8 191 uses of the levels alone: the uses stop
    // at the bound, and what is past it is refused where it is read.
    assert_eq!(MAX_USES, 1_024);
    let said = refused(&doubling(12));
    assert!(!said.is_empty());
    for one in &said {
        assert!(one.ends_with(": composite/more than 1024 uses"), "{one}");
    }
}

// Instances that a file may be without.

/// An instance that reads this at a place of the file.
fn placed(id: &str, pos: &str, what: What) -> Instance {
    Instance {
        id: id.into(),
        body: InstanceBody::Read {
            pos: Some(parse(pos).unwrap()),
            io: None,
            attr: Box::new(Attr::new(what)),
        },
    }
}

/// The data of an input, then each instance that was left out of it.
fn told(library: &Library, input: &[u8]) -> String {
    let lowered = lowered(library);
    assert_eq!(lowered.unread, Vec::<String>::new());
    let parsed = plan::run(&lowered.plan, input).unwrap().expect("a match");
    let mut out = json(&lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

#[test]
fn an_instance_of_a_composite_is_read_or_left_out_in_each_use() {
    // Anything, after a byte that says where one more byte is.
    let pointed = Type {
        instances: vec![placed("far", "at", number(1))],
        ..generic(
            "pointed",
            &["one"],
            vec![named("at", number(1)), named("x", param("one"))],
        )
    };
    let library = using([pointed], |[pointed]| {
        let seq = vec![
            named("a", given(pointed, vec![number(2)])),
            named("b", given(pointed, vec![number(1)])),
        ];
        big(ty("t", &[], seq))
    });
    // Each use has the instance of its composite, at its own place.
    assert_eq!(
        told(&library, b"\x04\0\x07\x01\x09"),
        r#"{"a":{"at":4,"x":7,"far":9},"b":{"at":1,"x":9,"far":0}}"#
    );
    // A use whose place is not in the file is read without it, and that
    // is told of that use, by its name.
    assert_eq!(
        told(&library, b"\x04\0\x07\x06\x09"),
        concat!(
            r#"{"a":{"at":4,"x":7,"far":9},"b":{"at":6,"x":9}}"#,
            "; b/far (pointed<u1>/far): its position is not in its stream",
        )
    );
    assert_eq!(
        told(&library, b"\x09\0\x07\x06\x09"),
        concat!(
            r#"{"a":{"at":9,"x":7},"b":{"at":6,"x":9}}"#,
            "; a/far (pointed<u2be>/far): its position is not in its stream",
            "; b/far (pointed<u1>/far): its position is not in its stream",
        )
    );
}

#[test]
fn a_use_that_only_an_instance_reads_is_made_too() {
    let library = using([list_after_count()], |[list]| Type {
        instances: vec![placed("late", "skip", given(list, vec![number(2)]))],
        ..big(ty("t", &[], vec![named("skip", number(1))]))
    });
    let names = rules(&library);
    assert!(names.iter().any(|name| name == "list_after_count<u2be>"));
    assert_eq!(
        told(&library, b"\x02\xff\x02\0\0\x01\x01\0"),
        r#"{"skip":2,"late":{"count":2,"items":[1,256]}}"#
    );
    // The list is not all in the file: it is left out, and told.
    assert_eq!(
        told(&library, b"\x02\xff\x02\0\0\x01\x01"),
        r#"{"skip":2}; late (t/late): the bytes at its position do not match"#
    );
}
