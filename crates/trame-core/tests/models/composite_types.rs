//! Types as parameters of a composite: stored, hashed, listed among what a
//! type depends on, and checked. The lowering refuses them as it does every
//! composite.

use trame_core::expr::{BinOp, Expr};
use trame_core::hash::Hash;
use trame_core::lower::lower;
use trame_core::model::check::{Step, Taken, Wrong, faults};
use trame_core::model::deps::{Deps, Missing, Outside, Place, Ref, Target, Via};
use trame_core::model::hash::Hashes;
use trame_core::model::store::{Error, ErrorKind, MAX_TYPE_ARG_DEPTH, parse};
use trame_core::model::tree::Tree;
use trame_core::model::{
    Algorithm, Attr, Codec, Endian, Enum, Evidence, Extent, Instance, InstanceBody, Layer, Level,
    Library, Number, Param, Quantity, Region, Relation, Size, Switch, Text, Type, What,
};
use trame_core::plan::ByteSet;
use trame_core::prim::{Kind, Order};
use trame_testing::model::{expr, named, number, ty, user};
use trame_testing::threads::on_a_stack_of;

use crate::nesting::given_deep;
use crate::written::{
    attr, generic, given, holding, little, times, type_param as param, user_with,
};
use crate::{kept, told_apart};

// Structures.

/// A number whose byte order is that of the type around.
fn inherited(bytes: usize) -> What {
    let kind = Kind::Unsigned;
    What::Number(Number::Default { kind, bytes })
}

fn sized(attr: Attr) -> Attr {
    Attr {
        extent: Some(Extent::Sized {
            size: Size::Bytes(expr("4")),
            terminator: None,
            pad_right: None,
        }),
        ..attr
    }
}

/// A list of anything after its count.
fn list() -> Type {
    let items = times("count", named("items", param("item")));
    generic("list", &["item"], vec![named("count", number("u1")), items])
}

/// Something after something else.
fn pair() -> Type {
    let seq = vec![named("a", param("a")), named("b", param("b"))];
    generic("pair", &["a", "b"], seq)
}

/// A library whose first type, little endian, is built from the hash of a
/// composite.
fn using(composite: Type, build: impl FnOnce(Hash) -> Type) -> Library {
    crate::written::using([composite], |[hash]| little(build(hash)))
}

/// One use of the list, given this.
fn list_of(what: What) -> Library {
    using(list(), |list| ty("t", vec![attr(given(list, vec![what]))]))
}

/// The same, with a type the use can name.
fn list_beside(what: What, inner: Type) -> Library {
    let mut library = list_of(what);
    library.roots[0].types = vec![inner];
    library
}

// Checks of the stored form.

// Hash.

#[test]
fn what_is_given_counts_in_the_hash() {
    let hash = Hash::of(b"a");
    let one = |types| holding(vec![attr(given(hash, types))]);
    let mut with_value = one(vec![number("u1")]);
    let What::Composite { args, .. } = &mut with_value.roots[0].seq[0].what else {
        unreachable!()
    };
    args.push(expr("1"));
    told_apart(&[
        one(vec![]),
        with_value,
        one(vec![number("u1")]),
        one(vec![number("u2le")]),
        one(vec![number("u1"), number("u2le")]),
        one(vec![number("u2le"), number("u1")]),
        one(vec![user("nowhere")]),
        one(vec![user_with("nowhere", &["1"])]),
        one(vec![given(hash, vec![])]),
        one(vec![given(hash, vec![number("u1")])]),
        one(vec![param("p")]),
        one(vec![param("q")]),
        holding(vec![attr(given(Hash::of(b"b"), vec![number("u1")]))]),
        // Kept, though it cannot be given.
        one(vec![What::Bytes]),
    ]);
}

