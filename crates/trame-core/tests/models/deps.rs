//! What each type of a library depends on, on models built by hand.

use trame_core::model::deps::{Deps, Missing, Outside, Place, Ref, Target, Via};
use trame_core::model::tree::Tree;
use trame_core::model::{
    Algorithm, Attr, Codec, Endian, Enum, Extent, Instance, InstanceBody, Joined, Knob, Layer,
    Level, Library, Number, Param, Process, Quantity, Region, Relation, Repeat, Setting, Size,
    Switch, Text, Type, Valid, ValueType, What,
};
use trame_core::plan::ByteSet;
use trame_core::prim::{Kind, Order};
use trame_testing::model::expr;
use trame_testing::threads::on_a_stack_of;

use crate::written::{attr, path, structure as user, value};

fn ty(id: &str) -> Type {
    Type {
        id: id.into(),
        ..Type::default()
    }
}

fn holding(mut ty: Type, enums: &[&str]) -> Type {
    ty.enums = enums
        .iter()
        .map(|id| Enum {
            id: id.to_string(),
            values: vec![(1, "one".into())],
        })
        .collect();
    ty
}

/// A field whose only expression is this condition.
fn when(cond: &str) -> Attr {
    Attr {
        cond: Some(expr(cond)),
        ..attr(What::Bytes)
    }
}

fn param(ty: Option<ValueType>, enum_name: Option<&str>) -> Param {
    Param {
        id: "p".into(),
        ty,
        enum_name: enum_name.map(path),
    }
}

fn at(tree: &Tree, written: &str) -> usize {
    let found = (0..tree.nodes().len()).find(|&ty| tree.path(ty) == written);
    found.expect("no such type")
}

/// The references of a type, written `place via target`.
fn refs(tree: &Tree, deps: &Deps, from: &str) -> Vec<String> {
    let shown = |one: &Ref| {
        let target = match one.target {
            Target::Type(ty) => tree.path(ty),
            Target::Enum { declared_in, name } => format!("{} enum {name}", tree.path(declared_in)),
        };
        format!("{:?} {:?} {target}", one.place, one.via)
    };
    deps.refs(at(tree, from)).iter().map(shown).collect()
}

#[test]
fn each_kind_of_reference_is_found_and_resolved_in_order() {
    let mut x = ty("x");
    x.params = vec![
        param(
            Some(ValueType::Array(Box::new(ValueType::User(path("b"))))),
            None,
        ),
        param(None, Some("far")),
    ];
    x.seq = vec![
        user("leaf"),
        user("near"),
        user("a::near"),
        user("part"),
        Attr {
            enum_name: Some(path("shade")),
            ..attr(What::Bytes)
        },
        attr(What::Switch(Switch {
            on: expr("far::one"),
            cases: vec![(Some(expr("a::shade::one")), user("b").what)],
        })),
    ];
    let mut read = user("b");
    read.enum_name = Some(path("a::shade"));
    x.instances = vec![
        Instance {
            id: "i".into(),
            body: InstanceBody::Read {
                pos: Some(expr("sizeof<b>")),
                io: None,
                attr: Box::new(read),
            },
        },
        Instance {
            id: "j".into(),
            body: InstanceBody::Value {
                value: expr("p.as<near>.as<part[]>"),
                enum_name: Some(path("far")),
                cond: Some(expr("bitsizeof<a::near> > 0")),
                evidence: None,
            },
        },
    ];
    x.types = vec![ty("leaf")];
    let mut a = holding(ty("a"), &["shade"]);
    a.types = vec![x, ty("near")];
    let mut main = holding(ty("main"), &["far"]);
    main.types = vec![a, ty("b")];
    let mut other = ty("part");
    other.types = Vec::new();
    let library = Library {
        roots: vec![main, other],
        imports: vec![vec![1], vec![]],
    };
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    let expected = [
        "Param(0) Param main::b",
        "Param(1) EnumOf main enum far",
        "Seq(0) Field main::a::x::leaf",
        "Seq(1) Field main::a::near",
        "Seq(2) Field main::a::near",
        "Seq(3) Field part",
        "Seq(4) EnumOf main::a enum shade",
        "Seq(5) Label main enum far",
        "Seq(5) Label main::a enum shade",
        "Seq(5) Case main::b",
        "Instance(0) SizeOf main::b",
        "Instance(0) Instance main::b",
        "Instance(0) EnumOf main::a enum shade",
        "Instance(1) Cast main::a::near",
        "Instance(1) Cast part",
        "Instance(1) EnumOf main enum far",
        "Instance(1) SizeOf main::a::near",
    ];
    assert_eq!(refs(&tree, &deps, "main::a::x"), expected);
    assert_eq!(deps.missing(), []);
    assert!(refs(&tree, &deps, "main::a").is_empty());
}

