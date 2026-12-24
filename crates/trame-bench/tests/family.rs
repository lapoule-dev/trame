//! The graph of the known formats: what is proven, what is refused, and that
//! real files agree with it.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use replicant_regex::Pattern;
use trame_bench::family::common::common;
use trame_bench::family::draw;
use trame_bench::family::form::{
    Big, Count, Filled, Form, Item, Len, More, Width, every_byte, filled, reads,
};
use trame_bench::family::proof::{Proof, Step, prove};
use trame_bench::family::tree::{Kind, Tree, described, of_the_model, page, render};
use trame_bench::manifest;
use trame_bench::store;
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::drawn::{Choices, drawn};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn form(description: &str) -> Form {
    shown(description).0
}

fn shown(description: &str) -> (Form, bool) {
    let head = "meta:\n  id: one\n  endian: le\n";
    let ty = import(&format!("{head}{description}")).expect("a description");
    draw::form(&Library::alone(ty))
}

fn of(items: Vec<Item>) -> Form {
    Form::new(items, every_byte())
}

fn lit(bytes: &[u8]) -> Item {
    Item::Lit(bytes.to_vec())
}

fn gap(n: u64) -> Item {
    Item::Gap(Width::Is(n))
}

fn num(id: u32) -> Item {
    Item::Num {
        id,
        width: Width::Is(4),
        big: Big::Is(false),
    }
}

fn sized(id: u32, body: Vec<Item>) -> Item {
    let len = Len::Field(id, More::Is(0));
    Item::Sized { len, body }
}

/// Whether it is proven, and the kernel takes the proof again.
fn inside(inner: &Form, outer: &Form) -> bool {
    let proof = prove(outer, inner);
    if let Some(proof) = &proof {
        assert!(proof.check(outer, inner), "{outer:?} {inner:?}");
    }
    proof.is_some()
}

/// The graph of the formats of the repository, or nothing when the gallery
/// was not fetched.
fn tree() -> Option<&'static Tree> {
    static TREE: OnceLock<Option<Tree>> = OnceLock::new();
    let made = || {
        let gallery = root().join("kaitai/formats");
        if !gallery.join("image/png.ksy").is_file() {
            eprintln!("skipped: kaitai/formats was not fetched");
            return None;
        }
        let mut all = described(&gallery, Kind::Gallery, "").unwrap();
        let formats = root().join("formats");
        all.extend(described(&formats, Kind::Added, "formats/").unwrap());
        all.extend(of_the_model());
        let inside = std::fs::read_to_string(formats.join("inside.tsv")).unwrap();
        Some(Tree::of(all, &inside).unwrap())
    };
    TREE.get_or_init(made).as_ref()
}

#[test]
fn a_form_keeps_what_refuses_a_file() {
    let blocks = "seq:\n  - contents: ABCD\n  - id: n\n    type: u4\n  - id: b\n    size: n\n";
    let length = of(vec![lit(b"ABCD"), num(0), sized(0, vec![])]);
    assert_eq!(shown(blocks), (length, true));
    // A number that nothing refers to is any bytes, and so is what ends the
    // form: a file that is too short is then in it, which is said.
    let (plain, whole) = shown("seq:\n  - contents: ABCD\n  - id: n\n    type: u4\n");
    assert_eq!((plain, whole), (of(vec![lit(b"ABCD")]), false));
    // Four bytes, then a length less four: all of it is in the length.
    let less = "seq:\n  - {id: n, type: u4}\n  - contents: WAVE\n  - {id: b, size: n - 4}\n";
    let all = of(vec![num(0), sized(0, vec![lit(b"WAVE")])]);
    assert_eq!(form(less), all);
    // A size that is not followed.
    let (_, whole) = shown("seq:\n  - {id: n, type: u4}\n  - {id: b, size: n * 3}\n");
    assert!(!whole);
}

#[test]
fn a_type_that_holds_itself_ends() {
    let own = "seq:\n  - contents: ABCD\n  - {id: a, type: node}\n\
               types:\n  node:\n    seq:\n      - {id: n, type: u1}\n      - {id: a, type: node, if: n > 0}\n";
    assert_eq!(shown(own), (of(vec![lit(b"ABCD")]), false));
}