#[test]
fn a_type_given_is_its_content_whatever_its_name() {
    let of = |name: &str, seq: Vec<Attr>| list_beside(user(name), ty(name, seq)).hash();
    let x = |id: &str| vec![named(id, number("u1"))];
    assert_eq!(of("point", x("x")), of("dot", x("x")));
    assert_ne!(of("point", x("x")), of("point", x("y")));
    // The byte order of a number is the one the use stands in, as if it
    // were written.
    let order = |order, what| {
        let mut library = list_of(what);
        library.roots[0].endian = Some(Endian::Fixed(order));
        library.hash()
    };
    let little = order(Order::Little, inherited(4));
    assert_eq!(little, order(Order::Little, number("u4le")));
    assert_eq!(little, order(Order::Big, number("u4le")));
    assert_ne!(little, order(Order::Big, inherited(4)));
}

#[test]
fn a_composite_says_how_many_types_it_takes_and_where_each_goes() {
    let hash = |composite: Type| {
        let library = Library::alone(composite);
        kept(&library);
        library.hash()
    };
    let field = |name: &str| vec![attr(param(name))];
    let one = hash(generic("c", &["a"], field("a")));
    // The names of the parameters are not covered: their places are.
    assert_eq!(hash(generic("c", &["b"], field("b"))), one);
    let first = hash(generic("c", &["a", "b"], field("a")));
    let second = hash(generic("c", &["a", "b"], field("b")));
    assert_eq!(hash(generic("c", &["b", "a"], field("a"))), second);
    let none = hash(generic("c", &[], field("a")));
    let all = [one, first, second, none];
    for (index, hash) in all.iter().enumerate() {
        assert!(!all[..index].contains(hash), "{index}");
    }
    // A parameter nothing uses is one all the same.
    assert_ne!(hash(generic("c", &["a"], vec![])), hash(ty("c", vec![])));
}

#[test]
fn a_type_parameter_is_not_the_type_of_the_same_name() {
    // `item` is a type of the composite and one of its type parameters.
    let of = |what: What| {
        let mut composite = generic("c", &["item"], vec![attr(what)]);
        composite.types = vec![ty("item", vec![attr(number("u1"))])];
        composite
    };
    told_apart(&[
        Library::alone(of(param("item"))),
        Library::alone(of(user("item"))),
    ]);
    let targets = |composite: Type| {
        let library = Library::alone(composite);
        let tree = Tree::new(&library);
        assert_eq!(faults(&tree), []);
        let deps = Deps::of(&tree);
        assert_eq!(deps.missing(), []);
        let is = |one: &Ref| one.target == Target::Type(1);
        assert!(deps.refs(0).iter().all(is));
        deps.refs(0).len()
    };
    assert_eq!(targets(of(param("item"))), 0);
    assert_eq!(targets(of(user("item"))), 1);
    // Neither stands for the other when it is not there.
    let mut undeclared = of(param("item"));
    undeclared.type_params.clear();
    let library = Library::alone(undeclared);
    let tree = Tree::new(&library);
    assert_eq!(faults(&tree)[0].wrong, Wrong::NoTypeParam("item".into()));
    assert_eq!(Deps::of(&tree).missing().len(), 1);
    let mut nothing = of(user("item"));
    nothing.types.clear();
    let library = Library::alone(nothing);
    let missing = Deps::of(&Tree::new(&library)).missing().to_vec();
    assert_eq!(missing[0].via, Via::Field);
    // The types inside a composite see its type parameters.
    let inside = |name: &str| {
        let inner = ty("inner", vec![attr(param(name))]);
        let mut composite = generic("c", &["a", "b"], vec![attr(user("inner"))]);
        composite.types = vec![inner];
        Library::alone(composite)
    };
    told_apart(&[inside("a"), inside("b"), inside("c")]);
    assert_eq!(faults(&Tree::new(&inside("b"))), []);
}

/// A tree: a node holds a list of nodes, which is a composite.
fn forest(name: &str, mark: &str, child: &str) -> Library {
    using(list(), |list| Type {
        types: vec![
            ty(
                name,
                vec![
                    named("mark", number(mark)),
                    named("children", given(list, vec![user(child)])),
                ],
            ),
            ty("leaf", vec![named("mark", number(mark))]),
        ],
        ..ty("t", vec![attr(user(name))])
    })
}

