//! The bound, held on every pair of what bounds a region or says where it
//! stands, and of what stands in it: the files of one length that a
//! description reads share one at most.
//!
//! What is drawn at random ([`crate::guard`]) meets a fault that takes two
//! things together only by luck. Here every construct that has a rule stands
//! in every kind of place, and [`marks`] says by exhaustive matches what a
//! model can hold: a construct that is in none of the pairs, and that is not
//! in [`UNSCORED`] as having no rule, makes a test fail.
//!
//! # Files
//!
//! There are 65 536 files of two bytes, and some thousands of pairs: that is
//! hours. What a description of these does with a byte turns at a few
//! values, that each of them states ([`Inside`]). The bytes between two of
//! them are one class, and a file whose bytes are of the same classes counts
//! as many times as there are such files. Which byte stands for a class
//! changes from a pair to the next, so that a class that is not one shows.
//! `every_file_of_two_bytes` reads them all, and is run by hand.

use std::collections::{BTreeMap, BTreeSet};

use trame_core::expr::{BinOp, Expr, UnOp};
use trame_core::model::{
    Algorithm, Attr, Codec, Constant, Endian, Extent, InstanceBody, Joined, Layer, Level, Library,
    Meaning, Number, Process, Quantity, Region, Relation, Repeat, Size, Switch, Text, Type, Valid,
    ValueType, What,
};
use trame_core::plan::ByteSet;
use trame_core::prim::Kind as NumberKind;
use trame_testing::lowering::{libraries, library};
use trame_testing::model::{named, number, sized, ty, user};

use super::*;
use crate::guard::{Counting, wide};

/// What is in a region: a type that needs nothing of what is around it, and
/// the bytes at which something of it turns, beside the first few.
enum Inside {
    /// The keys of its `meta`, its fields, and what else it has.
    Written(&'static str, &'static str, &'static str, &'static [u8]),
    /// What no description of this grammar says.
    Made(fn() -> Type, &'static [u8]),
}

use Inside::{Made, Written};

impl Inside {
    fn at(&self) -> &'static [u8] {
        match self {
            Written(_, _, _, at) | Made(_, at) => at,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Written(meta, seq, ..) if meta.is_empty() => seq,
            Written(meta, ..) => meta,
            Made(..) => "a text",
        }
    }

    /// The type, whose name is `i`.
    fn ty(&self) -> Type {
        match self {
            Written(meta, seq, more, _) => written(meta, seq, more),
            Made(make, _) => Type {
                encoding: Some("ASCII".into()),
                ..make()
            },
        }
    }
}

fn written(meta: &str, seq: &str, more: &str) -> Type {
    let mut keys = String::from("id: i, encoding: ASCII");
    for (key, usual) in [("endian", "le"), ("bit-endian", "be")] {
        if !meta.starts_with(key) {
            keys += &format!(", {key}: {usual}");
        }
    }
    let source = format!("meta: {{{keys}, {meta}}}\nseq: [{seq}]\n{more}\n");
    library(&source).roots.swap_remove(0)
}

/// The bytes of two halves whose product is at most two.
const PRODUCTS: &[u8] = &[
    16, 17, 18, 19, 32, 33, 34, 48, 49, 64, 65, 80, 81, 96, 97, 112, 113, 128, 129, 144, 145, 160,
    161, 176, 177, 192, 193, 208, 209, 224, 225, 240, 241,
];

