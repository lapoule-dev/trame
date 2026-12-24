//! The structures written by hand in the model: all are stored and hashed
//! whole, and those of text say what the plans of the same syntaxes say.
//!
//! So that these structures are not only taken at the word of the lowering,
//! a small reader of what text is made of reads real bytes with them here.
//! It is held against the plans written by hand, and for YAML, of which
//! that plan reads less and more, against the plan of the lowering.

use std::collections::HashMap;

use crate::by_hand::Found;

use trame_core::expr::{Env, EvalError, Expr, Value, eval};
use trame_core::hash::Hash;
use trame_core::lower::{Field, Lowered, Reading, lower};
use trame_core::model::hash::Hashes;
use trame_core::model::store::{parse, to_bytes};
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Codec, Constant, Evidence, InstanceBody, Level, Library, Meaning, Quantity, Repeat, Text,
    Type, What, known,
};
use trame_core::plan::{self, Plan};

// Stored and hashed.

#[test]
fn every_structure_is_read_back_with_the_same_hashes() {
    for (name, library) in known::all() {
        let bytes = to_bytes(&library);
        let back = parse(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(back, library, "{name}");
        assert_eq!(to_bytes(&back), bytes, "{name}");
        let (one, other) = (Tree::new(&library), Tree::new(&back));
        assert_eq!(Hashes::of(&one), Hashes::of(&other), "{name}");
    }
}

/// The hashes are what a cache is filed by: they change only on purpose.
#[test]
fn the_hashes_of_the_structures_are_frozen() {
    let hashes: Vec<String> = known::all()
        .iter()
        .map(|(name, library)| format!("{name}: {}", library.hash()))
        .collect();
    let expected = [
        "png: 318071b6149c651395c460bf9629f7d5fde1670ad5b91e3c62f8e355eff01b7e",
        "json: af28cf7b74be98173fbda0ebcec7e9a4a31baf8afc6114703f3ab1fa73ea15ef",
        "yaml: 6ece84202425f93cda3b2536b50fc1407957df6f73905bb75c0df4a516c7b1e0",
        "lines: c7ef6121807e0a4897f8419211366e49a7c32425f2975c3562219468f1918e18",
        "record in json: 144135b5baf2de1188ab619e1ad902502e792ee4b4b6031e4e5575643d8eb246",
        "names: 165ddedda1a22f4185144813c994f4a34a626f12e614accaf7d9072f1fad1387",
        "part known: 066d27d81f36edfebedeec12ec0f71682242df0e0d265ca5debb573148799fdd",
        "lists: 18da1dc21a8bff1c9fb4cdff48ee9bb0c0fddd26d03b6cc0fb9ad83cd67a34cb",
        "records: fc406b316e82986c03f0d7e7e94110a56c3a51139da6d06983f6a8334ff27136",
    ];
    assert_eq!(hashes, expected);
}

/// Calls `on` with every type and every field of a type, those of its
/// texts included.
fn each_type(ty: &mut Type, on: &mut dyn FnMut(Node)) {
    on(Node::Type(ty));
    ty.seq.iter_mut().for_each(|attr| each_attr(attr, on));
    for instance in &mut ty.instances {
        match &mut instance.body {
            InstanceBody::Read { attr, .. } => each_attr(attr, on),
            InstanceBody::Value { .. } => {}
        }
    }
    ty.types.iter_mut().for_each(|ty| each_type(ty, on));
}

enum Node<'a> {
    Type(&'a mut Type),
    Attr(&'a mut Attr),
    What(&'a mut What),
}

fn each_attr(attr: &mut Attr, on: &mut dyn FnMut(Node)) {
    on(Node::Attr(attr));
    each_what(&mut attr.what, on);
}

fn each_what(what: &mut What, on: &mut dyn FnMut(Node)) {
    on(Node::What(what));
    match what {
        What::Text(Text::Choice(alternatives)) => {
            alternatives.iter_mut().for_each(|attr| each_attr(attr, on));
        }
        What::Text(Text::Ahead(what) | Text::Not(what)) => each_what(what, on),
        What::Switch(choice) => {
            let cases = choice.cases.iter_mut();
            cases.for_each(|(_, what)| each_what(what, on));
        }
        What::Composite { types, .. } => {
            types.iter_mut().for_each(|what| each_what(what, on));
        }
        _ => {}
    }
}

/// A meaning that is not this one, and as near as can be.
fn another(meaning: &Meaning) -> Meaning {
    match meaning {
        Meaning::Is(Constant::Null) => Meaning::Is(Constant::NotANumber),
        Meaning::Is(Constant::Bool(value)) => Meaning::Is(Constant::Bool(!value)),
        Meaning::Is(Constant::Str(text)) => Meaning::Is(Constant::Str(format!("{text} "))),
        Meaning::Is(Constant::Infinite { negative }) => Meaning::Is(Constant::Infinite {
            negative: !negative,
        }),
        Meaning::Is(Constant::NotANumber) => Meaning::Is(Constant::Null),
        Meaning::Number { base } => Meaning::Number { base: base + 1 },
        Meaning::Text => Meaning::Char,
        Meaning::Char => Meaning::Text,
        Meaning::List => Meaning::Map,
        Meaning::Map => Meaning::List,
    }
}

/// Ways to change the enrichments of a node, none of which leaves it as it
/// was.
fn changes(node: Node) -> Vec<Box<dyn FnOnce() + '_>> {
    let one = || Expr::Int(1);
    let mut all: Vec<Box<dyn FnOnce()>> = Vec::new();
    match node {
        Node::Type(ty) if ty.type_params.is_empty() => {}
        Node::Type(ty) => all.push(Box::new(|| ty.type_params.push("another".into()))),
        Node::Attr(attr) => {
            if let Some(relation) = &mut attr.relation {
                let (of, value) = (&mut relation.of, &mut relation.value);
                all.push(Box::new(move || *value = one()));
                all.push(Box::new(move || of[0] = Quantity::Count(one())));
            }
            for layer in &mut attr.layers {
                let (codec, level) = (&mut layer.codec, &mut layer.level);
                all.push(Box::new(move || *codec = Codec::Lz4));
                all.push(Box::new(move || *level = Level::Frozen));
            }
            if let Some(Repeat::Many { min }) = &mut attr.repeat {
                all.push(Box::new(move || *min += 1));
            }
            if let Some(means) = &mut attr.means {
                all.push(Box::new(move || *means = another(means)));
            }
        }
        Node::What(what) => match what {
            What::Opaque => all.push(Box::new(move || *what = What::Bytes)),
            What::Composite { hash, args, types } => {
                all.push(Box::new(move || *hash = Hash::of(b"another")));
                all.push(Box::new(move || args.push(one())));
                all.push(Box::new(move || types.push(What::Bytes)));
            }
            What::TypeParam(name) => all.push(Box::new(move || name.push('2'))),
            What::Text(Text::Run { set, min, max }) => {
                all.push(Box::new(move || *set = set.inverted()));
                all.push(Box::new(move || *min += 1));
                all.push(Box::new(move || *max = Some(max.unwrap_or(0) + 1)));
            }
            What::Text(text @ (Text::Ahead(_) | Text::Not(_))) => {
                all.push(Box::new(move || {
                    *text = match text.clone() {
                        Text::Ahead(what) => Text::Not(what),
                        Text::Not(what) => Text::Ahead(what),
                        other => other,
                    }
                }));
            }
            What::Text(Text::Choice(alternatives)) => {
                all.push(Box::new(move || {
                    alternatives.pop();
                }));
            }
            _ => {}
        },
    }
    all
}

/// The library with the change numbered `wanted` made, from 0, or nothing
/// when there are no more.
fn changed(library: &Library, root: usize, wanted: usize) -> Option<Library> {
    let mut library = library.clone();
    let (mut seen, mut made) = (0, false);
    each_type(&mut library.roots[root], &mut |node| {
        for change in changes(node) {
            if seen == wanted {
                change();
                made = true;
            }
            seen += 1;
        }
    });
    made.then_some(library)
}

#[test]
fn an_enrichment_that_changes_changes_the_hash_of_what_holds_it() {
    let mut made = HashMap::new();
    for (name, library) in known::all() {
        for root in 0..library.roots.len() {
            let hash = |library: &Library| Library::alone(library.roots[root].clone()).hash();
            let before = hash(&library);
            for wanted in 0.. {
                assert!(wanted < 1_000, "{name}");
                let Some(changed) = changed(&library, root, wanted) else {
                    break;
                };
                assert_ne!(hash(&changed), before, "{name}, {wanted}");
                *made.entry(name).or_insert(0) += 1;
            }
        }
    }
    // Each of them holds some.
    let names: Vec<&str> = known::all().iter().map(|(name, _)| *name).collect();
    assert!(names.iter().all(|name| made[name] > 0), "{made:?}");
}

#[test]
fn evidence_on_every_node_changes_no_hash() {
    let evidence = Evidence {
        support: 20,
        cost: 5 * Evidence::BIT,
        trials: 8,
        confidence: None,
    };
    for (name, library) in known::all() {
        let mut found = library.clone();
        for root in &mut found.roots {
            each_type(root, &mut |node| match node {
                Node::Type(ty) => ty.evidence = Some(evidence),
                Node::Attr(attr) => {
                    attr.evidence = Some(evidence);
                    let relation = attr.relation.iter_mut();
                    relation.for_each(|relation| relation.evidence = Some(evidence));
                    let layers = attr.layers.iter_mut();
                    layers.for_each(|layer| layer.evidence = Some(evidence));
                }
                Node::What(_) => {}
            });
        }
        assert_ne!(found, library, "{name}");
        let (one, other) = (Tree::new(&library), Tree::new(&found));
        assert_eq!(Hashes::of(&one), Hashes::of(&other), "{name}");
        assert_eq!(parse(&to_bytes(&found)).as_ref(), Ok(&found), "{name}");
    }
}

#[test]
fn a_composite_used_twice_is_one_node() {
    let library = known::names();
    assert_eq!(library.roots.len(), 2);
    let used: Vec<Hash> = library.roots[0]
        .seq
        .iter()
        .map(|attr| match &attr.what {
            What::Composite { hash, .. } => *hash,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(used.len(), 2);
    assert_eq!(used[0], used[1]);
    let tree = Tree::new(&library);
    let hashes = Hashes::of(&tree);
    assert_eq!(tree.nodes().len(), 2);
    let string = hashes.root(&tree, used[0]);
    assert_eq!(
        string.map(|at| tree.path(at)).as_deref(),
        Some("string_after_length")
    );
}

#[test]
fn the_lowering_says_which_enrichments_are_in_the_way() {
    let refused = |library: &Library| {
        let all = lower(library).err().unwrap_or_default();
        let mut names: Vec<String> = all.into_iter().map(|one| one.construct).collect();
        names.retain(|name| name.starts_with("enrich/"));
        names.sort_unstable();
        names.dedup();
        names
    };
    for (name, expected) in [
        (
            "png",
            &["enrich/checksum", "enrich/layer", "enrich/relation"][..],
        ),
        ("json", &[]),
        ("yaml", &[]),
        ("lines", &[]),
        ("record in json", &["enrich/layer"]),
        ("names", &["enrich/relation"]),
        ("part known", &["enrich/opaque"]),
        ("lists", &["enrich/relation"]),
        ("records", &["enrich/relation"]),
    ] {
        let all = known::all();
        let (_, library) = all.iter().find(|(known, _)| *known == name).unwrap();
        assert_eq!(refused(library), expected, "{name}");
    }
}

// Read.

/// Reads what text is made of, as the model says it. Anything else stops
/// the test.
struct Reader<'a> {
    tree: &'a Tree<'a>,
    input: &'a [u8],
    at: usize,
    found: Vec<Found>,
    /// The names of each structure read, and what they hold.
    objects: Vec<HashMap<&'a str, Value>>,
}

struct Names<'r, 'a>(&'r [HashMap<&'a str, Value>], usize);

impl Env for Names<'_, '_> {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        self.member(self.1 as u64, name)
    }

    fn member(&self, object: u64, name: &str) -> Result<Value, EvalError> {
        let value = self.0[object as usize].get(name).cloned();
        value.ok_or_else(|| EvalError::UnknownName(name.into()))
    }
}

/// `None`: it fails.
impl<'a> Reader<'a> {
    fn value(&self, object: usize, expr: &Expr) -> Value {
        eval(expr, &Names(&self.objects, object)).unwrap_or_else(|error| panic!("{expr}: {error}"))
    }

    fn structure(&mut self, ty: usize, args: Vec<Value>) -> Option<Value> {
        let written = self.tree.nodes()[ty].ty;
        assert_eq!(args.len(), written.params.len());
        let params = written.params.iter().map(|param| param.id.as_str());
        let object = self.objects.len();
        self.objects.push(params.zip(args).collect());
        for attr in &written.seq {
            assert!(attr.cond.is_none(), "only an alternative has one here");
            let value = self.attr(ty, object, attr)?;
            if let Some(id) = &attr.id {
                self.objects[object].insert(id, value);
            }
        }
        Some(Value::Obj(object as u64))
    }

    /// Puts everything back when the body fails.
    fn attempt(&mut self, read: impl FnOnce(&mut Self) -> Option<Value>) -> Option<Value> {
        let (at, found) = (self.at, self.found.len());
        let value = read(self);
        if value.is_none() {
            self.at = at;
            self.found.truncate(found);
        }
        value
    }

    fn attr(&mut self, ty: usize, object: usize, attr: &'a Attr) -> Option<Value> {
        let start = self.at;
        let place = self.found.len();
        // One that has no name shows by what it is worth.
        let named = attr
            .id
            .clone()
            .or(attr.means.as_ref().map(crate::by_hand::word));
        let shows = named.is_some();
        self.found.extend(named.map(|name| (name, start, start)));
        let value = match &attr.repeat {
            None => self.what(ty, object, &attr.what)?,
            Some(Repeat::Times(count)) => {
                let Value::Int(count) = self.value(object, count) else {
                    panic!("a number of times");
                };
                let one = |_| self.what(ty, object, &attr.what);
                Value::Array((0..count).map(one).collect::<Option<_>>()?)
            }
            Some(Repeat::Many { min }) => {
                let mut all = Vec::new();
                loop {
                    let before = self.at;
                    let one = self.attempt(|reader| {
                        let value = reader.what(ty, object, &attr.what)?;
                        (reader.at > before).then_some(value)
                    });
                    let Some(one) = one else {
                        break;
                    };
                    all.push(one);
                }
                if (all.len() as u64) < *min {
                    return None;
                }
                Value::Array(all)
            }
            Some(other) => panic!("{other:?}"),
        };
        if shows {
            self.found[place].2 = self.at;
        }
        Some(value)
    }

    fn what(&mut self, ty: usize, object: usize, what: &'a What) -> Option<Value> {
        match what {
            What::Magic(bytes) => {
                self.input[self.at..].starts_with(bytes).then_some(())?;
                self.at += bytes.len();
                Some(Value::Bytes(bytes.clone()))
            }
            What::User { path, args } => {
                let args = args.iter().map(|arg| self.value(object, arg)).collect();
                self.structure(self.tree.find_type(ty, path).expect("a type"), args)
            }
            What::Text(Text::Run { set, min, max }) => {
                let rest = &self.input[self.at..];
                let within = |at: &usize| max.is_none_or(|max| (*at as u64) < max);
                let of = |at: &usize| within(at) && set.has(rest[*at]);
                let length = (0..rest.len()).take_while(of).count();
                (length as u64 >= *min).then_some(())?;
                self.at += length;
                Some(Value::Bytes(rest[..length].to_vec()))
            }
            What::Text(Text::Choice(alternatives)) => alternatives.iter().find_map(|attr| {
                let holds = |cond| self.value(object, cond) == Value::Bool(true);
                if !attr.cond.as_ref().is_none_or(holds) {
                    return None;
                }
                self.attempt(|reader| reader.attr(ty, object, attr))
            }),
            What::Text(Text::Ahead(what)) => {
                let (at, found) = (self.at, self.found.len());
                let value = self.what(ty, object, what);
                self.at = at;
                self.found.truncate(found);
                value
            }
            What::Text(Text::Not(what)) => {
                let (at, found) = (self.at, self.found.len());
                let value = self.what(ty, object, what);
                self.at = at;
                self.found.truncate(found);
                value.is_none().then(|| Value::Bytes(Vec::new()))
            }
            other => panic!("{other:?}"),
        }
    }
}

/// Where something stops in an input, and what it finds there.
type Read = Option<(usize, Vec<Found>)>;

/// What a structure finds as the small reader goes through it.
fn read(library: &Library, input: &[u8]) -> Read {
    let tree = Tree::new(library);
    let mut reader = Reader {
        tree: &tree,
        input,
        at: 0,
        found: Vec::new(),
        objects: Vec::new(),
    };
    reader.structure(0, Vec::new())?;
    Some((reader.at, reader.found))
}

fn run(plan: &Plan, input: &[u8]) -> Read {
    let parsed = plan::run(plan, input).unwrap()?;
    let name = |field: u32| plan.fields[field as usize].clone();
    let found = parsed.spans.iter();
    let found = found.map(|span| (name(span.field), span.start as usize, span.end as usize));
    Some((parsed.end, found.collect()))
}

/// What the lowering of a structure finds, each piece that has a meaning by
/// what it is worth.
fn run_lowered(lowered: &Lowered, input: &[u8]) -> Read {
    let parsed = plan::run(&lowered.plan, input).unwrap()?;
    let name = |field: u32| match &lowered.fields[field as usize] {
        Field {
            reading: Reading::Means(meaning),
            ..
        } => crate::by_hand::word(meaning),
        field => field.name.clone(),
    };
    let found = parsed.spans.iter();
    let found = found.map(|span| (name(span.field), span.start as usize, span.end as usize));
    Some((parsed.end, found.collect()))
}

/// Two ways to read find the same at the same places, or nothing. On each
/// sample, on what starts it, and on the sample with one byte changed. How
/// many of these match is given back.
#[track_caller]
fn same(
    one: impl Fn(&[u8]) -> Read,
    other: impl Fn(&[u8]) -> Read,
    samples: &[&[u8]],
    others: &[u8],
) -> (usize, usize) {
    let (mut matched, mut not) = (0, 0);
    let mut compare = |input: &[u8]| {
        let read = one(input);
        let shown = String::from_utf8_lossy(input);
        assert_eq!(read, other(input), "{shown}");
        *(if read.is_some() {
            &mut matched
        } else {
            &mut not
        }) += 1;
    };
    for sample in samples {
        compare(sample);
        for at in 0..sample.len() {
            compare(&sample[..at]);
            for &other in others {
                let mut changed = sample.to_vec();
                changed[at] = other;
                compare(&changed);
            }
        }
    }
    (matched, not)
}

/// Whether a structure reads all of an input.
fn whole(library: &Library, input: &[u8]) -> bool {
    read(library, input).is_some_and(|(end, _)| end == input.len())
}

const JSON: &[u8] = include_bytes!("../data/sample.json");
const COMPACT_JSON: &[u8] = include_bytes!("../data/compact.json");
const YAML: &[u8] = include_bytes!("../data/sample.yaml");

#[test]
fn json_says_what_its_plan_says() {
    let escapes = br#"["\u00e9\n", -0.5E+3, 10, 01, {"a" : [ ] , "b":{ }}]"#;
    let good = br#"["\u00e9\n", -0.5E+3, 10, {"a" : [ ] , "b":{ }, "c":null}]"#;
    let samples = [JSON, COMPACT_JSON, escapes, good];
    let (library, plan) = (known::json(), plan::known::json());
    let model = |input: &[u8]| {
        let (end, found) = read(&library, input)?;
        Some((end, crate::by_hand::of_the_model(found)))
    };
    let plan = |input: &[u8]| {
        let (end, found) = run(&plan, input)?;
        Some((end, crate::by_hand::of_the_plan(input, found)))
    };
    let (matched, not) = same(model, plan, &samples, b"\"0,}\\ ");
    assert!(matched > 1_000 && not > 1_000, "{matched} and {not}");
    assert!(whole(&library, JSON) && whole(&library, COMPACT_JSON) && whole(&library, good));
    assert!(!whole(&library, escapes));
}

#[test]
fn yaml_is_lowered_to_what_it_says() {
    let more: &[u8] =
        b"a:\n- b: 'it''s'\n  c: \"\\\"\" # said\n\n-\n  - x y\n-   - 1\n    - 2\nd: \r\n";
    let scalars: &[u8] =
        b"- null\n- -1.5e3\n- 0x1F\n- .inf\n- a b:c#d\n- \"\\u00e9\\\\\" : ~\n  True: +7\n- - -\n";
    let library = known::yaml();
    let lowered = lower(&library).unwrap();
    let model = |input: &[u8]| {
        let (end, mut found) = read(&library, input)?;
        // What is only read ahead leaves nothing, and what is a name of it
        // is one the lowering keeps for itself.
        found.retain(|(name, ..)| !["next", "spaces"].contains(&name.as_str()));
        Some((end, found))
    };
    let plan = |input: &[u8]| run_lowered(&lowered, input);
    let (matched, not) = same(model, plan, &[YAML, more, scalars], b" -:\n#'\t0");
    assert!(matched > 500 && not > 500, "{matched} and {not}");
    assert!(
        [YAML, more, scalars]
            .iter()
            .all(|input| whole(&library, input))
    );
}

#[test]
fn lines_say_what_their_plan_says() {
    let samples: [&[u8]; 3] = [b"one\r\n\ntwo\tthree\nlast", b"\n", COMPACT_JSON];
    let (library, plan) = (known::lines(), plan::known::ascii_lines());
    let model = |input: &[u8]| {
        let (end, mut found) = read(&library, input)?;
        found.retain(|(name, ..)| plan.fields.contains(name));
        Some((end, found))
    };
    let (matched, not) = same(model, |input| run(&plan, input), &samples, b"\n\r\x7f");
    assert!(matched > 100 && not > 100, "{matched} and {not}");
}
