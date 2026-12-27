//! A layer that is a syntax, in a model written by hand: what the run
//! answers of the tree, the bounds that it keeps to, and what the lowering
//! refuses of a model that no description gives.

use std::cell::Cell;
use std::sync::Arc;

use trame_core::contents::Shown;
use trame_core::expr::Expr;
use trame_core::json::json;
use trame_core::lower::{Lowered, Reading, lower};
use trame_core::model::store::MAX_TYPE_DEPTH;
use trame_core::model::{
    Alphabet, Attr, Codec, Extent, Instance, InstanceBody, Layer, Level, Library, Meaning, Size,
    Switch, Text, Type, What, known,
};
use trame_core::plan::{self, Error, Functions, Parsed, most_steps};
use trame_testing::drawn::drawn;
use trame_testing::tag;
use trame_testing::texts::{JSON, YAML};

/// The plan of the record in JSON of the model, and what tells a run what
/// its fields are.
fn record() -> (Arc<Lowered>, Functions) {
    let library = known::record_in_json();
    let lowered = Arc::new(lower(&library).unwrap());
    let shown = Shown::new(Arc::new(library), Arc::clone(&lowered), Vec::new());
    (lowered, Functions::new().telling(Arc::new(shown)))
}

/// A number of two bytes and one of four, in base64, in a text of JSON.
const INPUT: &[u8] = br#"{"other": [1, 2], "payload": "BwAJAAAA"}"#;

fn run(most: u64) -> (Result<Option<Parsed>, Error>, u64) {
    let (lowered, functions) = record();
    let (found, _, steps) = plan::run_with(&lowered.plan, INPUT, most, &functions);
    (found, steps)
}

#[test]
fn the_run_answers_what_a_plan_asks_of_a_tree() {
    let (lowered, _) = record();
    let (found, _) = run(most_steps(INPUT.len()));
    let parsed = found.unwrap().expect("no match");
    assert_eq!(
        json(&lowered, &parsed, INPUT).unwrap(),
        r#"{"document":{"payload":{"id":7,"size":9}}}"#
    );
    // Nobody is asked for the functions that the run answers, and the run
    // is told what its fields are, as one that hands a structure is.
    assert_eq!(lowered.plan.functions().len(), 0);
    assert!(lowered.plan.hands_trees());
    // The text of the leaf, and what it decodes to.
    let texts: Vec<&[u8]> = parsed.streams.iter().map(|one| &*one.bytes).collect();
    assert!(texts.contains(&&b"BwAJAAAA"[..]), "{texts:?}");
    assert!(texts.contains(&&[7, 0, 9, 0, 0, 0][..]), "{texts:?}");
}

#[test]
fn a_run_that_is_not_told_what_its_fields_are_gives_up_by_name() {
    let (lowered, _) = record();
    let found = plan::run(&lowered.plan, INPUT);
    let error = found.expect_err("an answer with nothing to answer from");
    assert_eq!(
        error.to_string(),
        "` tree` is handed a structure, and nothing was given that tells its data"
    );
}

#[test]
fn what_is_asked_of_a_tree_takes_steps_of_the_run() {
    let (lowered, _) = record();
    let (found, taken) = run(most_steps(INPUT.len()));
    let whole = found.unwrap().expect("no match");
    assert_eq!(lowered.left_out(&whole), []);
    // The record is asked for by no field: reading it is tried, with steps
    // of its own, as many as the run was given. With too few steps for the
    // text the run gives up for want of one; with enough for the text
    // there are enough for the record, and the count is that of both.
    let needed = (0..taken).find(|most| run(*most).0.is_ok()).unwrap();
    assert!(needed > 0 && needed < taken, "{needed} of {taken}");
    for most in 0..needed {
        let (found, steps) = run(most);
        assert_eq!(found, Err(Error::TooManySteps { most }));
        assert_eq!(steps, most);
    }
    for most in [needed, needed + 1, taken] {
        let (found, steps) = run(most);
        assert_eq!((found, steps), (Ok(Some(whole.clone())), taken));
    }
}

#[test]
fn a_layer_with_no_size_is_refused_by_name_before_its_syntax_is_read() {
    let doc = Type {
        id: "doc".into(),
        ..Type::default()
    };
    let field = Attr {
        layers: vec![Layer::new(Codec::Json, Level::Tree)],
        ..Attr::new(What::User {
            path: vec!["doc".into()],
            args: Vec::new(),
        })
    };
    let root = Type {
        id: "t".into(),
        seq: vec![field],
        types: vec![doc],
        ..Type::default()
    };
    let refused = lower(&Library::alone(root)).expect_err("lowered");
    let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
    assert_eq!(refused, ["t/_unnamed0: enrich/layer with no size"]);
}