#[test]
fn what_is_inside_is_proven_and_what_is_not_is_refused() {
    let any = Form::anything();
    let riff = of(vec![lit(b"RIFF"), num(0), sized(0, vec![])]);
    let wave = of(vec![lit(b"RIFF"), num(0), sized(0, vec![lit(b"WAVE")])]);
    assert!(inside(&wave, &riff) && !inside(&riff, &wave));
    assert!(inside(&wave, &any) && !inside(&any, &wave));
    assert!(inside(&wave, &wave));
    // Fixed bytes are bytes, and the first of them are fixed bytes too.
    assert!(inside(&wave, &of(vec![gap(2), lit(b"FF")])));
    assert!(!inside(&wave, &of(vec![gap(1), lit(b"FF")])));
    // The length of one thing is not that of another.
    let two = |id| {
        of(vec![
            num(0),
            num(1),
            sized(id, vec![]),
            sized(1 - id, vec![]),
        ])
    };
    assert!(!inside(&two(0), &two(1)));
    // Nor when they are written the same: here the first number of one is the
    // second of the other.
    let second = of(vec![gap(4), num(0), sized(0, vec![])]);
    let of_two = |id| {
        of(vec![
            num(0),
            num(1),
            sized(id, vec![]),
            sized(1 - id, vec![]),
        ])
    };
    assert!(!inside(&of_two(0), &second) && inside(&of_two(1), &second));
    // The highest byte first is not the lowest first.
    let number = |big| Item::Num {
        id: 0,
        width: Width::Is(4),
        big,
    };
    let ordered = |big| of(vec![number(big), sized(0, vec![])]);
    let (first, last) = (Big::Is(true), Big::Is(false));
    assert!(
        !inside(&ordered(first), &ordered(last)) && inside(&ordered(first), &ordered(Big::Any))
    );
    // One and another are blocks to the end; one alone is not two.
    let block = |bytes: &[u8]| Item::Rep {
        count: Count::End,
        body: vec![lit(bytes)],
    };
    assert!(inside(
        &of(vec![lit(b"ABAB"), block(b"AB")]),
        &of(vec![block(b"AB")])
    ));
    assert!(!inside(
        &of(vec![block(b"AB")]),
        &of(vec![lit(b"AB"), block(b"AB")])
    ));
    // Either is inside when both are.
    let either = |a: &[u8], b: &[u8]| of(vec![Item::Choice(vec![vec![lit(a)], vec![lit(b)]])]);
    assert!(inside(&either(b"AX", b"AY"), &of(vec![lit(b"A")])));
    assert!(!inside(&either(b"AX", b"BY"), &of(vec![lit(b"A")])));
    // The bytes that a text is made of.
    let bytes = |lo, hi| Form::new(vec![], trame_core::plan::ByteSet::span(lo, hi));
    assert!(inside(&bytes(1, 5), &bytes(0, 9)) && !inside(&bytes(0, 9), &bytes(1, 5)));
}

#[test]
fn a_hole_is_one_number_for_all_the_files_of_a_format() {
    let hole = Item::Gap(Width::Hole(0));
    let blocks = |gap: Item| {
        let body = vec![gap, lit(b"AB")];
        let count = Count::Const(2);
        Item::Rep { count, body }
    };
    let outer = of(vec![hole.clone(), lit(b"AB")]);
    let proof = prove(&outer, &of(vec![gap(7), lit(b"AB")])).unwrap();
    assert_eq!((proof.holes[&0].number, proof.holes.len()), (7, 1));
    // Two ways of a choice must fill it alike.
    let ways = |n| Item::Choice(vec![vec![gap(3), lit(b"AB")], vec![gap(n), lit(b"AB")]]);
    assert!(inside(&of(vec![blocks(gap(3))]), &of(vec![blocks(hole)])));
    assert!(inside(&of(vec![ways(3)]), &outer));
    assert!(!inside(&of(vec![ways(4)]), &outer));
}

/// The steps rest on a number being known where it is referred to.
#[test]
fn a_form_that_refers_to_what_may_not_be_read_has_no_proof() {
    let loose = |part: Item| of(vec![part, sized(0, vec![])]);
    let ways = Item::Choice(vec![vec![num(0)], vec![gap(1)]]);
    for part in [Item::Opt(vec![num(0)]), ways, gap(1)] {
        let form = loose(part);
        assert!(!inside(&form, &form), "{form:?}");
    }
    assert!(inside(&loose(num(0)), &loose(num(0))));
}