#[test]
fn a_type_that_holds_itself_through_a_composite_is_a_cycle() {
    let library = forest("node", "u1", "node");
    kept(&library);
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    // It is found, and hashed by its shape.
    assert!(deps.reachable(1).contains(&1));
    assert_eq!(faults(&tree), []);
    assert_eq!(library.hash(), forest("other", "u1", "other").hash());
    assert_ne!(library.hash(), forest("node", "u2le", "node").hash());
    assert_ne!(library.hash(), forest("node", "u1", "leaf").hash());
    // Two types that hold each other are one component.
    let mut ring = library.clone();
    let node = ring.roots[0].types[0].clone();
    let other = Type {
        id: "leaf".into(),
        ..node
    };
    let hold = |ty: &mut Type, name: &str| {
        let What::Composite { types, .. } = &mut ty.seq[1].what else {
            unreachable!()
        };
        *types = vec![user(name)];
    };
    ring.roots[0].types[1] = other;
    hold(&mut ring.roots[0].types[0], "leaf");
    let tree = Tree::new(&ring);
    assert_eq!(Deps::of(&tree).component(1), Deps::of(&tree).component(2));
    let hashes = Hashes::of(&tree);
    assert_eq!(hashes.get(1), hashes.get(2));
}

/// A composite holds itself by its name, which is a cycle, and not by its
/// hash: giving it its own hash changes that hash.
#[test]
fn a_composite_given_itself_is_no_longer_itself() {
    let mut library = Library::alone(Type::default());
    let list = library.define(list());
    let node = |child: What| ty("node", vec![attr(given(list, vec![child]))]);
    let mut hash = library.define(node(number("u1")));
    for _ in 0..3 {
        let next = library.define(node(given(hash, vec![])));
        assert_ne!(next, hash);
        hash = next;
    }
    let by_name = library.define(node(user("node")));
    assert_ne!(by_name, hash);
    library.roots[0].seq = vec![attr(given(by_name, vec![]))];
    let tree = Tree::new(&library);
    assert_eq!(faults(&tree), []);
    let deps = Deps::of(&tree);
    let root = Hashes::of(&tree).root(&tree, by_name).unwrap();
    assert!(deps.reachable(root).contains(&root));
}

// Stored form.

/// What says nothing of types takes no byte for them, and what does has one
/// writing.
#[test]
fn types_are_written_only_where_there_are_some() {
    let word = |n: u64| n.to_le_bytes().to_vec();
    let text = |s: &str| [word(s.len() as u64), s.as_bytes().to_vec()].concat();
    let hash = Hash::of(b"a");
    // The field, but for its `what` and its absent id; then the instances,
    // the types and the enums.
    let after = [vec![0; 8], word(0), vec![0], word(0), word(0), word(0)].concat();
    let library = |what: Vec<u8>, end: Vec<u8>| {
        [
            b"trame model 4\n".to_vec(),
            word(1),
            text("t"),
            vec![0; 3],
            word(0),
            word(0),
            word(1),
            vec![0],
            what,
            after.clone(),
            end,
            word(1),
            word(0),
        ]
        .concat()
    };
    let none = holding(vec![attr(given(hash, vec![]))]);
    let bare = [vec![9], hash.bytes().to_vec(), word(0)].concat();
    assert_eq!(kept(&none), library(bare.clone(), vec![0]));

    let mut some = holding(vec![attr(given(hash, vec![What::Bytes, param("p")]))]);
    some.roots[0].type_params = vec!["p".into()];
    let types = [word(2), vec![1, 11], text("p")].concat();
    let uses = [vec![10], hash.bytes().to_vec(), word(0), types].concat();
    let declares = [vec![2], word(1), text("p"), vec![0]].concat();
    assert_eq!(kept(&some), library(uses, declares));

    // A list of none is not how none is written.
    let empty = [vec![10], hash.bytes().to_vec(), word(0), word(0)].concat();
    let bytes = library(empty.clone(), vec![0]);
    let error = parse(&bytes).unwrap_err();
    let start = library(vec![], vec![]).len() - 16 - after.len();
    let kind = ErrorKind::Empty("type arguments");
    let at = start + empty.len() - 8;
    assert_eq!(error, Error { at, kind });
    let said = error.to_string();
    let expected = format!("no type arguments, where some are said to be, at byte {at}");
    assert_eq!(said, expected);
    let bytes = library(bare, [vec![2], word(0), vec![0]].concat());
    let kind = ErrorKind::Empty("type parameters");
    let at = bytes.len() - 16 - 1 - 8;
    assert_eq!(parse(&bytes), Err(Error { at, kind }));
}