#[test]
fn every_expression_of_a_type_is_read() {
    // Each place an expression stands in, each naming its own type.
    let names: Vec<String> = (0..19).map(|at| format!("t{at}")).collect();
    let s = |at: usize| expr(&format!("sizeof<t{at}>"));
    let mut field = attr(What::User {
        path: path("t0"),
        args: vec![s(1)],
    });
    field.extent = Some(Extent::Sized {
        size: Size::Bytes(s(2)),
        terminator: None,
        pad_right: None,
    });
    field.process = Some(Process::Xor(s(3)));
    field.valid = Some(Valid {
        eq: Some(s(4)),
        min: Some(s(5)),
        max: Some(s(6)),
        any_of: vec![s(7)],
        expr: Some(s(8)),
        in_enum: false,
    });
    field.repeat = Some(Repeat::Times(s(9)));
    field.cond = Some(s(10));
    field.parent = Some(s(11));
    let mut custom = attr(What::Bytes);
    custom.process = Some(Process::Custom {
        name: "mine".into(),
        args: vec![s(12)],
    });
    custom.repeat = Some(Repeat::Until(s(13)));
    let nested = expr(
        "[-sizeof<t14>, x[sizeof<t15>], true ? sizeof<t16> : 0, f.g(sizeof<t17>), sizeof<t18>.to_s]",
    );
    let mut root = ty("root");
    root.seq = vec![field, custom];
    root.instances = vec![Instance {
        id: "v".into(),
        body: InstanceBody::Value {
            value: nested,
            enum_name: None,
            cond: None,
            evidence: None,
        },
    }];
    root.types = names.iter().map(|name| ty(name)).collect();
    let library = Library::alone(root);
    let tree = Tree::new(&library);
    let targets: Vec<usize> = Deps::of(&tree)
        .refs(0)
        .iter()
        .map(|one| match one.target {
            Target::Type(ty) => ty,
            Target::Enum { .. } => panic!("an enum"),
        })
        .collect();
    assert_eq!(targets, (1..=19).collect::<Vec<usize>>());
}

/// The types a root refers to, in the order it names them, when they are
/// `count` types nested in it and named `t0`, `t1`, and so on.
fn targets(mut root: Type, count: usize) -> Vec<usize> {
    root.types = (0..count).map(|at| ty(&format!("t{at}"))).collect();
    let library = Library::alone(root);
    let tree = Tree::new(&library);
    let target = |one: &Ref| match one.target {
        Target::Type(ty) => ty,
        Target::Enum { .. } => panic!("an enum"),
    };
    Deps::of(&tree).refs(0).iter().map(target).collect()
}

#[test]
fn every_expression_of_a_relation_is_read() {
    let s = |at: usize| expr(&format!("sizeof<t{at}>"));
    let region = |at: usize| Region::between(s(at), s(at + 1));
    let mut field = attr(What::Bytes);
    let of = vec![
        Quantity::Len(region(0)),
        Quantity::Count(s(2)),
        Quantity::Offset(s(3)),
        Quantity::checksum(Algorithm::Crc32, region(4)),
    ];
    field.relation = Some(Relation {
        cond: Some(s(7)),
        ..Relation::worth(of, s(6))
    });
    let mut root = ty("root");
    root.seq = vec![field];
    assert_eq!(targets(root, 8), (1..=8).collect::<Vec<usize>>());
}