/// What nests too deep is not copied, so that what is said of a tree is not
/// written as what reads it: the layer that is still there is refused by its
/// own name, beside what nests.
#[test]
fn a_syntax_that_is_not_rewritten_is_refused_by_its_name() {
    let nested = |depth: usize, codec: Codec| {
        let any = Type {
            id: "any".into(),
            ..Type::default()
        };
        // The first type is one deep, and holds the others.
        let inside = (2..=depth).fold(any.clone(), |inside, _| Type {
            id: "around".into(),
            types: vec![inside],
            ..Type::default()
        });
        let root = Type {
            id: "t".into(),
            seq: vec![under(&[codec], user("any"))],
            types: vec![any, inside],
            ..Type::default()
        };
        match lower(&Library::alone(root)) {
            Ok(_) => Vec::new(),
            Err(refused) => refused.iter().map(ToString::to_string).collect(),
        }
    };
    for (codec, name) in [(Codec::Json, "json"), (Codec::Yaml, "yaml")] {
        assert_eq!(nested(MAX_TYPE_DEPTH - 1, codec), [""; 0], "{name}");
        let refused = nested(MAX_TYPE_DEPTH, codec);
        let layer = format!("t/_unnamed0: enrich/layer that is {name}");
        assert!(refused.contains(&layer), "{refused:?}");
    }
}

/// A type of this name, read with no argument.
fn user(name: &str) -> What {
    What::User {
        path: vec![name.into()],
        args: Vec::new(),
    }
}

/// A field that reads this up to the end, under these layers.
fn under(layers: &[Codec], what: What) -> Attr {
    let layer = |codec: &Codec| match codec {
        Codec::Json | Codec::Yaml => Layer::new(*codec, Level::Tree),
        _ => Layer::new(*codec, Level::Frozen),
    };
    Attr {
        extent: Some(Extent::Sized {
            size: Size::ToEnd,
            terminator: None,
            pad_right: None,
        }),
        layers: layers.iter().map(layer).collect(),
        ..Attr::new(what)
    }
}

/// What is refused of a type `t` with these fields. `doc` asks something of a
/// tree, and `any` says nothing.
fn refused(seq: Vec<Attr>) -> Vec<String> {
    let asks = Instance {
        id: "n".into(),
        body: InstanceBody::Value {
            value: Expr::Member(Box::new(Expr::Name("_io".into())), "size".into()),
            enum_name: None,
            cond: None,
            evidence: None,
        },
    };
    let doc = Type {
        id: "doc".into(),
        instances: vec![asks],
        ..Type::default()
    };
    let any = Type {
        id: "any".into(),
        ..Type::default()
    };
    let root = Type {
        id: "t".into(),
        seq,
        types: vec![doc, any],
        ..Type::default()
    };
    match lower(&Library::alone(root)) {
        Ok(_) => Vec::new(),
        Err(refused) => refused.iter().map(ToString::to_string).collect(),
    }
}

/// Every codec is one of bytes, which reads the bytes of a field, or a
/// syntax, which reads its tree: none is taken for another.
#[test]
fn a_codec_is_one_of_bytes_or_the_syntax_that_it_is() {
    let of_bytes = [
        Codec::Base64(Alphabet::Standard),
        Codec::Base64(Alphabet::Url),
        Codec::Hex,
        Codec::Zlib,
        Codec::Gzip,
        Codec::Deflate,
        Codec::Lz4,
        Codec::Lz4Block,
        Codec::Zstd,
        Codec::Snappy,
    ];
    for codec in of_bytes {
        // `_io` is there the stream of what comes out.
        assert_eq!(refused(vec![under(&[codec], user("doc"))]), [""; 0]);
        assert_eq!(refused(vec![under(&[codec], What::Bytes)]), [""; 0]);
    }
    for (codec, text, not) in [(Codec::Json, "[1, 2]", "- 1"), (Codec::Yaml, "- 1", "}")] {
        assert_eq!(refused(vec![under(&[codec], user("doc"))]), [""; 0]);
        let refused = refused(vec![under(&[codec], What::Bytes)]);
        assert_eq!(
            refused,
            ["t/_unnamed0: tree/bytes read where a syntax gives a tree"],
            "{codec:?}"
        );
        // It is read by the structure of that one.
        let library = Library::alone(Type {
            id: "t".into(),
            seq: vec![under(&[codec], user("any"))],
            types: vec![Type {
                id: "any".into(),
                ..Type::default()
            }],
            ..Type::default()
        });
        let lowered = lower(&library).unwrap();
        let reads = |text: &str| {
            let found = plan::run(&lowered.plan, text.as_bytes()).unwrap();
            found.is_some_and(|parsed| parsed.end == text.len())
        };
        assert_eq!((reads(text), reads(not)), (true, false), "{codec:?}");
    }
}