#[test]
fn a_type_with_type_parameters_keeps_its_evidence() {
    let evidence = Evidence {
        support: 1,
        ..Evidence::default()
    };
    let bare = Library::alone(list());
    let mut library = bare.clone();
    library.roots[0].evidence = Some(evidence);
    assert_ne!(kept(&library), kept(&bare));
    assert_eq!(library.hash(), bare.hash());
}

// Dependencies.

/// Every reference of the first type: where, what makes it, to what.
fn refs(library: &Library) -> Vec<String> {
    let tree = Tree::new(library);
    let deps = Deps::of(&tree);
    let one = deps.refs(0).iter().map(|one| {
        let to = match one.target {
            Target::Type(ty) => tree.path(ty),
            Target::Enum { name, .. } => format!("enum {name}"),
        };
        format!("{:?} {:?} {to}", one.place, one.via)
    });
    one.collect()
}

#[test]
fn what_is_given_is_something_the_type_that_gives_it_depends_on() {
    let mut composites = Hash::of(b"");
    let library = using(pair(), |pair| {
        composites = pair;
        let inner = given(pair, vec![user("b"), user_with("c", &["sizeof<d>"])]);
        let both = given(pair, vec![user_with("a", &["mark::one"]), inner]);
        let choice = Text::Choice(vec![named("one", both), attr(user("a"))]);
        Type {
            types: ["a", "b", "c", "d"].map(|id| ty(id, vec![])).into(),
            enums: vec![Enum {
                id: "mark".into(),
                values: vec![(1, "one".into())],
            }],
            ..ty("t", vec![attr(What::Text(choice))])
        }
    });
    let expected = [
        "Seq(0) Composite pair",
        "Seq(0) TypeArg t::a",
        "Seq(0) Label enum mark",
        "Seq(0) Composite pair",
        "Seq(0) TypeArg t::b",
        "Seq(0) TypeArg t::c",
        "Seq(0) SizeOf t::d",
        "Seq(0) Field t::a",
    ];
    assert_eq!(refs(&library), expected);
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    assert_eq!(deps.missing(), []);
    assert_eq!(deps.reachable(0), [1, 2, 3, 4, 5]);
    // The composite does not depend on what a use gives it.
    assert!(deps.reachable(5).is_empty());
}

#[test]
fn what_is_given_and_names_nothing_is_missing() {
    let (known, unknown) = (Library::alone(pair()).hash(), Hash::of(b"none"));
    let library = using(pair(), |pair| {
        assert_eq!(pair, known);
        let types = vec![user("a::b"), given(unknown, vec![param("c")])];
        ty("t", vec![attr(What::Bytes), attr(given(pair, types))])
    });
    let deps = Deps::of(&Tree::new(&library)).missing().to_vec();
    let missing = |via, name: &[&str]| Missing {
        ty: 0,
        place: Place::Seq(1),
        via,
        name: name.iter().map(|part| part.to_string()).collect(),
    };
    let expected = [
        missing(Via::TypeArg, &["a", "b"]),
        missing(Via::Composite, &[&unknown.to_string()]),
        missing(Via::TypeParam, &["c"]),
    ];
    assert_eq!(deps, expected);
    assert!(!Via::TypeArg.names_enum() && !Via::TypeParam.names_enum());
}