#[test]
fn the_settings_of_every_layer_are_read() {
    let setting = |knob, at: usize| Setting {
        knob,
        value: Some(expr(&format!("sizeof<t{at}>"))),
    };
    let unsaid = Setting {
        knob: Knob::Window,
        value: None,
    };
    let layer = Layer::new;
    let exact = |settings| layer(Codec::Zlib, Level::Exact(settings));
    let mut field = attr(What::Bytes);
    field.layers = vec![
        exact(vec![
            setting(Knob::Effort, 0),
            unsaid,
            setting(Knob::Memory, 1),
        ]),
        layer(Codec::Gzip, Level::Frozen),
        layer(Codec::Json, Level::Tree),
        exact(vec![setting(Knob::Strategy, 2)]),
    ];
    let mut root = ty("root");
    root.seq = vec![field];
    assert_eq!(targets(root, 3), [1, 2, 3]);
}

#[test]
fn what_chooses_the_codec_of_a_layer_is_read() {
    let of = |at: usize| expr(&format!("sizeof<t{at}>"));
    let choice = Switch {
        on: of(0),
        cases: vec![(Some(of(1)), None), (Some(of(2)), Some(Codec::Gzip))],
    };
    let mut field = attr(What::Bytes);
    field.layers = vec![Layer::new(choice, Level::Frozen)];
    let mut root = ty("root");
    root.seq = vec![field];
    assert_eq!(targets(root, 3), [1, 2, 3]);
}

#[test]
fn what_is_joined_is_read() {
    let of = |at: usize| expr(&format!("sizeof<t{at}>"));
    let mut field = attr(What::Bytes);
    field.joined = Some(Joined {
        of: of(0),
        each: of(1),
        cond: Some(of(2)),
    });
    let mut root = ty("root");
    root.seq = vec![field];
    assert_eq!(targets(root, 3), [1, 2, 3]);
}

#[test]
fn a_composite_is_found_by_its_hash_wherever_it_is_used() {
    let mut library = Library::alone(ty("root"));
    let mut pair = ty("pair");
    pair.seq = vec![attr(What::Bytes), attr(What::Bytes)];
    let hash = library.define(pair);
    let unknown = Library::alone(ty("nowhere")).hash();
    let composite = |hash, args| What::Composite {
        hash,
        args,
        types: Vec::new(),
    };
    let mut inner = ty("inner");
    inner.seq = vec![attr(What::Text(Text::Choice(vec![attr(composite(
        hash,
        Vec::new(),
    ))])))];
    library.roots[0].seq = vec![
        attr(composite(hash, vec![expr("sizeof<inner>")])),
        attr(composite(unknown, vec![expr("sizeof<inner>")])),
    ];
    library.roots[0].types = vec![inner];
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    assert_eq!(
        refs(&tree, &deps, "root"),
        [
            "Seq(0) Composite pair",
            "Seq(0) SizeOf root::inner",
            "Seq(1) SizeOf root::inner",
        ]
    );
    assert_eq!(refs(&tree, &deps, "root::inner"), ["Seq(0) Composite pair"]);
    let lost = Missing {
        ty: at(&tree, "root"),
        place: Place::Seq(1),
        via: Via::Composite,
        name: vec![unknown.to_string()],
    };
    assert_eq!(deps.missing(), [lost]);
    assert!(!Via::Composite.names_enum());
    // The composite is read before what uses it.
    let pair = at(&tree, "pair");
    assert!(deps.component(pair) < deps.component(at(&tree, "root::inner")));
    assert_eq!(
        deps.reachable(at(&tree, "root")),
        [at(&tree, "root::inner"), pair]
    );
}

fn named(at: usize) -> What {
    What::User {
        path: path(&format!("t{at}")),
        args: Vec::new(),
    }
}

#[test]
fn what_text_holds_is_read_in_the_order_it_is_written() {
    let s = |at: usize| Some(expr(&format!("sizeof<t{at}>")));
    let text = |text: Text| attr(What::Text(text));
    let mut first = attr(named(0));
    first.cond = s(1);
    let mut second = text(Text::Ahead(Box::new(named(2))));
    second.cond = s(3);
    let third = text(Text::Not(Box::new(named(4))));
    let mut field = text(Text::Choice(vec![first, second, third]));
    field.repeat = Some(Repeat::Many { min: 1 });
    field.cond = s(5);
    let run = text(Text::Run {
        set: ByteSet::EMPTY,
        min: 0,
        max: None,
    });
    let mut last = attr(named(6));
    last.cond = s(7);
    let mut root = ty("root");
    root.seq = vec![field, run, last];
    assert_eq!(targets(root, 8), (1..=8).collect::<Vec<usize>>());
}