/// Every construct that has a rule, in a few fields each.
#[rustfmt::skip]
const INSIDE: &[Inside] = &[
    // Numbers, and what is said of them.
    Written("", "{id: x, type: u1}", "", &[]),
    Written("", "{id: x, type: u1, valid: {min: 1}}", "", &[]),
    Written("", "{id: x, type: s1, valid: {min: -1, max: 2}}", "", &[]),
    Written("", "{id: x, type: u2le, valid: {max: 300}}", "", &[44, 45]),
    Written("", "{id: x, type: s2be, valid: {any-of: [1, 256, -1]}}", "", &[]),
    Written("endian: be", "{id: x, type: u2, valid: {eq: 1}}", "", &[]),
    Written("endian: {switch-on: _io.size, cases: {2: be, _: le}}", "{id: x, type: u2, valid: {max: 2}}", "", &[]),
    Written("", "{id: x, type: u1, enum: e, valid: {in-enum: true}}", "enums: {e: {0: none, 1: some, 255: last}}", &[]),
    Written("", "{id: a, type: b3, valid: {max: 4}}, {id: b, type: b5}", "", &[160]),
    Written("", "{id: a, type: b3}, {id: b, type: u1, valid: {max: 3}}", "", &[]),
    Written("bit-endian: le", "{id: a, type: b3}, {id: b, type: b1}, {id: c, type: b4, valid: {min: 3}}", "", &[48]),
    Written("", "{id: a, type: b12, valid: {min: 9}}, {id: b, type: b4}", "", &[144]),
    Written("", "{id: a, type: b4le}, {id: b, type: b4le, valid: {max: 2}}", "", &[48]),
    Written("", "{id: a, type: b1, valid: {eq: true}}, {id: b, type: b7}", "", &[]),
    Written("", "{id: n, type: u8, valid: {max: 2}}, {id: x, size: n}", "", &[]),
    Written("", "{id: x, type: f4}, {id: y, type: f4be}", "", &[]),
    Written("", "{id: x, type: f8be}", "", &[]),
    // Constants, and values that are known.
    Written("", "{id: x, contents: [1]}", "", &[]),
    Written("", "{id: x, contents: [1, 0]}", "", &[]),
    Written("", "{id: n, type: u1}, {id: x, type: u1, valid: {eq: n}}", "", &[]),
    Written("", "{id: n, type: u1, valid: {max: 3}}, {id: x, type: s1, valid: {eq: 1 - n}}", "", &[]),
    Written("", "{id: x, type: u1, valid: {eq: _io.size}}", "", &[]),
    Written("", "{id: x, type: u1, valid: {eq: _io.pos}}", "", &[]),
    Written("", "{id: x, size: 1, valid: '[1]'}", "", &[]),
    // The end of the region.
    Written("", "{id: x, size-eos: true}", "", &[]),
    Made(|| ty("i", vec![sized(named("x", What::Opaque), "1")]), &[]),
    Written("", "{id: x, type: u1, repeat: expr, repeat-expr: _io.size - 1}", "", &[]),
    Written("", "{id: x, type: u1, valid: {min: 1}, repeat: eos}", "", &[]),
    Written("", "{id: x, type: u1, valid: {max: 3}, repeat: until, repeat-until: _io.eof}", "", &[]),
    Written("", "{id: x, type: u1, repeat: until, repeat-until: _ == 0}", "", &[]),
    Written("", "{id: x, type: c, repeat: until, repeat-until: _.n < 2}", "types: {c: {seq: [{id: n, type: u1, valid: {max: 3}}]}}", &[]),
    Written("", "{id: x, contents: [1], repeat: eos}", "", &[]),
    Written("", "{id: x, type: u1, if: _io.size > 0, valid: {eq: _io.size}}, {id: r, size-eos: true}", "", &[]),
    Written("", "{id: n, type: u1, if: _io.size > 0}, {id: x, size: n, if: _io.size > 0}", "", &[]),
    Written("", "{id: n, type: u1}, {id: x, type: u1, if: n == 1}", "", &[]),
    Written("", "{id: n, type: u1}, {id: x, size-eos: true, if: n > 3}", "", &[]),
    // Lengths and counts, here and in other structures.
    Written("", "{id: n, type: u1}, {id: x, size: n}", "", &[]),
    Written("", "{id: n, type: s1}, {id: x, type: u1, repeat: expr, repeat-expr: 1 - n}", "", &[]),
    Written("", "{id: n, type: s1}, {id: p, type: c, size: n}", "types: {c: {seq: [{id: x, type: u1, repeat: eos}]}}", &[]),
    Written("", "{id: n, type: b4}, {id: m, type: b4}, {id: x, size: n * m}", "", PRODUCTS),
    Written("", "{id: n, type: u1}, {id: x, size: n}, {id: y, type: u1, repeat: expr, repeat-expr: n}", "", &[]),
    Written("", "{id: n, type: u1}, {id: p, type: c}", "types: {c: {seq: [{id: x, size: _parent.n}]}}", &[]),
    Written("", "{id: n, type: u1}, {id: p, type: c(n)}", "types: {c: {params: [{id: k, type: u1}], seq: [{id: x, size: k}]}}", &[]),
    Written("", "{id: p, type: c}, {id: x, size: p.n}", "types: {c: {seq: [{id: n, type: u1}]}}", &[]),
    Written("", "{id: n, type: u1}, {id: z, size: 0}, {id: p, type: 'c(n, 5, true, \"ab\", z, 3, [n, 1], z)'}",
        "types: {c: {params: [{id: k, type: u1}, {id: b, type: b3}, {id: f, type: bool}, {id: s, type: str}, {id: y, type: bytes}, \
         {id: any, type: any}, {id: l, type: 'u1[]'}, {id: w}], seq: [{id: x, size: 'l[0] + (f ? 0 : b)'}]}}", &[]),
    Written("", "{id: q, type: d}, {id: p, type: 'c(q, q)'}",
        "types: {c: {params: [{id: s, type: struct}, {id: u, type: d}], seq: [{id: x, size: u.n}]}, d: {seq: [{id: n, type: u1}]}}", &[]),
    Written("", "{id: h, type: c}, {id: p, type: d, parent: h}", "types: {c: {seq: [{id: n, type: u1}]}, d: {seq: [{id: x, size: _parent.n}]}}", &[]),
    Written("", "{id: n, type: u1}, {id: x, size: v, if: n > 1}",
        "enums: {e: {1: some}}\ninstances: {v: {value: n - 2, if: n > 1}, w: {value: n, enum: e}}", &[]),
    // One of several.
    Written("", "{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {0: u1, 1: u2le, _: s1}}}", "", &[]),
    Written("", "{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {0: u1, 3: b8}}}", "", &[]),
    Written("", "{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {0: c, 1: d}}}",
        "types: {c: {seq: [{id: x, type: u1, repeat: eos}]}, d: {seq: [{id: k, type: u1}, {id: y, size: k}]}}", &[]),
    Written("", "{id: n, type: u1}, {id: x, size: n, type: {switch-on: n, cases: {0: c, _: d}}}",
        "types: {c: {seq: [{id: x, type: u1, repeat: eos}]}, d: {seq: [{id: k, contents: [1]}]}}", &[]),
    Written("", "{id: n, type: u1}, {id: q, type: c, if: n == 1}",
        "types: {c: {seq: [{id: n, type: u1, valid: {max: 3}}, {id: q, type: c, if: n == 1}]}}", &[]),
    // Text and bytes that end somewhere.
    Written("", "{id: x, type: str, size-eos: true}", "", &[]),
    Written("", "{id: x, type: strz}", "", &[]),
    Written("", "{id: x, type: strz, encoding: UTF-16LE}", "", &[]),
    Written("", "{id: x, type: str, size: 2, terminator: 0}", "", &[]),
    Written("", "{id: x, type: str, size: 2, pad-right: 3}", "", &[]),
    Written("", "{id: x, terminator: 1}", "", &[]),
    Written("", "{id: x, terminator: 1, include: true}", "", &[]),
    Written("", "{id: x, terminator: 1, consume: false}, {id: y, contents: [1]}", "", &[]),
    Written("", "{id: x, terminator: 1, eos-error: false}, {id: r, size-eos: true}", "", &[]),
    Written("", "{id: x, terminator: 0}, {id: n, type: u1, valid: {max: 3}}, {id: y, size: n}", "", &[]),
    // Pieces of text.
    Made(|| ty("i", vec![named("x", run(1, 3, 0, None))]), &[]),
    Made(|| ty("i", vec![named("x", run(1, 3, 1, Some(1))), named("y", run(0, 1, 0, None))]), &[]),
    Made(|| {
        let [two, one] = [vec![1, 1], vec![1]].map(What::Magic);
        choice(vec![named("two", two), Attr::new(one), named("many", run(2, 127, 1, None))])
    }, &[]),
    Made(|| {
        let max = Some(Expr::Int(3));
        let small = Attr { valid: Some(Valid { max, ..Valid::default() }), ..named("n", number("u1")) };
        let c = ty("c", vec![small, named("y", What::Magic(vec![2]))]);
        let ways = vec![named("c", user("c")), named("two", number("u2le")), named("one", number("u1"))];
        Type { types: vec![c], ..choice(ways) }
    }, &[]),
    Made(|| ahead(run(1, 3, 1, None)), &[]),
    Made(|| ahead(What::Magic(vec![1, 2])), &[]),
    Made(|| Type {
        types: vec![ty("c", vec![named("n", number("u1")), named("z", What::Magic(vec![0]))])],
        ..ahead(user("c"))
    }, &[]),
    Made(|| not(What::Magic(vec![1])), &[]),
    Made(|| not(What::Magic(vec![1, 2])), &[]),
    Made(|| Type {
        types: vec![ty("c", vec![named("y", run(1, 3, 1, Some(1)))])],
        ..ty("i", vec![Attr { repeat: Some(Repeat::Many { min: 1 }), ..named("x", user("c")) }])
    }, &[]),
    Made(|| {
        let digits = Attr { means: Some(Meaning::Number { base: 10 }), ..Attr::new(run(1, 2, 1, None)) };
        let nothing = Attr { means: Some(Meaning::Is(Constant::Null)), ..Attr::new(What::Magic(vec![3])) };
        choice(vec![digits, nothing])
    }, &[]),
];