#[test]
fn a_type_that_holds_a_type_parameter_is_not_read_alone() {
    let mut composite = generic("c", &["a"], vec![]);
    composite.types = vec![
        ty("uses", vec![attr(param("a"))]),
        ty("does not", vec![attr(param("b"))]),
    ];
    let library = Library::alone(composite);
    let tree = Tree::new(&library);
    let deps = Deps::of(&tree);
    let takes = Outside {
        type_params: true,
        ..Outside::default()
    };
    assert_eq!(deps.outside(0), takes);
    assert_eq!(deps.outside(1), takes);
    assert!(deps.outside(2).nothing());
    // A number that is given takes its order where it is given.
    let library = using(list(), |list| Type {
        types: vec![ty("inner", vec![attr(given(list, vec![inherited(2)]))])],
        ..ty("t", vec![])
    });
    let deps = Deps::of(&Tree::new(&library)).outside(1);
    assert_eq!(deps.endian, Some(0));
}

#[test]
fn types_given_are_walked_without_recursion() {
    let mut library = holding(vec![attr(given_deep(2_000, user("last")))]);
    library.roots[0].types = vec![ty("last", vec![])];
    let tree = Tree::new(&library);
    let (refs, missing) = on_a_stack_of(256 << 10, || {
        let deps = Deps::of(&tree);
        (deps.refs(0).len(), deps.missing().len())
    });
    assert_eq!((refs, missing), (1, 2_000));
}

// Check.

/// The faults of a library, each with its type and where in the field.
fn found(library: &Library) -> Vec<(usize, Vec<Step>, Wrong)> {
    let faults = faults(&Tree::new(library)).into_iter();
    faults.map(|one| (one.ty, one.inside, one.wrong)).collect()
}

#[track_caller]
fn fine(library: &Library) {
    assert_eq!(found(library), []);
}

/// The one thing wrong is with what the first type gives.
#[track_caller]
fn wrongly_given(library: &Library, wrong: Wrong) {
    assert_eq!(found(library), [(0, vec![Step::Given(0)], wrong)]);
}

#[test]
fn a_composite_is_given_as_many_types_as_it_takes() {
    let of = |count| {
        using(pair(), |pair| {
            ty("t", vec![attr(given(pair, vec![number("u1"); count]))])
        })
    };
    fine(&of(2));
    for given in [0, 1, 3] {
        let wrong = Wrong::TypeArguments { given, wanted: 2 };
        assert_eq!(found(&of(given)), [(0, vec![], wrong)]);
    }
    let none = using(ty("c", vec![attr(number("u1"))]), |c| {
        ty("t", vec![attr(given(c, vec![number("u1")]))])
    });
    let wrong = Wrong::TypeArguments {
        given: 1,
        wanted: 0,
    };
    assert_eq!(found(&none), [(0, vec![], wrong)]);
}

/// A type used by its name is given values only.
#[test]
fn a_composite_with_type_parameters_is_not_used_by_its_name() {
    let itself = |types: &[&str]| {
        let mut composite = generic("c", types, vec![named("n", number("u1"))]);
        let next = named("next", user("c"));
        composite.seq.push(times("n", next));
        Library::alone(composite)
    };
    fine(&itself(&[]));
    let wrong = Wrong::TypeArguments {
        given: 0,
        wanted: 1,
    };
    assert_eq!(found(&itself(&["a"])), [(0, vec![], wrong)]);
}

#[test]
fn a_body_names_the_type_parameters_that_are_declared() {
    let body = |what| Library::alone(generic("c", &["a"], vec![attr(what)]));
    let hash = Library::alone(list()).hash();
    let lost = || Wrong::NoTypeParam("b".into());
    fine(&body(param("a")));
    assert_eq!(found(&body(param("b"))), [(0, vec![], lost())]);
    let held = |name| What::Text(Text::Ahead(Box::new(param(name))));
    fine(&body(held("a")));
    assert_eq!(found(&body(held("b"))), [(0, vec![Step::Held], lost())]);
    // Given on to another composite, too.
    let on = |name: &str| {
        let mut library = body(given(hash, vec![param(name)]));
        library.define(list());
        library
    };
    fine(&on("a"));
    wrongly_given(&on("b"), lost());
}