#[test]
fn text_held_in_text_is_walked_without_recursion() {
    const DEEP: usize = 2_000;
    // Each way text holds text, alone and then one in the other.
    for kinds in [[0, 0, 0], [1, 1, 1], [2, 2, 2], [0, 1, 2]] {
        let mut what = named(0);
        for at in 0..DEEP {
            what = What::Text(match kinds[at % 3] {
                0 => Text::Ahead(Box::new(what)),
                1 => Text::Not(Box::new(what)),
                _ => Text::Choice(vec![attr(what)]),
            });
        }
        let mut root = ty("root");
        root.seq = vec![attr(what)];
        root.types = vec![ty("t0")];
        let library = Library::alone(root);
        let tree = Tree::new(&library);
        // Far less stack than a call for each text would take.
        let found = on_a_stack_of(128 << 10, || Deps::of(&tree).refs(0).len());
        assert_eq!(found, 1, "{kinds:?}");
    }
}

#[test]
fn the_choice_of_a_byte_order_is_read_where_it_is_declared() {
    let mut root = holding(ty("root"), &["mark"]);
    root.endian = Some(Endian::Switch(Switch {
        on: expr("sizeof<a>"),
        cases: vec![(Some(expr("mark::one")), Order::Little)],
    }));
    root.types = vec![ty("a")];
    let library = Library::alone(root);
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    let expected = ["Endian SizeOf root::a", "Endian Label root enum mark"];
    assert_eq!(refs(&tree, &deps, "root"), expected);
    assert!(refs(&tree, &deps, "root::a").is_empty());
}

#[test]
fn a_name_of_the_language_is_no_reference() {
    let mut root = ty("root");
    let casts = [
        "u1", "u4le", "s2be", "f8", "b3", "b12le", "bool", "str", "bytes", "struct", "io", "any",
        "u1[]", "bytes[]",
    ];
    root.instances = casts
        .iter()
        .map(|name| value("v", &format!("x.as<{name}>")))
        .chain([value("s", "sizeof<u2> + bitsizeof<b7> + sizeof<str>")])
        .collect();
    let builtins = [
        ValueType::Number(Number::Default {
            kind: Kind::Unsigned,
            bytes: 4,
        }),
        ValueType::Bits(3),
        ValueType::Bool,
        ValueType::Str,
        ValueType::Bytes,
        ValueType::Struct,
        ValueType::Io,
        ValueType::Any,
    ];
    root.params = builtins.map(|one| param(Some(one), None)).to_vec();
    let library = Library::alone(root.clone());
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    assert_eq!(deps.refs(0), []);
    assert_eq!(deps.missing(), []);

    // A type of such a name is looked past, as the hashes look past it.
    root.params = Vec::new();
    root.instances = vec![value("v", "x.as<u4> + x.as<str> + sizeof<b3>")];
    root.types = vec![ty("u4"), ty("str"), ty("b3")];
    let library = Library::alone(root);
    let deps = Deps::of(&Tree::new(&library));
    assert_eq!(deps.refs(0), []);
    assert_eq!(deps.missing(), []);
}

#[test]
fn a_name_that_names_nothing_is_listed_where_it_is_written() {
    let mut root = holding(ty("root"), &["kind"]);
    let mut field = user("gone::far");
    field.enum_name = Some(path("lost"));
    root.params = vec![param(Some(ValueType::User(path("p_type"))), None)];
    root.seq = vec![field];
    root.instances = vec![value(
        "v",
        "no::one + x.as<cast[]> + sizeof<size> + kind::one",
    )];
    let mut child = ty("child");
    child.seq = vec![user("nothing")];
    root.types = vec![child];
    let library = Library::alone(root);
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    let missing = |ty, place, via, name| Missing {
        ty,
        place,
        via,
        name: path(name),
    };
    let expected = [
        missing(0, Place::Param(0), Via::Param, "p_type"),
        missing(0, Place::Seq(0), Via::Field, "gone::far"),
        missing(0, Place::Seq(0), Via::EnumOf, "lost"),
        missing(0, Place::Instance(0), Via::Label, "no"),
        missing(0, Place::Instance(0), Via::Cast, "cast"),
        missing(0, Place::Instance(0), Via::SizeOf, "size"),
        missing(1, Place::Seq(0), Via::Field, "nothing"),
    ];
    assert_eq!(deps.missing(), expected);
    assert_eq!(
        refs(&tree, &deps, "root"),
        ["Instance(0) Label root enum kind"]
    );
    assert!(Via::EnumOf.names_enum() && Via::Label.names_enum());
    assert!(!Via::Field.names_enum() && !Via::Cast.names_enum());
}