fn choice(ways: Vec<Attr>) -> Type {
    ty("i", vec![named("x", What::Text(Text::Choice(ways)))])
}

fn ahead(what: What) -> Type {
    let ahead = What::Text(Text::Ahead(Box::new(what)));
    ty("i", vec![named("a", ahead), named("x", number("u1"))])
}

fn not(what: What) -> Type {
    let not = What::Text(Text::Not(Box::new(what)));
    ty("i", vec![Attr::new(not), named("x", number("u1"))])
}

fn run(first: u8, last: u8, min: u64, max: Option<u64>) -> What {
    What::Text(Text::Run {
        set: ByteSet::span(first, last),
        min,
        max,
    })
}

/// Lengths and counts made of a number `n`, one for each way of making one.
/// They stand in fewer places: what they are made of has nothing to do with
/// what is around.
const NUMBERS: &[&str] = &[
    "n + 1",
    "n - 1",
    "n * 2",
    "n * 128",
    "n * 4611686018427387904",
    "n * 9223372036854775808 * 2",
    "n / 2",
    "n % 2",
    "n << 1",
    "n >> 1",
    "n & 1",
    "n | 1",
    "n ^ 1",
    "~n & 3",
    "-n",
    "n > 1 ? 1 : 0",
    "(n >= 2 and n < 4).to_i",
    "(n <= 1 or n == 7).to_i",
    "(not (n != 1)).to_i",
    "[1, 0][n % 2]",
    "n.as<u1>",
    "sizeof<u1> * n",
    "f\\\"{n}\\\".length",
    "n + e::some.to_i",
    "n + 'ab'.length",
    "(n * 0.5).to_i",
    "true ? n : 0",
    "[n, 2].min",
    "'ab'.substring(0, 1).length * n",
    "v",
    "_root.n",
];

/// One of the lengths and counts.
fn counted(value: &str) -> [Type; 2] {
    ["size", "type: u1, repeat: expr, repeat-expr"].map(|of| {
        let more = "instances: {v: {value: n + 1}}\nenums: {e: {1: some}}";
        written(
            "",
            &format!("{{id: n, type: u1}}, {{id: x, {of}: \"{value}\"}}"),
            more,
        )
    })
}