#[test]
fn type_parameters_are_those_of_a_composite_and_each_has_a_name() {
    let twice = Library::alone(generic("c", &["a", "b", "a"], vec![]));
    let named_twice = Wrong::TypeParamTwice("a".into());
    assert_eq!(found(&twice), [(0, vec![], named_twice)]);
    let inside = |params: &[&str]| {
        Library::alone(Type {
            types: vec![generic("inner", params, vec![])],
            ..ty("t", vec![])
        })
    };
    fine(&inside(&[]));
    assert_eq!(found(&inside(&["a"])), [(1, vec![], Wrong::NotAComposite)]);
}

#[test]
fn what_is_given_reads_by_itself() {
    let run = Text::Run {
        set: ByteSet::of(b"a"),
        min: 1,
        max: None,
    };
    let string = |zero_ended| What::Str {
        encoding: Some("ASCII".into()),
        zero_ended,
    };
    for what in [
        What::Magic(b"x".to_vec()),
        What::Bytes,
        string(false),
        string(true),
        What::Bits {
            width: 8,
            order: None,
        },
        What::Opaque,
        What::Text(run),
        // What these hold is not given, and is not said to be wrong too.
        What::Text(Text::Not(Box::new(What::Magic(b"x".to_vec())))),
        What::Switch(Switch {
            on: expr("1"),
            cases: vec![(None, What::Bytes)],
        }),
    ] {
        wrongly_given(&list_of(what.clone()), Wrong::NotGivable);
        // As a type of one field, it is.
        let inner = ty("inner", vec![sized(attr(what))]);
        fine(&list_beside(user("inner"), inner));
    }
    fine(&list_of(number("u1")));
    fine(&list_of(number("f8be")));
    // A type that is not there is a name that names nothing, which is not
    // a fault of what is given.
    fine(&list_of(user("nowhere")));
    let none = Hash::of(b"none");
    wrongly_given(&list_of(given(none, vec![])), Wrong::UnknownComposite(none));
}

#[test]
fn a_composite_given_is_looked_at_as_any_use() {
    let nested = |types: Vec<What>, args: Vec<Expr>| {
        using(list(), |hash| {
            let inner = What::Composite { hash, args, types };
            ty("t", vec![attr(given(hash, vec![inner]))])
        })
    };
    fine(&nested(vec![number("u1")], vec![]));
    let wrong = Wrong::TypeArguments {
        given: 0,
        wanted: 1,
    };
    wrongly_given(&nested(vec![], vec![]), wrong);
    let wrong = Wrong::Arguments {
        given: 1,
        wanted: 0,
    };
    wrongly_given(&nested(vec![number("u1")], vec![expr("1")]), wrong);
    let inside = found(&nested(vec![What::Opaque], vec![]));
    let steps = vec![Step::Given(0), Step::Given(0)];
    assert_eq!(inside, [(0, steps, Wrong::NotGivable)]);
}

#[test]
fn a_type_given_takes_nothing_from_around() {
    let of = |size: &str| {
        let data = named("data", What::Bytes);
        let data = Attr {
            extent: Some(Extent::Sized {
                size: Size::Bytes(expr(size)),
                terminator: None,
                pad_right: None,
            }),
            ..data
        };
        ty("inner", vec![data])
    };
    let parent = || Wrong::Takes(Taken::Parent);
    fine(&list_beside(user("inner"), of("_root._sizeof")));
    wrongly_given(&list_beside(user("inner"), of("_parent.n")), parent());
    // What it reads has it around, and no more.
    let holding = |size| {
        let outer = ty("outer", vec![named("n", number("u1")), attr(user("inner"))]);
        let mut library = list_beside(user("outer"), outer);
        library.roots[0].types.push(of(size));
        library
    };
    fine(&holding("_parent.n"));
    wrongly_given(&holding("_parent._parent.n"), parent());
    // Its arguments are written where the use is, and may name what is there.
    let mut library = list_beside(user_with("inner", &["_parent.n"]), of("n"));
    library.roots[0].types[0].params = vec![Param {
        id: "n".into(),
        ty: None,
        enum_name: None,
    }];
    fine(&library);
    // A composite that writes them takes them from around itself.
    let composite = library.roots[0].clone();
    let mut around = Library::alone(Type::default());
    around.define(list());
    let hash = around.define(composite);
    around.roots[0].seq = vec![attr(given(hash, vec![]))];
    assert_eq!(found(&around), [(0, vec![], parent())]);
}