/// What `child` takes, nested in a root that says nothing but what `around`
/// makes it say.
fn outside(child: Type, around: impl FnOnce(&mut Type)) -> Outside {
    let mut root = ty("root");
    around(&mut root);
    root.types = vec![child];
    let library = Library::alone(root);
    Deps::of(&Tree::new(&library)).outside(1)
}

fn reading(field: Attr) -> Type {
    let mut child = ty("child");
    child.seq = vec![field];
    child
}

#[test]
fn a_type_that_takes_nothing_from_outside_can_be_read_alone() {
    let nothing = outside(reading(when("_io.pos + _index > _.size")), |_| {});
    assert_eq!(nothing, Outside::default());
    assert!(nothing.nothing());

    let parent = outside(reading(when("_parent.len > 0")), |_| {});
    assert_eq!(
        parent,
        Outside {
            parent: true,
            ..Outside::default()
        }
    );
    assert!(!parent.nothing());

    for text in ["_root.len > 0", "a._root.len > 0"] {
        let root = outside(reading(when(text)), |_| {});
        assert_eq!(
            root,
            Outside {
                root: true,
                ..Outside::default()
            },
            "{text}"
        );
        assert!(!root.nothing());
    }
    // The root of a description is its own `_root`, not its own `_parent`.
    let library = Library::alone(reading(when("_root.len + a._root.len + _parent.len > 0")));
    let own = Deps::of(&Tree::new(&library)).outside(0);
    assert_eq!((own.root, own.parent), (false, true));

    let mut given = ty("child");
    given.params = vec![param(Some(ValueType::Bool), None)];
    let params = outside(given, |_| {});
    assert_eq!(
        params,
        Outside {
            params: true,
            ..Outside::default()
        }
    );
    assert!(!params.nothing());
}

#[test]
fn what_is_inherited_is_taken_from_outside_where_it_is_used() {
    let number = |bytes| {
        attr(What::Number(Number::Default {
            kind: Kind::Unsigned,
            bytes,
        }))
    };
    let bits = |order| attr(What::Bits { width: 3, order });
    let text = |encoding: Option<&str>| {
        attr(What::Str {
            encoding: encoding.map(str::to_string),
            zero_ended: true,
        })
    };
    let all = |root: &mut Type| {
        root.endian = Some(Endian::Fixed(Order::Little));
        root.bit_endian = Some(Order::Little);
        root.encoding = Some("ASCII".into());
    };
    let endian = Outside {
        endian: Some(0),
        ..Outside::default()
    };
    let bit_order = Outside {
        bit_order: Some(0),
        ..Outside::default()
    };
    let encoding = Outside {
        encoding: Some(0),
        ..Outside::default()
    };
    let cases = [
        (number(4), endian),
        (bits(None), bit_order),
        (text(None), encoding),
        (number(1), Outside::default()),
        (bits(Some(Order::Big)), Outside::default()),
        (text(Some("UTF-8")), Outside::default()),
        (attr(What::Bytes), Outside::default()),
        // A case of a switch and an instance read as a field does.
        (
            attr(What::Switch(Switch {
                on: expr("1"),
                cases: vec![(None, number(2).what)],
            })),
            endian,
        ),
    ];
    for (field, expected) in cases {
        let what = field.what.clone();
        assert_eq!(outside(reading(field), all), expected, "{what:?}");
        assert_eq!(expected.nothing(), expected == Outside::default());
    }
    let mut late = ty("child");
    late.instances = vec![Instance {
        id: "i".into(),
        body: InstanceBody::Read {
            pos: None,
            io: None,
            attr: Box::new(number(8)),
        },
    }];
    assert_eq!(outside(late, all), endian);

    // Nothing around says it: nothing is taken.
    for field in [number(4), bits(None), text(None)] {
        assert_eq!(outside(reading(field), |_| {}), Outside::default());
    }
    // A type says its own.
    let mut own = reading(number(4));
    own.seq.extend([bits(None), text(None)]);
    all(&mut own);
    assert_eq!(outside(own, all), Outside::default());

    // The nearest type that says it is named.
    let mut leaf = ty("middle");
    leaf.endian = Some(Endian::Fixed(Order::Big));
    leaf.types = vec![reading(number(4))];
    let mut root = ty("root");
    all(&mut root);
    root.types = vec![leaf];
    let library = Library::alone(root);
    assert_eq!(
        Deps::of(&Tree::new(&library)).outside(2).endian,
        Some(1),
        "root::middle"
    );
}