#[test]
fn the_kernel_refuses_a_proof_that_was_changed() {
    let riff = of(vec![lit(b"RIFF"), num(0), sized(0, vec![])]);
    let wave = of(vec![lit(b"RIFF"), num(0), sized(0, vec![lit(b"WAVE")])]);
    let proof = prove(&riff, &wave).unwrap();
    assert!(proof.check(&riff, &wave));
    assert!(!proof.check(&wave, &riff));
    for at in 0..proof.steps.len() {
        let mut short = proof.clone();
        short.steps.remove(at);
        assert!(!short.check(&riff, &wave), "without step {at}");
    }
    let mut more = proof.clone();
    more.steps.push(Step::Done);
    assert!(!more.check(&riff, &wave));
    let none = Proof {
        steps: vec![],
        ..proof
    };
    assert!(!none.check(&riff, &wave));
}

#[test]
fn what_two_formats_have_in_common_leaves_chance_out() {
    let one = |magic: &[u8], n| of(vec![lit(magic), gap(n), num(0), sized(0, vec![])]);
    let both = common(&one(b"ABCD", 2), &one(b"ABCE", 9)).unwrap();
    assert_eq!(both.items[0], lit(b"ABC"));
    assert!(matches!(
        both.items[..],
        [_, Item::Gap(Width::Hole(_)), Item::Num { .. }, ..]
    ));
    // Two bytes alike are chance, and so is a number of bytes.
    let both = common(&one(b"ABXX", 2), &one(b"ABYY", 2)).unwrap();
    assert!(matches!(both.items[0], Item::Gap(Width::Hole(_))));
    // Nothing after a place that is not known.
    let after = |n| of(vec![Item::Term(n), lit(b"ABCD")]);
    assert!(common(&after(1), &after(2)).unwrap().is_anything());
}

/// A form as a regular expression, each byte two letters; nothing for one
/// that is no regular language.
fn regular(items: &[Item]) -> Option<String> {
    let mut out = String::new();
    for item in items {
        match item {
            Item::Gap(Width::Is(n)) if *n < 40 => out += &format!("([a-p][a-p]){{{n}}}"),
            Item::Gap(Width::Any) => out += "([a-p][a-p])*",
            Item::Lit(bytes) => bytes.iter().for_each(|byte| {
                out.push(char::from(b'a' + (byte >> 4)));
                out.push(char::from(b'a' + (byte & 15)));
            }),
            Item::Opt(body) => out += &format!("({})?", regular(body)?),
            Item::Choice(all) => {
                let all: Option<Vec<String>> = all.iter().map(|one| regular(one)).collect();
                out += &format!("({})", all?.join("|"));
            }
            _ => return None,
        }
    }
    Some(out)
}

/// What another program says, which decides the question for regular
/// languages, is what is proven here.
#[test]
fn a_program_that_decides_agrees_on_what_is_regular() {
    let Some(tree) = tree() else { return };
    let patterns: Vec<(&Form, Pattern)> = tree
        .entries
        .iter()
        .filter(|entry| entry.form.bytes == every_byte())
        .filter_map(|entry| {
            let text = regular(&entry.form.items)? + "([a-p][a-p])*";
            Some((&entry.form, Pattern::new(&text).ok()?))
        })
        .collect();
    assert!(patterns.len() > 60, "{}", patterns.len());
    let (mut in_it, mut asked) = (0, 0);
    for (outer, upper) in &patterns {
        for (inner, lower) in &patterns {
            if outer != inner {
                let said = lower.is_subset(upper).unwrap();
                assert_eq!(inside(inner, outer), said, "{inner:?} in {outer:?}");
                in_it += usize::from(said);
                asked += 1;
            }
        }
    }
    assert!(in_it > 50 && asked > 3000, "{in_it} of {asked}");
}

#[test]
fn every_format_is_there_under_any_file_and_with_no_cycle() {
    let Some(tree) = tree() else { return };
    let files = trame_ksy::gallery::ksy_files(&root().join("kaitai/formats")).unwrap();
    let count = |kind| {
        tree.entries
            .iter()
            .filter(|entry| entry.kind == kind)
            .count()
    };
    assert_eq!(count(Kind::Gallery), files.len());
    for (at, entry) in tree.entries.iter().enumerate() {
        assert_eq!(entry.parents.is_empty(), at == 0, "{}", entry.name);
        for (parent, proof) in &entry.parents {
            assert!(*parent < at);
            let above = &tree.entries[*parent];
            match proof {
                Some(proof) => assert!(above.whole && proof.check(&above.form, &entry.form)),
                None => assert_eq!(entry.kind, Kind::Inside),
            }
        }
    }
}