/// Where a structure stands, and what bounds it: a description whose type
/// `i` is that structure.
enum Around {
    /// Its fields are those of the file, with these after them.
    Itself(&'static str),
    /// The fields of a description.
    In(String),
    /// The same, with a change to the field that holds it.
    Changed(&'static str, &'static str, fn(&mut Attr)),
    /// Fields whose `i` is a composite, or what a composite is given.
    Composite(&'static str),
    Given(&'static str),
    /// Fields whose `i` is a type of another description.
    Imported(&'static str),
}

impl Around {
    fn name(&self) -> String {
        match self {
            Around::Itself(more) => format!("itself {more}"),
            Around::In(fields) => fields.clone(),
            Around::Changed(name, fields, _) => format!("{name}: {fields}"),
            Around::Composite(fields) => format!("a composite: {fields}"),
            Around::Given(fields) => format!("given to a composite: {fields}"),
            Around::Imported(fields) => format!("imported: {fields}"),
        }
    }

    fn library(&self, inside: &Type) -> Library {
        let root = |keys: &str, fields: &str| {
            format!(
                "meta: {{id: t, encoding: ASCII, endian: le, bit-endian: be{keys}}}\nseq: [{fields}]\n\
                 types: {{o: {{seq: [{{id: q, type: s1, valid: {{max: 3}}}}]}}, i: {{seq: []}}}}\n"
            )
        };
        let within = |fields: &str| {
            let mut library = library(&root("", fields));
            for ty in &mut library.roots[0].types {
                if ty.id == "i" {
                    *ty = inside.clone();
                }
            }
            library
        };
        let holds = |library: &mut Library, change: &dyn Fn(&mut Attr)| {
            for attr in &mut library.roots[0].seq {
                if attr.what == user("i") {
                    change(attr);
                }
            }
        };
        match self {
            Around::Itself(more) => {
                let mut first = inside.clone();
                first.id = "t".into();
                first
                    .seq
                    .extend(library(&root("", more)).roots.swap_remove(0).seq);
                Library::alone(first)
            }
            Around::In(fields) => within(fields),
            Around::Changed(_, fields, change) => {
                let mut library = within(fields);
                holds(&mut library, change);
                library
            }
            Around::Composite(fields) => {
                let mut library = library(&root("", fields));
                let hash = library.define(inside.clone());
                holds(&mut library, &|attr| {
                    attr.what = What::Composite {
                        hash,
                        args: Vec::new(),
                        types: Vec::new(),
                    };
                });
                library
            }
            Around::Given(fields) => {
                let mut library = within(fields);
                let hash = library.define(Type {
                    type_params: vec!["of".into()],
                    ..ty("holder", vec![named("y", What::TypeParam("of".into()))])
                });
                holds(&mut library, &|attr| {
                    attr.what = What::Composite {
                        hash,
                        args: Vec::new(),
                        types: vec![user("i")],
                    };
                });
                library
            }
            Around::Imported(fields) => {
                let mut library = libraries(
                    &[&root(", imports: [i]", fields), "meta: {id: i}\nseq: []\n"],
                    &[&[1], &[]],
                );
                library.roots[0].types.retain(|ty| ty.id != "i");
                library.roots[1] = inside.clone();
                library
            }
        }
    }
}

/// The places of a structure, then what may bound it.
fn arounds() -> Vec<Around> {
    let mut all = vec![
        Around::Itself(""),
        Around::Itself("{id: rest, size-eos: true}"),
        Around::Composite("{id: a, type: i, repeat: eos}"),
        Around::Given("{id: a, type: i}, {id: rest, size-eos: true}"),
        Around::Imported("{id: a, type: i}, {id: rest, size-eos: true}"),
        Around::Changed(
            "as many as are there",
            "{id: a, type: i}, {id: rest, size-eos: true}",
            |attr| {
                attr.repeat = Some(Repeat::Many { min: 0 });
            },
        ),
        Around::Changed("tried first", "{id: a, type: i}", |attr| {
            let ways = vec![named("i", user("i")), named("rest", number("u1"))];
            attr.what = What::Text(Text::Choice(ways));
        }),
        Around::Changed(
            "ahead",
            "{id: a, type: i}, {id: rest, size-eos: true}",
            |attr| {
                attr.what = What::Text(Text::Ahead(Box::new(user("i"))));
            },
        ),
    ];
    let mut fields: Vec<String> = [
        "{id: a, type: i}",
        "{id: a, type: i, if: _io.size > 1}, {id: rest, size-eos: true}",
        "{id: a, type: {switch-on: _io.size, cases: {1: o, _: i}}}, {id: rest, size-eos: true}",
        "{id: k, type: u1}, {id: a, type: {switch-on: k, cases: {0: i, 1: o, _: u1}}}",
        "{id: a, type: i, repeat: eos}",
        "{id: a, type: i, repeat: expr, repeat-expr: 2}, {id: rest, size-eos: true}",
        "{id: k, type: u1}, {id: a, type: i, repeat: expr, repeat-expr: k}",
        "{id: a, type: i, repeat: until, repeat-until: _io.eof}",
        "{id: a, type: i, terminator: 0}",
        "{id: a, type: i, terminator: 0, include: true}",
        "{id: a, type: i, terminator: 0, consume: false}, {id: rest, size-eos: true}",
        "{id: a, type: i, terminator: 1, eos-error: false}, {id: rest, size-eos: true}",
    ]
    .map(String::from)
    .to_vec();
    for (size, before, after) in [
        ("size: 1", "", ", {id: rest, size-eos: true}"),
        ("size: _io.size", "", ""),
        ("size: k", "{id: k, type: u1}, ", ""),
        ("size-eos: true", "", ""),
    ] {
        for end in [
            "",
            ", terminator: 0",
            ", terminator: 0, include: true",
            ", terminator: 1, eos-error: false",
            ", pad-right: 0",
            ", terminator: 1, pad-right: 0",
        ] {
            fields.push(format!("{before}{{id: a, type: i, {size}{end}}}{after}"));
        }
    }
    all.extend(fields.into_iter().map(Around::In));
    all
}

/// The places where the lengths and counts of [`NUMBERS`] stand.
fn few() -> Vec<Around> {
    let after = "{id: rest, size-eos: true}";
    let cut = "{id: a, type: i, size-eos: true, terminator: 0, include: true}";
    vec![
        Around::Itself(""),
        Around::Itself(after),
        Around::In("{id: a, type: i, repeat: eos}".into()),
        Around::In(cut.into()),
    ]
}

/// The bytes, cut in classes where something turns: at each of the first
/// four and of the last two, where a signed one is below zero, and at these.
/// Past the first dozen, two bytes are alike when they are so modulo this.
fn classes(at: &[u8], modulo: u8) -> Vec<Vec<u8>> {
    let mut classes: Vec<((usize, u8), Vec<u8>)> = Vec::new();
    let mut run = 0;
    for byte in 0..=255u8 {
        let turns = [1, 2, 3, 4, 128, 254, 255].contains(&byte);
        run += usize::from(turns || at.contains(&byte) || (modulo > 1 && byte <= 12));
        let key = (run, byte % modulo);
        match classes.iter_mut().find(|(its, _)| *its == key) {
            Some((_, class)) => class.push(byte),
            None => classes.push((key, vec![byte])),
        }
    }
    classes.into_iter().map(|(_, class)| class).collect()
}

/// The files of a length, by the classes of their bytes and by which are the
/// same byte again: one of each, and how many there are like it.
fn files(classes: &[Vec<u8>], length: u32, pair: usize) -> Vec<(Vec<u8>, f64)> {
    let mut files = vec![(Vec::new(), 1.0)];
    let mut state = pair as u64;
    for _ in 0..length {
        let mut longer = Vec::new();
        for (file, like) in files {
            for class in classes {
                let mut used: Vec<u8> = class
                    .iter()
                    .copied()
                    .filter(|byte| file.contains(byte))
                    .collect();
                let others: Vec<u8> = class
                    .iter()
                    .copied()
                    .filter(|byte| !file.contains(byte))
                    .collect();
                let mut each: Vec<(u8, usize)> = used.drain(..).map(|byte| (byte, 1)).collect();
                if !others.is_empty() {
                    state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(11);
                    each.push((others[(state >> 40) as usize % others.len()], others.len()));
                }
                longer.extend(each.into_iter().map(|(byte, count)| {
                    let mut file: Vec<u8> = file.clone();
                    file.push(byte);
                    (file, like * count as f64)
                }));
            }
        }
        files = longer;
    }
    files
}

/// What the files share under both codes, and how many of them are read.
fn share(counting: &mut Counting, files: &[(Vec<u8>, f64)]) -> ([f64; 2], usize) {
    let mut all = ([0.0; 2], 0);
    for (file, like) in files {
        let ([one, other], read) = counting.share(std::iter::once(file.clone()));
        all.0[0] += like * one;
        all.0[1] += like * other;
        all.1 += read;
    }
    all
}

/// A structure in a place.
struct Pair {
    library: Library,
    /// The classes of the bytes of its files.
    classes: Vec<Vec<u8>>,
    /// Whether a byte before it says something of it.
    after: bool,
    name: String,
}

/// The pairs, of one place in so many.
fn pairs(part: usize, of: usize) -> Vec<Pair> {
    let mut all = Vec::new();
    let mut add = |around: &Around, inside: &Type, name: String, classes| {
        let around_name = around.name();
        all.push(Pair {
            library: around.library(inside),
            classes,
            after: around_name.contains("id: k"),
            name: format!("{name} in {around_name}"),
        });
    };
    for around in arounds().iter().skip(part).step_by(of) {
        for (index, inside) in INSIDE.iter().enumerate() {
            add(
                around,
                &inside.ty(),
                format!("{index}: {}", inside.name()),
                classes(inside.at(), 1),
            );
        }
    }
    for value in NUMBERS.iter().skip(part).step_by(of) {
        for around in few() {
            for (what, inside) in counted(value).into_iter().enumerate() {
                // A product by 2^62 is nothing one time in four.
                add(
                    &around,
                    &inside,
                    format!("{value} ({what})"),
                    classes(&[], 4),
                );
            }
        }
    }
    all
}

/// The pairs that are no description, or have no score, and why.
const LEFT_OUT: &[(&str, &str)] = &[
    (
        "a text in itself {id: rest",
        "a type that is worth something has its value and no more",
    ),
    ("_root.n (0) in {id: a", "the first type has no such field"),
    ("_root.n (1) in {id: a", "the first type has no such field"),
    (
        "f\\\"{n}\\\".length (0) in {id: a, type: i, size-eos",
        "the run byte by byte makes no text",
    ),
    (
        "f\\\"{n}\\\".length (1) in {id: a, type: i, size-eos",
        "the run byte by byte makes no text",
    ),
];

fn left_out(pair: &Pair) -> Option<&'static str> {
    let mut names = LEFT_OUT.iter().map(|(name, _)| *name);
    names.find(|name| pair.name.contains(name))
}

/// Holds the bound on the pairs of a part of the places, on the files of up
/// to two bytes, and of three where it does not take long.
fn hold(part: usize, of: usize) {
    let mut read_in: BTreeMap<String, usize> = BTreeMap::new();
    for (index, pair) in pairs(part, of).iter().enumerate() {
        let parser = parser(&pair.library);
        let counting = parser
            .as_ref()
            .ok()
            .and_then(|parser| Counting::new(&pair.library, parser));
        let Some(mut counting) = counting else {
            let why = || (parser.as_ref().err(), rules::ruled(&pair.library));
            assert!(left_out(pair).is_some(), "{}: {:?}", pair.name, why());
            continue;
        };
        let place = pair.name.split_once(" in ").expect("a place").1;
        // How the bits of a byte are paid against the files depends on
        // whether an earlier one has some of them: classes of whole bytes
        // do not tell.
        let whole = !format!("{:?}", pair.library).contains("Bits {");
        let few = pair.classes.len() < 11 && (pair.after || !counting.asks());
        for length in 0..=2 + u32::from(few) {
            let (shares, read) = share(&mut counting, &files(&pair.classes, length, index));
            let most = match whole || length < 2 {
                true => shares[0].max(shares[1]),
                false => shares[0],
            };
            assert!(
                most <= 1.0 + 1e-9,
                "{shares:?} of the files of {length}, {}",
                pair.name
            );
            *read_in.entry(place.to_string()).or_default() += read;
        }
    }
    for (place, read) in read_in {
        assert!(read > 100, "{read} files read in {place}");
    }
}

#[test]
fn the_files_of_every_pair_share_one_at_most_in_the_first_places() {
    hold(0, 4);
}

#[test]
fn the_files_of_every_pair_share_one_at_most_in_the_second_places() {
    hold(1, 4);
}

#[test]
fn the_files_of_every_pair_share_one_at_most_in_the_third_places() {
    hold(2, 4);
}

#[test]
fn the_files_of_every_pair_share_one_at_most_in_the_last_places() {
    hold(3, 4);
}

/// The same with no class: hours, run by hand.
#[test]
#[ignore = "65 536 files for each of the pairs"]
fn every_file_of_two_bytes() {
    let part = std::env::var("PART")
        .ok()
        .and_then(|part| part.parse().ok());
    let of = std::env::var("OF").ok().and_then(|of| of.parse().ok());
    let (mut held, mut most, mut all) = (0, 0.0f64, 0);
    for pair in pairs(part.unwrap_or(0), of.unwrap_or(1)) {
        let Ok(parser) = parser(&pair.library) else {
            continue;
        };
        let Some(mut counting) = Counting::new(&pair.library, &parser) else {
            continue;
        };
        let one = (0..=255u8).map(|byte| vec![byte]);
        let two = (0..=u16::MAX).map(|bytes| bytes.to_be_bytes().to_vec());
        for (shares, read) in [counting.share(one), counting.share(two)] {
            let [free, by_files] = shares;
            assert!(
                free.max(by_files) <= 1.0 + 1e-9,
                "{shares:?}: {}",
                pair.name
            );
            most = most.max(free).max(by_files);
            all += read;
        }
        held += 1;
    }
    println!("{held} pairs, {all} files read, the most that they share is {most}");
}

/// Names for things, and all of them.
macro_rules! marks {
    ($($name:ident)*) => {
        /// Something that a model says, whatever the format.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        enum Mark {
            $($name,)*
        }

        impl Mark {
            const ALL: &'static [Mark] = &[$(Mark::$name,)*];
        }
    };
}

marks! {
    // A type and a library.
    OrderFixed OrderChosen BitOrder Encoding Imports Param TypeParams Value ValueIf ValueEnum Read
    ReadAt ReadIn Nested Enums OpaqueTypes
    // The type of a parameter.
    ParamNumber ParamBits ParamBool ParamStr ParamBytes ParamStruct ParamIo ParamAny ParamUser
    ParamArray ParamFree
    // What a field is.
    Magic Bytes Str StrOfItsOwn StrZero Exact Default Unsigned Signed Float Bits BitsInOrder User
    Args Composite Given TypeParam Switch SwitchOfAll SwitchOfSome SwitchOfContents Opaque Run
    RunOfMost Choice ChoiceNamed ChoiceOfTypes Ahead Not
    // Where it ends, how many there are and when.
    SizedBy SizedToEnd SizedCut SizedPadded Terminated Included Left OrEnd Times ToEnd Until Many If
    Parent Names Means
    // What is said of its value.
    Eq Min Max AnyOf InEnum Checked OfWhole OfBits OfBytes OfFloat OfText OfOthers
    // What it is worked out from, and what decodes it.
    Len Count Offset Checksum Xor Rol Ror Zlib Custom Layer Joined
    // An expression.
    Int Real Text Bool Name EnumLit Array Neg BitNot Negated Ternary Member Call Index Cast SizeOf
    Interp Add Sub Mul Div Rem Shl Shr BitAnd BitOr BitXor Same Other Lt Le Gt Ge And Or
}

/// What a model says. No match here has an arm for the rest: what is added
/// to the model has to be named.
fn marks(library: &Library) -> BTreeSet<Mark> {
    let mut found = BTreeSet::new();
    for ty in library.roots.iter().flat_map(Type::all) {
        let Type {
            id: _,
            endian,
            bit_endian,
            encoding,
            imports,
            params,
            type_params,
            seq,
            instances,
            types,
            enums,
            opaque_types,
            evidence: _,
        } = ty;
        let mut exprs: Vec<&Expr> = Vec::new();
        match endian {
            Some(Endian::Fixed(_)) => found.extend([Mark::OrderFixed]),
            Some(Endian::Switch(choice)) => {
                found.insert(Mark::OrderChosen);
                exprs.extend(choice.exprs());
            }
            None => {}
        }
        let has = |found: &mut BTreeSet<Mark>, is: bool, mark: Mark| {
            if is {
                found.insert(mark);
            }
        };
        has(&mut found, bit_endian.is_some(), Mark::BitOrder);
        has(&mut found, encoding.is_some(), Mark::Encoding);
        has(&mut found, !imports.is_empty(), Mark::Imports);
        has(&mut found, !type_params.is_empty(), Mark::TypeParams);
        has(&mut found, !types.is_empty(), Mark::Nested);
        has(&mut found, !enums.is_empty(), Mark::Enums);
        has(&mut found, *opaque_types, Mark::OpaqueTypes);
        for param in params {
            found.insert(Mark::Param);
            found.insert(match &param.ty {
                None => Mark::ParamFree,
                Some(ValueType::Number(_)) => Mark::ParamNumber,
                Some(ValueType::Bits(_)) => Mark::ParamBits,
                Some(ValueType::Bool) => Mark::ParamBool,
                Some(ValueType::Str) => Mark::ParamStr,
                Some(ValueType::Bytes) => Mark::ParamBytes,
                Some(ValueType::Struct) => Mark::ParamStruct,
                Some(ValueType::Io) => Mark::ParamIo,
                Some(ValueType::Any) => Mark::ParamAny,
                Some(ValueType::User(_)) => Mark::ParamUser,
                Some(ValueType::Array(_)) => Mark::ParamArray,
            });
        }
        let mut attrs: Vec<&Attr> = seq.iter().collect();
        for instance in instances {
            match &instance.body {
                InstanceBody::Value {
                    value,
                    enum_name,
                    cond,
                    evidence: _,
                } => {
                    found.insert(Mark::Value);
                    has(&mut found, enum_name.is_some(), Mark::ValueEnum);
                    has(&mut found, cond.is_some(), Mark::ValueIf);
                    exprs.push(value);
                    exprs.extend(cond);
                }
                InstanceBody::Read { pos, io, attr } => {
                    found.insert(Mark::Read);
                    has(&mut found, pos.is_some(), Mark::ReadAt);
                    has(&mut found, io.is_some(), Mark::ReadIn);
                    exprs.extend(pos.iter().chain(io));
                    attrs.push(attr);
                }
            }
        }
        while let Some(attr) = attrs.pop() {
            field(attr, &mut found, &mut attrs, &mut exprs);
        }
        while let Some(expr) = exprs.pop() {
            found.insert(node(expr));
            exprs.extend(expr.parts());
        }
    }
    found
}

/// What a field says.
fn field<'a>(
    attr: &'a Attr,
    found: &mut BTreeSet<Mark>,
    attrs: &mut Vec<&'a Attr>,
    exprs: &mut Vec<&'a Expr>,
) {
    let Attr {
        id: _,
        what,
        extent,
        process,
        enum_name,
        valid,
        repeat,
        cond,
        parent,
        relation,
        layers,
        joined,
        means,
        evidence: _,
    } = attr;
    let mut whats = vec![what];
    while let Some(what) = whats.pop() {
        match what {
            What::Magic(_) => found.extend([Mark::Magic]),
            What::Bytes => found.extend([Mark::Bytes]),
            What::Str {
                encoding,
                zero_ended,
            } => {
                found.insert(Mark::Str);
                found.extend(encoding.iter().map(|_| Mark::StrOfItsOwn));
                found.extend(zero_ended.then_some(Mark::StrZero));
            }
            What::Number(of) => {
                let kind = match of {
                    Number::Exact(prim) => {
                        found.insert(Mark::Exact);
                        prim.kind()
                    }
                    Number::Default { kind, bytes: _ } => {
                        found.insert(Mark::Default);
                        *kind
                    }
                };
                found.insert(match kind {
                    NumberKind::Unsigned => Mark::Unsigned,
                    NumberKind::Signed => Mark::Signed,
                    NumberKind::Float => Mark::Float,
                });
            }
            What::Bits { width: _, order } => {
                found.insert(Mark::Bits);
                found.extend(order.map(|_| Mark::BitsInOrder));
            }
            What::User { path: _, args } => {
                found.insert(Mark::User);
                found.extend(args.iter().map(|_| Mark::Args));
                exprs.extend(args);
            }
            What::Composite {
                hash: _,
                args,
                types,
            } => {
                found.insert(Mark::Composite);
                found.extend(types.iter().map(|_| Mark::Given));
                exprs.extend(args);
                whats.extend(types);
            }
            What::TypeParam(_) => found.extend([Mark::TypeParam]),
            What::Switch(choice) => {
                found.insert(match choice.default() {
                    Some(_) => Mark::SwitchOfAll,
                    None => Mark::SwitchOfSome,
                });
                found.insert(Mark::Switch);
                exprs.extend(choice.exprs());
                for (_, case) in &choice.cases {
                    found.extend(matches!(case, What::Magic(_)).then_some(Mark::SwitchOfContents));
                    whats.push(case);
                }
            }
            What::Opaque => found.extend([Mark::Opaque]),
            What::Text(Text::Run {
                set: _,
                min: _,
                max,
            }) => {
                found.insert(Mark::Run);
                found.extend(max.map(|_| Mark::RunOfMost));
            }
            What::Text(Text::Choice(ways)) => {
                found.insert(Mark::Choice);
                for way in ways {
                    found.extend(way.id.as_ref().map(|_| Mark::ChoiceNamed));
                    let holds = matches!(way.what, What::User { .. });
                    found.extend(holds.then_some(Mark::ChoiceOfTypes));
                    attrs.push(way);
                }
            }
            What::Text(Text::Ahead(what)) => {
                found.insert(Mark::Ahead);
                whats.push(what);
            }
            What::Text(Text::Not(what)) => {
                found.insert(Mark::Not);
                whats.push(what);
            }
        }
    }
    let terminator = match extent {
        Some(Extent::Sized {
            size,
            terminator,
            pad_right,
        }) => {
            match size {
                Size::Bytes(size) => {
                    found.insert(Mark::SizedBy);
                    exprs.push(size);
                }
                Size::ToEnd => found.extend([Mark::SizedToEnd]),
            }
            found.extend(terminator.map(|_| Mark::SizedCut));
            found.extend(pad_right.map(|_| Mark::SizedPadded));
            *terminator
        }
        Some(Extent::Terminated(terminator)) => {
            found.insert(Mark::Terminated);
            Some(*terminator)
        }
        None => None,
    };
    if let Some(terminator) = terminator {
        found.extend(terminator.include.then_some(Mark::Included));
        found.extend((!terminator.consume).then_some(Mark::Left));
        found.extend((!terminator.eos_error).then_some(Mark::OrEnd));
    }
    match process {
        Some(Process::Xor(by)) => {
            found.insert(Mark::Xor);
            exprs.push(by);
        }
        Some(Process::Rol(by)) => {
            found.insert(Mark::Rol);
            exprs.push(by);
        }
        Some(Process::Ror(by)) => {
            found.insert(Mark::Ror);
            exprs.push(by);
        }
        Some(Process::Zlib) => found.extend([Mark::Zlib]),
        Some(Process::Custom { name: _, args }) => {
            found.insert(Mark::Custom);
            exprs.extend(args);
        }
        None => {}
    }
    if let Some(valid) = valid {
        let Valid {
            eq,
            min,
            max,
            any_of,
            expr,
            in_enum,
        } = valid;
        for (said, mark) in [
            (eq, Mark::Eq),
            (min, Mark::Min),
            (max, Mark::Max),
            (expr, Mark::Checked),
        ] {
            found.extend(said.as_ref().map(|_| mark));
            exprs.extend(said);
        }
        found.extend(any_of.first().map(|_| Mark::AnyOf));
        exprs.extend(any_of);
        found.extend(in_enum.then_some(Mark::InEnum));
        found.insert(match what {
            What::Number(Number::Exact(prim)) if prim.kind() == NumberKind::Float => Mark::OfFloat,
            What::Number(Number::Default {
                kind: NumberKind::Float,
                ..
            }) => Mark::OfFloat,
            What::Number(_) => Mark::OfWhole,
            What::Bits { .. } => Mark::OfBits,
            What::Bytes => Mark::OfBytes,
            What::Str { .. } => Mark::OfText,
            What::Magic(_)
            | What::User { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Switch(_)
            | What::Opaque
            | What::Text(_) => Mark::OfOthers,
        });
    }
    match repeat {
        Some(Repeat::Times(count)) => {
            found.insert(Mark::Times);
            exprs.push(count);
        }
        Some(Repeat::ToEnd) => found.extend([Mark::ToEnd]),
        Some(Repeat::Until(last)) => {
            found.insert(Mark::Until);
            exprs.push(last);
        }
        Some(Repeat::Many { min: _ }) => found.extend([Mark::Many]),
        None => {}
    }
    found.extend(enum_name.iter().map(|_| Mark::Names));
    found.extend(cond.iter().map(|_| Mark::If));
    found.extend(parent.iter().map(|_| Mark::Parent));
    exprs.extend(cond.iter().chain(parent));
    found.extend(layers.first().map(|_| Mark::Layer));
    found.extend(joined.iter().map(|_| Mark::Joined));
    for quantity in relation.iter().flat_map(|relation| &relation.of) {
        found.insert(match quantity {
            Quantity::Len(_) => Mark::Len,
            Quantity::Count(_) => Mark::Count,
            Quantity::Offset(_) => Mark::Offset,
            Quantity::Checksum { .. } => Mark::Checksum,
        });
    }
    // What a piece is worth changes nothing of which bytes are read: one of
    // these is as good as another.
    found.extend(means.as_ref().map(|means| match means {
        Meaning::Is(_)
        | Meaning::Number { base: _ }
        | Meaning::Text
        | Meaning::Char
        | Meaning::List
        | Meaning::Map => Mark::Means,
    }));
}

/// The node of an expression.
fn node(expr: &Expr) -> Mark {
    match expr {
        Expr::Int(_) => Mark::Int,
        Expr::Float(_) => Mark::Real,
        Expr::Str(_) => Mark::Text,
        Expr::Bool(_) => Mark::Bool,
        Expr::Name(_) => Mark::Name,
        Expr::EnumLit { .. } => Mark::EnumLit,
        Expr::Array(_) => Mark::Array,
        Expr::Unary(UnOp::Neg, _) => Mark::Neg,
        Expr::Unary(UnOp::BitNot, _) => Mark::BitNot,
        Expr::Unary(UnOp::Not, _) => Mark::Negated,
        Expr::Ternary(..) => Mark::Ternary,
        Expr::Member(..) => Mark::Member,
        Expr::Call(..) => Mark::Call,
        Expr::Index(..) => Mark::Index,
        Expr::Cast(..) => Mark::Cast,
        Expr::SizeOf { .. } => Mark::SizeOf,
        Expr::Interp(_) => Mark::Interp,
        Expr::Binary(op, ..) => match op {
            BinOp::Add => Mark::Add,
            BinOp::Sub => Mark::Sub,
            BinOp::Mul => Mark::Mul,
            BinOp::Div => Mark::Div,
            BinOp::Rem => Mark::Rem,
            BinOp::Shl => Mark::Shl,
            BinOp::Shr => Mark::Shr,
            BinOp::BitAnd => Mark::BitAnd,
            BinOp::BitOr => Mark::BitOr,
            BinOp::BitXor => Mark::BitXor,
            BinOp::Eq => Mark::Same,
            BinOp::Ne => Mark::Other,
            BinOp::Lt => Mark::Lt,
            BinOp::Le => Mark::Le,
            BinOp::Gt => Mark::Gt,
            BinOp::Ge => Mark::Ge,
            BinOp::And => Mark::And,
            BinOp::Or => Mark::Or,
        },
    }
}

/// What has no rule, with the least that says it: every way to ask for a
/// score says so by name, and none of it is in a pair.
#[rustfmt::skip]
const UNSCORED: &[(&[Mark], Inside)] = &[
    (&[Mark::Checked], Written("", "{id: x, type: u1, valid: {expr: _ > 1}}", "", &[])),
    (&[Mark::OfFloat], Written("", "{id: x, type: f4, valid: {min: 1}}", "", &[])),
    (&[Mark::OfText], Written("", "{id: x, type: str, size: 1, valid: {eq: '\"a\"'}}", "", &[])),
    (&[Mark::OfOthers], Written("", "{id: x, type: {switch-on: 1, cases: {1: u1, _: u2}}, valid: {max: 3}}", "", &[])),
    (&[Mark::SwitchOfContents], Made(|| {
        let cases = vec![(None, What::Magic(vec![1]))];
        ty("i", vec![named("x", What::Switch(Switch { on: Expr::Int(1), cases }))])
    }, &[])),
    (&[Mark::Read], Written("", "{id: n, type: u1}", "instances: {v: {type: u1}}", &[])),
    (&[Mark::Read, Mark::ReadAt], Written("", "{id: n, type: u1}", "instances: {v: {pos: 0, type: u1}}", &[])),
    (&[Mark::Read, Mark::ReadIn], Written("", "{id: n, type: u1}", "instances: {v: {io: _root._io, pos: 0, type: u1}}", &[])),
    (&[Mark::Xor], Written("", "{id: x, size: 1, process: xor(1)}", "", &[])),
    (&[Mark::Rol], Written("", "{id: x, size: 1, process: rol(1)}", "", &[])),
    (&[Mark::Ror], Written("", "{id: x, size: 1, process: ror(1)}", "", &[])),
    (&[Mark::Zlib], Written("", "{id: x, size: 1, process: zlib}", "", &[])),
    (&[Mark::Custom], Written("", "{id: x, size: 1, process: turned(1)}", "", &[])),
    (&[Mark::Len], Made(|| related(Quantity::Len(Region::field("x"))), &[])),
    (&[Mark::Count], Made(|| related(Quantity::Count(Expr::Name("x".into()))), &[])),
    (&[Mark::Offset], Made(|| related(Quantity::Offset(Expr::Name("x".into()))), &[])),
    (&[Mark::Checksum], Made(|| related(Quantity::checksum(Algorithm::Crc32, Region::field("x"))), &[])),
    (&[Mark::Layer], Made(|| {
        let layers = vec![Layer::new(Codec::Hex, Level::Frozen)];
        ty("i", vec![Attr { layers, ..sized(named("x", What::Bytes), "2") }])
    }, &[])),
    (&[Mark::Joined, Mark::Read], Made(|| {
        let mut i = written("", "{id: x, size: 1, repeat: eos}", "instances: {v: {size-eos: true}}");
        if let InstanceBody::Read { attr, .. } = &mut i.instances[0].body {
            let name = |name: &str| Expr::Name(name.into());
            attr.joined = Some(Joined { of: name("x"), each: name("_"), cond: None });
        }
        i
    }, &[])),
];

/// What the core has no plan for: there is no parser, and nothing to score.
const UNREAD: &[(Mark, &str)] = &[
    (
        Mark::OpaqueTypes,
        "a type that nothing defines is read by a function that is given",
    ),
    (Mark::ParamIo, "a stream is no value of a plan"),
];

/// A number that is worth what is measured of the byte after it.
fn related(of: Quantity) -> Type {
    let n = Attr {
        relation: Some(Relation::is(of)),
        ..named("n", number("u1"))
    };
    ty("i", vec![n, sized(named("x", What::Bytes), "1")])
}

/// Every construct is in a pair that has a score, or has no rule.
#[test]
fn every_construct_is_in_a_pair_or_has_no_rule() {
    let mut held: BTreeSet<Mark> = BTreeSet::new();
    let mut without_score = BTreeSet::new();
    for pair in pairs(0, 1) {
        let ruled = |parser: Parser| rules::rules(&pair.library, parser.lowered()).ok();
        match parser(&pair.library).ok().and_then(ruled) {
            Some(_) => held.extend(marks(&pair.library)),
            None => without_score.extend(left_out(&pair)),
        }
    }
    assert_eq!(without_score.len(), LEFT_OUT.len(), "{without_score:?}");
    let mut without: BTreeSet<Mark> = BTreeSet::new();
    for (says, inside) in UNSCORED {
        let library = Around::Itself("").library(&inside.ty());
        let its = marks(&library);
        assert!(
            says.iter().all(|mark| its.contains(mark)),
            "{says:?}: {its:?}"
        );
        let why = rules::ruled(&library).expect_err(&format!("{says:?} has a rule now"));
        assert_eq!(why.lack, Lack::Rule, "{why}");
        without.extend(*says);
    }
    without.extend(UNREAD.iter().map(|(mark, _)| *mark));
    let both: Vec<_> = held.intersection(&without).collect();
    assert!(both.is_empty(), "{both:?}");
    let all = held.len() + without.len();
    let nowhere = |mark: &&Mark| !held.contains(mark) && !without.contains(mark);
    let nowhere: Vec<_> = Mark::ALL.iter().filter(nowhere).collect();
    assert!(nowhere.is_empty() && all == Mark::ALL.len(), "{nowhere:?}");
}

/// Each of the structures is read, whole, from some file: what is in none
/// says nothing of the bound.
#[test]
fn every_structure_of_the_pairs_is_read() {
    let numbers = NUMBERS.iter().flat_map(|value| counted(value));
    let numbers = numbers.map(|ty| (ty, classes(&[], 4)));
    let insides = INSIDE.iter().map(|one| (one.ty(), classes(one.at(), 1)));
    for (inside, classes) in insides.chain(numbers) {
        // One that leaves some bytes is read with something after it.
        let after = Around::Itself("{id: rest, size-eos: true}").library(&inside);
        let library = Around::Itself("").library(&inside);
        let parser = parser(&after).or_else(|_| parser(&library));
        let parser = parser.expect("a parser");
        let library = parser.library().expect("a description").clone();
        let mut counting = Counting::new(&library, &parser).expect("a score");
        let mut read = 0;
        for length in 1..=3 {
            read += share(&mut counting, &files(&classes, length, 0)).1;
        }
        // Numbers of eight bytes, and what follows them.
        for rest in [&[][..], &[0], &[1, 1]] {
            let (shares, more) = counting.share(wide(rest));
            assert!(
                shares[0].max(shares[1]) <= 1.0 + 1e-9,
                "{shares:?}: {:?}",
                inside.seq
            );
            read += more;
        }
        assert!(read > 0, "{:?}", inside.seq);
    }
}

/// The ways of saying something of a number `x`, after another one, `n`.
#[rustfmt::skip]
const SAID: &[&str] = &[
    "valid: {eq: 7}",
    "valid: {eq: n}",
    "valid: {eq: _io.size}",
    "valid: {eq: '_io.size - _io.pos + n'}",
    "enum: e, valid: {eq: 'e::one'}",
    "enum: 'c::f', valid: {eq: 'c::f::two'}",
    "valid: {min: 3}",
    "valid: {min: 3, max: 9}",
    "valid: {any-of: [1, 2, 700]}",
    "enum: e, valid: {in-enum: true}",
    "enum: 'c::f', valid: {in-enum: true}",
];

/// What a thing states is what it states alone, whatever else the
/// description says, and wherever: were what two of them share in the
/// statement of neither, each would be ahead by what nobody pays.
#[test]
fn what_is_stated_does_not_depend_on_what_else_is_said() {
    let stated = |x: &str, y: &str, z: &str| -> Vec<Option<f64>> {
        let field = |name: &str, said: &str| match said {
            "" => format!("{{id: {name}, type: u2}}"),
            said => format!("{{id: {name}, type: u2, {said}}}"),
        };
        let fields = "{id: n, type: u2}, {id: p, type: c}";
        let ty = written(
            "",
            &format!(
                "{fields}, {}, {}, {{id: q, type: d, if: n == 3}}",
                field("x", x),
                field("y", y)
            ),
            &format!(
                "types: {{c: {{seq: [{{id: n, type: u2}}], enums: {{f: {{4: two, 900: three}}}}}}, \
                 d: {{seq: [{fields}, {}]}}}}\nenums: {{e: {{1: one, 5: five, 77: many}}}}",
                field("z", z)
            ),
        );
        let library = Library::alone(ty);
        let said = rules::Said::of(&library).expect("rules");
        let parser = parser(&library).unwrap_or_else(|why| panic!("{x} {y} {z}: {why}"));
        let places = evidence::places(&library, &said, parser.lowered()).expect("places");
        let of = |name: &str| {
            let place = places.iter().find(|place| place.path.ends_with(name));
            place.map(|place| place.stated_bits)
        };
        vec![of("/x"), of("/y"), of("/z")]
    };
    for said in SAID {
        let alone = [
            stated(said, "", ""),
            stated("", said, ""),
            stated("", "", said),
        ];
        let alone: Vec<f64> = (0..3).map(|at| alone[at][at].expect("a place")).collect();
        assert!(alone.iter().all(|bits| *bits > 0.0), "{said}: {alone:?}");
        for other in SAID {
            for (at, [x, y, z]) in [
                (0, [said, other, &""]),
                (0, [said, &"", other]),
                (1, [other, said, &""]),
                (2, [other, &"", said]),
                (2, [other, other, said]),
            ] {
                let with = stated(x, y, z)[at].expect("a place");
                let same = (with - alone[at]).abs() < 1e-9;
                assert!(same, "{said} with {other}: {with} and not {}", alone[at]);
            }
        }
    }
}