/// A library whose root holds these types, each with a field of each type it
/// is said to refer to.
fn graph(edges: &[(&str, &[&str])]) -> Library {
    let mut root = ty("root");
    root.types = edges
        .iter()
        .map(|(id, targets)| {
            let mut one = ty(id);
            one.seq = targets.iter().map(|target| user(target)).collect();
            one
        })
        .collect();
    Library::alone(root)
}

#[test]
fn types_that_refer_to_each_other_are_one_component_callees_first() {
    let library = graph(&[
        ("a", &["b"]),
        ("b", &["a", "c"]),
        ("c", &["d"]),
        ("d", &["e"]),
        ("e", &["c"]),
        ("f", &["f", "a"]),
        ("g", &[]),
    ]);
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    let id = |name: &str| at(&tree, &format!("root::{name}"));
    let members = |name: &str| deps.components()[deps.component(id(name))].clone();
    assert_eq!(members("a"), [id("a"), id("b")]);
    assert_eq!(members("b"), members("a"));
    assert_eq!(members("e"), [id("c"), id("d"), id("e")]);
    assert_eq!(members("f"), [id("f")]);
    assert_eq!(members("g"), [id("g")]);
    assert_eq!(deps.components().len(), 5);
    for ty in 0..tree.nodes().len() {
        assert!(deps.components()[deps.component(ty)].contains(&ty));
        for one in deps.refs(ty) {
            let Target::Type(target) = one.target else {
                panic!("an enum");
            };
            assert!(deps.component(target) <= deps.component(ty));
        }
    }

    let reach = |name: &str| -> Vec<usize> { deps.reachable(id(name)) };
    let ids = |names: &[&str]| -> Vec<usize> { names.iter().map(|name| id(name)).collect() };
    // In a cycle, a type is among what it depends on; outside one it is not.
    assert_eq!(reach("a"), ids(&["a", "b", "c", "d", "e"]));
    assert_eq!(reach("c"), ids(&["c", "d", "e"]));
    assert_eq!(reach("f"), ids(&["a", "b", "c", "d", "e", "f"]));
    assert_eq!(reach("g"), ids(&[]));
    assert_eq!(deps.reachable(0), ids(&[]));
}

#[test]
fn a_long_chain_of_types_is_walked_without_recursion() {
    const LONG: usize = 10_000;
    // Far less stack than a call for each type of the chain would take.
    let walk = || {
        let mut root = ty("root");
        root.seq = vec![user("t0")];
        root.types = (0..LONG)
            .map(|at| {
                let mut one = ty(&format!("t{at}"));
                if at + 1 < LONG {
                    one.seq = vec![user(&format!("t{}", at + 1))];
                }
                one
            })
            .collect();
        let library = Library::alone(root);
        let tree = Tree::new(&library);
        let deps = Deps::of(&tree);
        assert_eq!(deps.components().len(), LONG + 1);
        assert_eq!(deps.components()[0], [LONG]);
        assert_eq!(deps.component(0), LONG);
        assert_eq!(deps.reachable(0).len(), LONG);
    };
    on_a_stack_of(128 << 10, walk);
}