#[test]
fn families_that_are_known_are_found() {
    let Some(tree) = tree() else { return };
    let at = |name: &str| tree.find(name).unwrap_or_else(|| panic!("{name}"));
    let above = |name: &str| tree.above(at(name));
    // Above a format, a format: its form is all of it.
    assert!(above("formats/avif").contains(&at("formats/iso_media")));
    assert!(above("json/stac_item").contains(&at("json")));
    // What RIFF files have in common, that none of them was told.
    let riff = |entry: &usize| tree.entries[*entry].form.items.first() == Some(&lit(b"RIFF"));
    let family: Vec<usize> = ["media/avi", "image/webp", "formats/wave"]
        .map(|name| *above(name).iter().find(|entry| riff(entry)).unwrap())
        .to_vec();
    assert_eq!(family, [family[0]; 3]);
    // A form that is more than its format is above no other: plain lines
    // hold only bytes that JSON may, and are no JSON.
    assert!(!above("lines").contains(&at("json")));
    assert!(render(tree, &[]).contains("| Formats |"));
    assert!(page(tree, "master").contains("\"json/geojson\""));
}

/// Every form above an entry, with its holes as the proofs fill them.
fn readers(tree: &Tree, entry: usize) -> Vec<(usize, Form)> {
    let own = &tree.entries[entry].form;
    let above = tree.above(entry).into_iter();
    above
        .map(|at| {
            let form = &tree.entries[at].form;
            let proof = prove(form, own).expect("above it");
            let holes: Filled = proof
                .holes
                .iter()
                .inspect(|(_, value)| assert!(value.holes.is_empty()))
                .map(|(hole, value)| (*hole, value.number))
                .collect();
            (at, filled(form, &holes))
        })
        .collect()
}

/// The one use of real files: that the form of a description, and all that
/// is above it, reads each file that the description reads.
#[test]
fn real_files_are_read_by_all_that_is_above_their_format() {
    let Some(tree) = tree() else { return };
    let Some(place) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: TRAME_CORPUS_STORE names no store");
        return;
    };
    let text = std::fs::read(root().join("corpus/manifest.tsv")).unwrap();
    let (mut files, mut asked, mut gave_up) = (0, 0, Vec::new());
    let gallery = root().join("kaitai/formats");
    for entry in manifest::parse(&text).unwrap() {
        let name = match entry.kind.as_str() {
            "text/json" => "json",
            "text/yaml" => "yaml",
            "text/plain" => "lines",
            kind => kind.trim_end_matches(".ksy"),
        };
        let Some(at) = tree.find(name).filter(|_| entry.size < 2_000_000) else {
            continue;
        };
        let bytes = std::fs::read(store::place(&place, &entry)).unwrap();
        let parsers = trame_bench::read::Parsers::new(&gallery, &entry.kind);
        let Ok(parser) = parsers.reference else {
            continue;
        };
        let Ok(Some(_)) = parser.check(&bytes) else {
            continue;
        };
        let mut all = readers(tree, at);
        all.push((at, tree.entries[at].form.clone()));
        for (above, form) in all {
            // The reader follows every way at once, and some forms leave too
            // many: no answer is not a refusal, and is counted apart.
            match reads(&form, &bytes) {
                Ok(read) => assert!(read, "{name} {}: {above}", entry.hash),
                Err(_) => gave_up.push((name.to_string(), above)),
            }
            asked += 1;
        }
        files += 1;
    }
    eprintln!("{files} files, {asked} readings, no answer: {gave_up:?}");
    assert!(gave_up.len() * 20 < asked, "{gave_up:?}");
    assert!(files > 200, "{files}");
}