#[test]
fn a_number_or_a_string_given_says_its_order_and_its_encoding() {
    let unordered = |mut library: Library| {
        library.roots[0].endian = None;
        library
    };
    let order = || Wrong::Takes(Taken::ByteOrder);
    fine(&list_of(inherited(4)));
    fine(&unordered(list_of(inherited(1))));
    fine(&unordered(list_of(number("u4le"))));
    wrongly_given(&unordered(list_of(inherited(4))), order());
    let inner = |what| ty("inner", vec![sized(attr(what))]);
    let of = |what| list_beside(user("inner"), inner(what));
    fine(&of(inherited(4)));
    wrongly_given(&unordered(of(inherited(4))), order());
    let string = What::Str {
        encoding: None,
        zero_ended: false,
    };
    let mut library = of(string);
    wrongly_given(&library, Wrong::Takes(Taken::Encoding));
    library.roots[0].encoding = Some("ASCII".into());
    fine(&library);
}

#[test]
fn what_is_given_is_not_read_as_bytes_under_a_syntax() {
    let of = |codec, level, wanted: usize| {
        move |types: Vec<What>| {
            let field = Attr {
                layers: vec![Layer::new(codec, level)],
                ..sized(attr(param(["a", "b"][wanted])))
            };
            // In a type inside the composite, as well as in itself.
            let mut composite = generic("c", &["a", "b"], vec![attr(user("inner"))]);
            composite.types = vec![ty("inner", vec![field])];
            using(composite, |c| Type {
                types: vec![ty("empty", vec![]), ty("full", vec![attr(number("u1"))])],
                ..ty("t", vec![attr(given(c, types))])
            })
        }
    };
    let json = of(Codec::Json, Level::Tree, 0);
    fine(&json(vec![user("empty"), number("u1")]));
    let json = of(Codec::Json, Level::Tree, 0);
    wrongly_given(&json(vec![number("u1"), number("u1")]), Wrong::BytesOfTree);
    let json = of(Codec::Json, Level::Tree, 0);
    wrongly_given(&json(vec![user("full"), number("u1")]), Wrong::BytesOfTree);
    let second = of(Codec::Json, Level::Tree, 1);
    fine(&second(vec![number("u1"), user("empty")]));
    let bytes = of(Codec::Hex, Level::Frozen, 0);
    fine(&bytes(vec![number("u1"), number("u1")]));
}

/// Nothing is known in the composite of what the type parameter stands for.
#[test]
fn a_type_parameter_is_not_followed() {
    let relation = |field: &str| {
        let (first, last) = (expr(field), expr(field));
        Relation::is(Quantity::Len(Region { first, last }))
    };
    let body = |relation, on: What| {
        let n = Attr {
            relation: Some(relation),
            ..named("n", on)
        };
        let seq = vec![n, named("a", param("a"))];
        Library::alone(generic("c", &["a"], seq))
    };
    fine(&body(relation("a"), number("u1")));
    let measured = vec![Step::Relation, Step::Measured(0)];
    assert_eq!(
        found(&body(relation("a.b"), number("u1"))),
        [(0, measured, Wrong::NotFollowed)]
    );
    assert_eq!(
        found(&body(relation("a"), param("a"))),
        [(0, vec![Step::Relation], Wrong::NotWhole)]
    );
}

/// A type is read by a field of the composite it is given to: `_parent` in
/// it is not the type that gives it.
#[test]
fn the_parent_of_a_type_given_is_not_who_gives_it() {
    let of = expr("_parent.data");
    let region = Region {
        first: of.clone(),
        last: of,
    };
    let field = Attr {
        relation: Some(Relation::is(Quantity::Len(region))),
        ..named("n", number("u1"))
    };
    let mut library = list_beside(user("inner"), ty("inner", vec![field]));
    library.roots[0]
        .seq
        .insert(0, sized(named("data", What::Bytes)));
    let steps = vec![Step::Relation, Step::Measured(0)];
    let expected = [
        (0, vec![Step::Given(0)], Wrong::Takes(Taken::Parent)),
        (1, steps, Wrong::NotFollowed),
    ];
    assert_eq!(found(&library), expected);
}