/// A text is read by its alternatives, which are fields that no type has:
/// what they say of a syntax is refused by name, as deep as they are.
#[test]
fn a_syntax_and_what_speaks_of_one_are_found_in_the_alternatives_of_a_text() {
    let layered = "t/_unnamed0: tree/syntax on an alternative of a text";
    let elsewhere = "t/_unnamed0: tree/type of a tree read where there is none";
    let choice = |one: Attr| What::Text(Text::Choice(vec![Attr::new(What::Bytes), one]));
    // Each as it stands, looked ahead at, in the case of a choice, and in
    // another alternative.
    let ways: [fn(What) -> What; 5] = [
        |what| what,
        |what| What::Text(Text::Ahead(Box::new(what))),
        |what| What::Text(Text::Not(Box::new(what))),
        |what| {
            What::Switch(Switch {
                on: Expr::Int(1),
                cases: vec![(Some(Expr::Int(1)), what)],
            })
        },
        |what| What::Text(Text::Choice(vec![Attr::new(what)])),
    ];
    for (way, wrap) in ways.into_iter().enumerate() {
        for codec in [Codec::Json, Codec::Yaml] {
            let what = wrap(choice(under(&[Codec::Gzip, codec], user("any"))));
            let said = refused(vec![Attr::new(what)]);
            assert!(said.iter().any(|one| one == layered), "{way}: {said:?}");
        }
        // The type is that of a tree, by another field.
        let tree = under(&[Codec::Json], user("doc"));
        let what = wrap(choice(Attr::new(user("doc"))));
        let said = refused(vec![Attr::new(what), tree]);
        assert!(said.iter().any(|one| one == elsewhere), "{way}: {said:?}");
    }
    // An alternative with a layer of bytes is refused as it was.
    let what = choice(under(&[Codec::Gzip], user("any")));
    let said = refused(vec![Attr::new(what)]);
    assert!(
        said.iter().any(|one| one.ends_with("enrich/layer")),
        "{said:?}"
    );
    assert!(!said.iter().any(|one| one.contains("tree/")), "{said:?}");
}

/// What a node holds is told by the fields inside its own: the elements of a
/// list, or the keys and the values of a map, in turn. All that the structure
/// of a syntax records there is one of these: nothing that the lowering adds,
/// leaves out or works out, which is no node, stands between them.
#[tag(drawn)]
#[test]
fn what_a_node_of_a_tree_holds_is_nodes() {
    for (codec, syntax) in [(Codec::Json, &JSON), (Codec::Yaml, &YAML)] {
        let library = Library::alone(Type {
            id: "t".into(),
            seq: vec![under(&[codec], user("any"))],
            types: vec![Type {
                id: "any".into(),
                ..Type::default()
            }],
            ..Type::default()
        });
        let lowered = lower(&library).unwrap();
        let means = |field: u32| match &lowered.fields[field as usize].reading {
            Reading::Means(meaning) => Some(meaning),
            _ => None,
        };
        let (maps, lists) = (Cell::new(0), Cell::new(0));
        let look = |input: &[u8]| {
            let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
                return;
            };
            for (at, span) in parsed.spans.iter().enumerate() {
                let count = match means(span.field) {
                    Some(Meaning::Map) => &maps,
                    Some(Meaning::List) => &lists,
                    _ => continue,
                };
                let inside = &parsed.spans[at + 1..][..span.inside as usize];
                let (mut held, mut next) = (0, 0);
                while let Some(one) = inside.get(next) {
                    let said = String::from_utf8_lossy(input);
                    let is_text = matches!(means(one.field), Some(Meaning::Text | Meaning::Is(_)));
                    assert!(means(one.field).is_some(), "{said}");
                    // A key is a text, or in YAML what is written as one.
                    let is_key = std::ptr::eq(count, &maps) && held % 2 == 0;
                    assert!(!is_key || is_text || codec == Codec::Yaml, "{said}");
                    (held, next) = (held + 1, next + 1 + one.inside as usize);
                }
                assert!(std::ptr::eq(count, &lists) || held % 2 == 0);
                count.set(count.get() + held);
            }
        };
        syntax.known().iter().for_each(|input| look(input));
        drawn(300, 200, |c| look(&syntax.near(c)));
        assert!(maps.get() > 200 && lists.get() > 200, "{maps:?} {lists:?}");
    }
}