#[test]
fn a_file_is_read_or_refused_as_a_form_says() {
    let wave = of(vec![lit(b"RIFF"), num(0), sized(0, vec![lit(b"WAVE")])]);
    assert_eq!(reads(&wave, b"RIFF\x04\0\0\0WAVE"), Ok(true));
    assert_eq!(reads(&wave, b"RIFF\x05\0\0\0WAVE"), Ok(false));
    assert_eq!(reads(&wave, b"RIFF\x03\0\0\0WAVE"), Ok(false));
    // A length that stands in a part with a length of its own.
    let header = of(vec![num(0), sized(0, vec![num(1)]), sized(1, vec![])]);
    assert_eq!(reads(&header, b"\x04\0\0\0\x02\0\0\0ab"), Ok(true));
    assert_eq!(reads(&header, b"\x04\0\0\0\x03\0\0\0ab"), Ok(false));
    assert!(inside(&header, &header));
    let blocks = of(vec![Item::Rep {
        count: Count::End,
        body: vec![num(0), sized(0, vec![])],
    }]);
    assert_eq!(reads(&blocks, b"\x01\0\0\0x\0\0\0\0"), Ok(true));
    assert_eq!(reads(&blocks, b"\x01\0\0\0x\0\0\0"), Ok(false));
}

/// A few items, on an alphabet of two letters so that much is alike. `next`
/// numbers the numbers, each of one byte, and `read` are those that were
/// read before, whatever the file.
fn some(choices: &mut Choices, next: &mut u32, read: &mut Vec<u32>, deep: usize) -> Vec<Item> {
    let mut all = Vec::new();
    for _ in 0..=choices.below(4) {
        let kinds = if deep == 0 { 4 } else { 8 };
        // What may not be read, or many times, keeps its numbers.
        let apart = |choices: &mut Choices, next: &mut u32, read: &[u32]| {
            some(choices, next, &mut read.to_vec(), deep - 1)
        };
        let item = match choices.below(kinds) {
            0 => lit(&letters(choices)),
            1 => gap(1 + choices.below(3) as u64),
            2 => {
                *next += 1;
                read.push(*next);
                Item::Num {
                    id: *next,
                    width: Width::Is(1),
                    big: Big::Any,
                }
            }
            3 => Item::Term(b'A'),
            4 => {
                let len = match read.is_empty() {
                    true => Len::Const(choices.below(5) as u64),
                    false => Len::Field(choices.pick(read), More::Is(0)),
                };
                let body = some(choices, next, read, deep - 1);
                Item::Sized { len, body }
            }
            5 => {
                let any = [Count::End, Count::Some, Count::Any, Count::Const(2)];
                let count = match !read.is_empty() && choices.one_in(3) {
                    true => Count::Field(choices.pick(read)),
                    false => choices.pick(&any),
                };
                let body = apart(choices, next, read);
                Item::Rep { count, body }
            }
            6 => Item::Opt(apart(choices, next, read)),
            _ => {
                let ways = [(); 2].map(|()| apart(choices, next, read));
                Item::Choice(ways.to_vec())
            }
        };
        all.push(item);
    }
    all
}

fn letters(choices: &mut Choices) -> Vec<u8> {
    let len = 1 + choices.below(4);
    (0..len).map(|_| choices.pick(b"AB")).collect()
}

/// The same items with one thing changed here and there, which makes them
/// wider, narrower or neither: the proof has to tell.
fn changed(choices: &mut Choices, items: &[Item]) -> Vec<Item> {
    let mut all = Vec::new();
    for item in items {
        // As long as another number says.
        if let Item::Sized {
            len: Len::Field(..),
            body,
        } = item
            && choices.one_in(3)
        {
            let read: Vec<u32> = all.iter().filter_map(id).collect();
            if !read.is_empty() {
                all.push(sized(choices.pick(&read), body.clone()));
                continue;
            }
        }
        if !choices.one_in(3) {
            all.push(item.clone());
            continue;
        }
        match (item, choices.below(4)) {
            (_, 0) => all.push(Item::Gap(Width::Any)),
            (_, 1) => all.push(Item::Opt(vec![item.clone()])),
            (Item::Lit(bytes), 2) => all.push(gap(bytes.len() as u64)),
            (Item::Lit(bytes), _) => all.push(lit(&bytes[..1])),
            (Item::Gap(_) | Item::Term(_), 2) => all.push(lit(b"A")),
            (Item::Gap(Width::Is(n)), _) => all.push(gap(n + 1)),
            (Item::Term(_), _) => all.extend([item.clone(), item.clone()]),
            (Item::Sized { len, .. }, 2) => all.push(Item::Sized {
                len: *len,
                body: vec![],
            }),
            (Item::Sized { len, body }, _) => all.push(Item::Sized {
                len: *len,
                body: changed(choices, body),
            }),
            (Item::Rep { body, .. }, 2) => all.push(Item::Rep {
                count: Count::Any,
                body: body.clone(),
            }),
            (Item::Rep { count, body }, _) => all.push(Item::Rep {
                count: *count,
                body: changed(choices, body),
            }),
            (Item::Opt(body), _) => all.extend(body.clone()),
            (Item::Choice(ways), _) => all.extend(ways[0].clone()),
            _ => {}
        }
    }
    all
}