/// A checksum over what holds it is seen through a composite.
#[test]
fn a_type_given_stands_where_the_composite_does() {
    let of = |region: &str| {
        let checksum = Relation::is(Quantity::Checksum {
            algorithm: Algorithm::Crc32,
            region: Region {
                first: expr(region),
                last: expr(region),
            },
        });
        let sum = Attr {
            relation: Some(checksum),
            ..named("sum", number("u4le"))
        };
        let mut library = list_beside(user("inner"), ty("inner", vec![sum]));
        library.roots[0].seq[0].id = Some("all".into());
        library.roots[0].seq.push(sized(named("data", What::Bytes)));
        library
    };
    fine(&of("_root.data"));
    let steps = vec![Step::Relation, Step::Measured(0)];
    assert_eq!(found(&of("_root.all")), [(1, steps, Wrong::HoldsItself)]);
}

#[test]
fn types_given_too_deep_are_a_fault_and_not_a_crash() {
    let of = |depth, last| {
        let library = holding(vec![attr(given_deep(depth, last))]);
        let tree = Tree::new(&library);
        on_a_stack_of(256 << 10, || faults(&tree))
    };
    let too_deep = |last| {
        let found = of(MAX_TYPE_ARG_DEPTH, last);
        found.iter().any(|one| one.wrong == Wrong::TooDeep)
    };
    assert!(!too_deep(number("u1")));
    assert!(!too_deep(given(Hash::of(b"b"), vec![])));
    for depth in [MAX_TYPE_ARG_DEPTH + 1, 2_000] {
        let found = of(depth, number("u1"));
        assert_eq!((found.len(), &found[0].wrong), (1, &Wrong::TooDeep));
        assert_eq!(found[0].inside.len(), MAX_TYPE_ARG_DEPTH);
    }
    // An expression in what is given is looked at like any other.
    let past = (0..100_000).fold(Expr::Int(1), |sum, _| {
        Expr::Binary(BinOp::Add, Box::new(sum), Box::new(Expr::Int(1)))
    });
    let what = What::User {
        path: vec!["a".into()],
        args: vec![past],
    };
    let library = holding(vec![attr(given(Hash::of(b"a"), vec![what]))]);
    let faults = faults(&Tree::new(&library));
    assert_eq!((faults.len(), &faults[0].wrong), (1, &Wrong::TooDeep));
    assert_eq!(faults[0].inside, [Step::Given(0)]);
    // Dropping such a tree is not what is tested.
    std::mem::forget(library);
}

// The lowering.

#[test]
fn the_lowering_reads_a_composite_and_refuses_by_name_what_it_cannot() {
    let refused = |library: &Library| -> Vec<String> {
        let all = lower(library).expect_err("refused");
        all.iter().map(|one| one.to_string()).collect()
    };
    // Read as it stands, a composite is given nothing.
    let body = Library::alone(generic("c", &["a"], vec![attr(param("a"))]));
    assert_eq!(
        refused(&body),
        ["c/_unnamed0: composite/type parameter that nothing gives"]
    );
    assert!(lower(&list_of(number("u1"))).is_ok());
    assert_eq!(
        refused(&holding(vec![attr(given_deep(2_000, number("u1")))])),
        ["t/_unnamed0: composite/not found"]
    );
    // Nor is its size known.
    let mut sizes = generic("c", &["a"], vec![attr(user("inner"))]);
    sizes.types = vec![ty("inner", vec![attr(param("a"))])];
    sizes.instances = vec![Instance {
        id: "size".into(),
        body: InstanceBody::Value {
            value: expr("sizeof<inner>"),
            enum_name: None,
            cond: None,
            evidence: None,
        },
    }];
    refused(&Library::alone(sizes));
}
