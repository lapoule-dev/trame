//! Descriptions drawn with fields under layers, with instances that join
//! the bytes of elements and with structures that are composites, and the
//! files that they read: every codec, each way to say a layer and each thing
//! under one is drawn, and read, and a composite reads what the structure
//! that it is does.

use std::cell::RefCell;
use std::collections::BTreeMap;

use trame_cli::{Engine, Error, Parser};
use trame_core::model::{Attr, Coding, InstanceBody, Level, Library, What};
use trame_ksy::import::import;
use trame_ksy::layers::CODECS;
use trame_testing::descriptions::layered;
use trame_testing::drawn::drawn;
use trame_testing::tag;

/// What is counted of the descriptions that have such a field.
const DRAWN: &str = "drawn with one";
const READ: &str = "read";
const COMPOSITES: &str = "with composites";
const KINDS: [&str; 10] = [
    "frozen",
    "exact",
    "chosen",
    "in one another",
    "bytes",
    "a text",
    "a structure",
    "joined",
    "joined, under none",
    "joined, some of them",
];

/// What these fields of a description are, by the names above
/// and by those of their codecs.
fn kinds(library: &Library) -> Vec<&'static str> {
    let mut all = Vec::new();
    let root = &library.roots[0];
    let read = root.instances.iter().filter_map(|one| match &one.body {
        InstanceBody::Read { attr, .. } => Some(&**attr),
        _ => None,
    });
    let is_one = |attr: &&Attr| attr.is_layered() || attr.joined.is_some();
    for attr in root.seq.iter().chain(read).filter(is_one) {
        if let Some(joined) = &attr.joined {
            all.push("joined");
            all.extend(attr.layers.is_empty().then_some("joined, under none"));
            all.extend(joined.cond.is_some().then_some("joined, some of them"));
        }
        all.push(match &attr.what {
            What::User { .. } | What::Composite { .. } => "a structure",
            What::Str { .. } => "a text",
            _ => "bytes",
        });
        if attr.layers.len() > 1 {
            all.push("in one another");
        }
        for layer in &attr.layers {
            all.push(match layer.level {
                Level::Exact(_) => "exact",
                _ => "frozen",
            });
            if matches!(layer.codec, Coding::Switch(_)) {
                all.push("chosen");
            }
            for codec in layer.codec.codecs() {
                let named = CODECS.iter().find(|(_, known)| *known == codec);
                all.extend(named.map(|(name, _)| *name));
            }
        }
    }
    all
}

/// Whether a description that uses composites reads this file. It reads what
/// the same with none does, or neither is read.
fn is_same([with, without]: [&Result<Parser, Error>; 2], input: &[u8], source: &str) -> bool {
    let data = |parser: &Result<Parser, Error>| {
        let parser = parser.as_ref().ok()?;
        Some(parser.data(input).ok()??.json)
    };
    let (with, without) = (data(with), data(without));
    assert_eq!(with, without, "{input:?}\n{source}");
    with.is_some()
}

#[tag(drawn)]
#[test]
fn what_is_drawn_under_layers_is_read() {
    let seen = RefCell::new(BTreeMap::<&str, [usize; 2]>::new());
    let count = |what: &'static str, at: usize| seen.borrow_mut().entry(what).or_default()[at] += 1;
    let plain = RefCell::new([0usize; 2]);
    drawn(1000, 300, |choices| {
        let drawn = layered(choices, 40);
        let (input, source) = (drawn.input, drawn.source);
        let Some(library) = drawn.library else {
            return;
        };
        // The others are drawn before their bytes are, and read or not: these
        // are read whatever is after them.
        let undecoded = "cannot be decoded";
        let reads = |parser: Parser| match parser.fields(&input) {
            Ok(Some(fields)) => {
                let left = parser.left_out(&fields).into_iter();
                let left: Vec<String> = left.map(|one| one.to_string()).collect();
                let is_fine = !left.iter().any(|one| one.contains(undecoded));
                assert!(is_fine, "{left:?}\n{input:?}\n{source}");
                true
            }
            Ok(None) => {
                let why = parser.explain(&input).unwrap().unwrap().to_string();
                assert!(!why.contains(undecoded), "{why}\n{input:?}\n{source}");
                false
            }
            Err(_) => false,
        };
        let parser = Parser::new(&library, Engine::Reference);
        if drawn.composites > 0 {
            let plain = Library::alone(import(&source).unwrap());
            let plain = Parser::new(&plain, Engine::Reference);
            count(
                COMPOSITES,
                usize::from(is_same([&parser, &plain], &input, &source)),
            );
        }
        let is_read = parser.is_ok_and(reads);
        let kinds = kinds(&library);
        if kinds.is_empty() {
            let mut plain = plain.borrow_mut();
            plain[0] += 1;
            plain[1] += usize::from(is_read);
            return;
        }
        count(DRAWN, 0);
        if is_read {
            count(READ, 0);
        }
        for kind in kinds {
            count(kind, usize::from(is_read));
        }
    });
    let seen = seen.into_inner();
    let [plain, plain_read] = plain.into_inner();
    let of = |what: &str| seen.get(what).copied().unwrap_or_default();
    let ([with, _], [read, _]) = (of(DRAWN), of(READ));
    let told =
        format!("{with} with one, {read} read; {plain} with none, {plain_read} read\n{seen:?}");
    // Two in three have one, and they are read as often as the others.
    assert!(with > plain && plain > 200, "{told}");
    assert!(read * plain * 10 >= plain_read * with * 8, "{told}");
    let [no, yes] = of(COMPOSITES);
    assert!(yes > 40, "{no} {yes} {told}");
    let names = CODECS.iter().map(|(name, _)| *name);
    for kind in KINDS.into_iter().chain(names) {
        let [_, read] = of(kind);
        assert!(read > 20, "{kind}: {told}");
    }
}