fn id(item: &Item) -> Option<u32> {
    match item {
        Item::Num { id, .. } => Some(*id),
        _ => None,
    }
}

/// Bytes that the items may well read.
fn written(choices: &mut Choices, items: &[Item], numbers: &mut Vec<(u32, u64)>) -> Vec<u8> {
    let mut out = Vec::new();
    for item in items {
        let value = |id: u32| {
            let held = numbers.iter().rev().find(|(own, _)| *own == id);
            held.map_or(0, |(_, value)| *value)
        };
        match item {
            Item::Lit(bytes) => out.extend(bytes),
            Item::Gap(Width::Is(n)) => (0..*n).for_each(|_| out.push(choices.pick(b"AB\x01"))),
            Item::Num { id, .. } => {
                let held = choices.below(5) as u8;
                numbers.push((*id, u64::from(held)));
                out.push(held);
            }
            Item::Term(byte) => out.extend([b'B', *byte]),
            Item::Sized { len, body } => {
                let len = match len {
                    Len::Const(n) => *n,
                    Len::Field(id, _) => value(*id),
                };
                let mut body = written(choices, body, numbers);
                body.resize(len as usize, b'B');
                out.extend(body);
            }
            Item::Rep { count, body } => {
                let times = match count {
                    Count::Const(n) => *n,
                    Count::Field(id) => value(*id),
                    _ => 1 + choices.below(2) as u64,
                };
                (0..times).for_each(|_| out.extend(written(choices, body, numbers)));
            }
            Item::Opt(body) if choices.one_in(2) => out.extend(written(choices, body, numbers)),
            Item::Choice(all) => {
                let one = choices.below(all.len());
                out.extend(written(choices, &all[one], numbers));
            }
            _ => {}
        }
    }
    out
}

/// The holes of the outer form, as the proof fills them.
fn fills(proof: &Proof) -> Filled {
    let holes = proof.holes.iter();
    holes.map(|(hole, value)| (*hole, value.number)).collect()
}

/// What an arrow says, on forms and files drawn at random: once it is
/// proven, no file that the lower one reads is refused by the upper one.
#[test]
fn no_file_contradicts_a_proof() {
    let (proven, not, files) = (Cell::new(0), Cell::new(0), Cell::new(0));
    drawn(6000, 60, |choices| {
        // Two numbers in one draw of three, so that one is taken for the other.
        let two = choices.one_in(3);
        let (mut next, mut read) = if two { (2, vec![1, 2]) } else { (0, vec![]) };
        let numbers = read.iter().map(|&id| Item::Num {
            id,
            width: Width::Is(1),
            big: Big::Any,
        });
        let mut inner: Vec<Item> = numbers.collect();
        inner.extend(some(choices, &mut next, &mut read, 2));
        let other = changed(choices, &inner);
        let file = written(choices, &inner, &mut Vec::new());
        let (inner, other) = (of(inner), of(other));
        // What is in common is kept only when it is proven to be.
        let shared = common(&inner, &other).unwrap_or_else(Form::anything);
        for outer in [&other, &shared] {
            let Some(proof) = prove(outer, &inner) else {
                not.set(not.get() + 1);
                continue;
            };
            assert!(proof.check(outer, &inner));
            proven.set(proven.get() + 1);
            if reads(&inner, &file) == Ok(true) {
                let outer = filled(outer, &fills(&proof));
                let read_too = reads(&outer, &file);
                assert_ne!(read_too, Ok(false), "{file:?}\n{inner:?}\n{outer:?}");
                files.set(files.get() + 1);
            }
        }
    });
    let seen = [&proven, &not, &files].map(Cell::get);
    // Half of the pairs are proven by the way they are made: a few hundred
    // that are not are enough for a kernel that takes too much to be seen.
    assert!(seen.iter().all(|&times| times > 300), "{seen:?}");
}
