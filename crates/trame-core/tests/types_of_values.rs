//! What each value of a library is, and what is told of one that is used as
//! something else: on structures that are built here, with no description to
//! read.

use trame_core::expr::{Expr, UnOp, parse};
use trame_core::model::{
    Attr, Endian, Enum, Extent, Instance, InstanceBody, Library, Number, Param, Process, Repeat,
    Size, Switch, Text, Type, Valid, ValueType, What, known,
};
use trame_core::prim::{self, Order, Prim};
use trame_core::typing::{Kind, MAX_LEVELS, Scope, Typing, faults, is_name};

fn path(name: &str) -> Vec<String> {
    name.split("::").map(str::to_string).collect()
}

fn expr(text: &str) -> Expr {
    parse(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

/// What is read, by a word for it: a number by its name, `u4` one with no
/// byte order, `b1` bits, `str` and `strz`, `bytes`, or a type with what it
/// is given.
fn what(name: &str) -> What {
    let number = |kind, bytes| What::Number(Number::Default { kind, bytes });
    match name {
        "u4" => number(prim::Kind::Unsigned, 4),
        "f4" => number(prim::Kind::Float, 4),
        "b1" | "b3" => What::Bits {
            width: name[1..].parse().unwrap(),
            order: None,
        },
        "str" | "strz" => What::Str {
            encoding: Some("ASCII".into()),
            zero_ended: name == "strz",
        },
        "bytes" => What::Bytes,
        _ => match (Prim::from_name(name), name.split_once('(')) {
            (Some(prim), _) => What::Number(Number::Exact(prim)),
            (None, None) => What::User {
                path: path(name),
                args: Vec::new(),
            },
            (None, Some((name, args))) => {
                let Expr::Array(args) = expr(&format!("[{}]", args.trim_end_matches(')'))) else {
                    panic!("{args}");
                };
                What::User {
                    path: path(name),
                    args,
                }
            }
        },
    }
}

fn field(id: &str, name: &str) -> Attr {
    Attr {
        id: Some(id.into()),
        ..Attr::new(what(name))
    }
}

fn sized(id: &str, name: &str, size: &str) -> Attr {
    Attr {
        extent: Some(Extent::Sized {
            size: Size::Bytes(expr(size)),
            terminator: None,
            pad_right: None,
        }),
        ..field(id, name)
    }
}

fn many(id: &str, name: &str, count: &str) -> Attr {
    Attr {
        repeat: Some(Repeat::Times(expr(count))),
        ..field(id, name)
    }
}

fn value(id: &str, value: &str) -> Instance {
    Instance {
        id: id.into(),
        body: InstanceBody::Value {
            value: expr(value),
            enum_name: None,
            cond: None,
            evidence: None,
        },
    }
}

fn read(attr: Attr) -> Instance {
    Instance {
        id: attr.id.clone().unwrap(),
        body: InstanceBody::Read {
            pos: None,
            io: None,
            attr: Box::new(Attr { id: None, ..attr }),
        },
    }
}

fn param(id: &str, ty: ValueType) -> Param {
    Param {
        id: id.into(),
        ty: Some(ty),
        enum_name: None,
    }
}

fn names(id: &str, values: &[(i128, &str)]) -> Enum {
    let named = values
        .iter()
        .map(|(value, name)| (*value, name.to_string()));
    Enum {
        id: id.into(),
        values: named.collect(),
    }
}

fn ty(id: &str, seq: Vec<Attr>) -> Type {
    Type {
        id: id.into(),
        seq,
        ..Type::default()
    }
}

/// All that is told of a library, warnings too.
fn told(library: &Library) -> Vec<String> {
    faults(library).iter().map(|one| one.to_string()).collect()
}

/// All that is told of one description.
fn alone(root: Type) -> Vec<String> {
    told(&Library::alone(root))
}

/// The same, without what is only unusual.
fn wrong(library: &Library) -> Vec<String> {
    let faults = faults(library).into_iter();
    let wrong = faults.filter(|one| !one.is_warning());
    wrong.map(|one| one.to_string()).collect()
}

/// A description with a value of each kind.
fn all_kinds() -> Library {
    let mut on_animal = field("animal", "u1");
    on_animal.enum_name = Some(path("animals"));
    let mut other = field("plant", "u1");
    other.enum_name = Some(path("part::plants"));
    let part = Type {
        instances: vec![value("twice", "side * 2"), value("up", "_parent.n")],
        enums: vec![names("plants", &[(1, "oak")])],
        ..ty(
            "part",
            vec![field("side", "u1"), sized("tail", "bytes", "side")],
        )
    };
    let fixed = ty(
        "fixed",
        vec![
            field("a", "u4"),
            many("b", "u1", "3"),
            sized("c", "bytes", "2 + 1"),
        ],
    );
    Library::alone(Type {
        endian: Some(Endian::Fixed(Order::Little)),
        params: vec![
            param("stream", ValueType::Io),
            param("any", ValueType::Any),
            param("node", ValueType::Struct),
            param(
                "floats",
                ValueType::Array(ValueType::Number(Number::Exact(Prim::F32Le)).into()),
            ),
        ],
        instances: vec![
            value("sum", "n + 1"),
            value("half", "n / 2.0"),
            value("same", "again"),
            value("again", "same"),
            read(field("far", "part")),
        ],
        types: vec![part, fixed, ty("alone", vec![field("x", "u1")])],
        enums: vec![names("animals", &[(1, "cat"), (2, "dog")])],
        ..ty(
            "all",
            vec![
                field("n", "u1"),
                field("wide", "u4"),
                field("f", "f4"),
                field("flag", "b1"),
                field("bits", "b3"),
                sized("s", "str", "n"),
                sized("b", "bytes", "n"),
                sized("four", "bytes", "4"),
                on_animal,
                other,
                field("part", "part"),
                field("fixed", "fixed"),
                many("ns", "u1", "n"),
                many("three", "u1", "3"),
                many("parts", "part", "n"),
                many("words", "strz", "n"),
            ],
        )
    })
}

/// What an expression of the first type is, or what is wrong with it.
fn kind(library: &Library, text: &str) -> String {
    let typing = Typing::of(library);
    match typing.kind(&Scope::of(typing.tree().roots()[0]), &expr(text)) {
        Ok(kind) => typing.said(&kind),
        Err(wrong) => wrong.to_string(),
    }
}

/// That expressions of the first type are what is said of them.
fn each(cases: &[(&str, &str)]) {
    let library = all_kinds();
    assert_eq!(wrong(&library), Vec::<String>::new());
    let wrong = cases.iter().filter_map(|(text, expected)| {
        let found = kind(&library, text);
        (found != *expected).then(|| format!("{text}: {found}"))
    });
    let wrong: Vec<String> = wrong.collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_name_is_what_its_field_parameter_or_instance_is() {
    each(&[
        ("n", "a whole number"),
        ("wide", "a whole number"),
        ("f", "a float"),
        ("flag", "a boolean"),
        ("bits", "a whole number"),
        ("s", "a string"),
        ("b", "bytes"),
        ("animal", "a value of the enum `animals`"),
        ("plant", "a value of the enum `plants`"),
        ("part", "a structure of the type `all::part`"),
        ("far", "a structure of the type `all::part`"),
        ("ns", "a list of whole numbers"),
        ("parts", "a list of the type `all::part`"),
        ("words", "a list of strings"),
        ("stream", "a stream"),
        ("any", "a value of any kind"),
        ("node", "a structure of no known type"),
        ("floats", "a list of floats"),
        ("sum", "a whole number"),
        ("half", "a float"),
        // Each is the other: no expression says what they are.
        ("same", "a value that is not known"),
        ("part.side", "a whole number"),
        ("part.twice", "a whole number"),
        ("parts[0].tail", "bytes"),
        ("_root", "a structure of the type `all`"),
        ("_root.n", "a whole number"),
        ("part._root.f", "a float"),
        ("part._parent", "a structure of the type `all`"),
        ("part._parent.f", "a float"),
        ("part._io", "a stream"),
        ("part.up", "a whole number"),
        // The first type has a parent when another description reads it.
        ("_parent", "a structure of no known type"),
        ("_parent._parent._io", "a stream"),
        ("_io", "a stream"),
        ("_index", "a whole number"),
    ]);
    each(&[
        (
            "nowhere",
            "`nowhere` is no field, parameter or instance of the type `all`",
        ),
        (
            "part.n",
            "`n` is no field, parameter or instance of the type `all::part`",
        ),
        (
            "side",
            "`side` is no field, parameter or instance of the type `all`",
        ),
        (
            "part._index",
            "`_index` is not a name: a small letter, then small letters, digits and `_`",
        ),
        (
            "BAD",
            "`BAD` is not a name: a small letter, then small letters, digits and `_`",
        ),
        ("_", "`_` stands for nothing here"),
        ("_on", "`_on` stands for nothing here"),
        ("node.n", "there is no `n` of a structure of no known type"),
        (
            "node._root",
            "there is no `_root` of a structure of no known type",
        ),
        ("any.n", "there is no `n` of a value of any kind"),
    ]);
}

#[test]
fn an_operator_gives_a_kind_or_says_what_it_takes() {
    each(&[
        ("1", "a whole number"),
        ("1.5", "a float"),
        ("\"a\"", "a string"),
        ("true", "a boolean"),
        ("animals::cat", "a value of the enum `animals`"),
        ("part::plants::oak", "a value of the enum `plants`"),
        ("-n", "a whole number"),
        ("-f", "a float"),
        ("~n", "a whole number"),
        ("not flag", "a boolean"),
        ("n + 1", "a whole number"),
        ("n * f", "a float"),
        ("f % 2", "a float"),
        ("s + \"!\"", "a string"),
        ("n << 2 | bits", "a whole number"),
        ("n == 1 and flag", "a boolean"),
        ("n < f", "a boolean"),
        ("s < \"b\"", "a boolean"),
        ("animal == animals::cat", "a boolean"),
        ("b == [1, 2]", "a boolean"),
        ("ns == ns", "a boolean"),
        ("ns == b", "a boolean"),
        ("floats == ns", "a boolean"),
        ("f\"{n} {s}\"", "a string"),
        ("flag ? 1 : 2", "a whole number"),
        ("flag ? 1 : 2.5", "a float"),
        ("flag ? part : node", "a structure of no known type"),
        ("flag ? parts : [far]", "a list of the type `all::part`"),
        ("flag ? b : [1, 2]", "bytes"),
        ("flag ? same : s", "a value that is not known"),
        ("[1, 2]", "a list of whole numbers"),
        ("[1, 2.5]", "a list of floats"),
        ("[s]", "a list of strings"),
        ("[flag]", "a list of booleans"),
        ("[animal]", "a list of values of the enum `animals`"),
        ("[b, [1]]", "a list"),
        ("ns[0]", "a whole number"),
        ("b[n]", "a whole number"),
        ("words[0]", "a string"),
        ("_io[0]", "a stream"),
        ("_io[\"key\"]", "a stream"),
    ]);
    each(&[
        ("-s", "`-` takes a number, and is given a string"),
        ("~f", "`~` takes a whole number, and is given a float"),
        (
            "not n",
            "`not` takes a boolean, and is given a whole number",
        ),
        (
            "n and flag",
            "`and` takes booleans, and is given a whole number",
        ),
        ("flag or s", "`or` takes booleans, and is given a string"),
        ("n - s", "`-` takes numbers, and is given a string"),
        ("b * 2", "`*` takes numbers, and is given bytes"),
        (
            "flag + 1",
            "`+` takes two numbers or two strings, and is given a boolean",
        ),
        (
            "s + n",
            "`+` takes two numbers or two strings, and is given a string and a whole number",
        ),
        ("f & 1", "`&` takes whole numbers, and is given a float"),
        ("n << f", "`<<` takes whole numbers, and is given a float"),
        ("n == s", "a whole number is not compared with a string"),
        ("flag == 1", "a boolean is not compared with a whole number"),
        ("part == part", PARTS),
        (
            "words == ns",
            "a list of strings is not compared with a list of whole numbers",
        ),
        ("words == b", "a list of strings is not compared with bytes"),
        (
            "animal == 1",
            "a value of the enum `animals` is not compared with a whole number",
        ),
        (
            "animal == part::plants::oak",
            "a value of the enum `animals` is not compared with a value of the enum `plants`",
        ),
        (
            "animal < animals::dog",
            "two values of the enum `animals` are equal or not, and in no order",
        ),
        (
            "animals::cow",
            "no value of the enum `animals` has the name `cow`",
        ),
        ("plants::oak", "no enum has the name `plants`"),
        (
            "n ? 1 : 2",
            "`?` takes a boolean, and is given a whole number",
        ),
        (
            "flag ? 1 : s",
            "a whole number or a string: a value is of one kind",
        ),
        (
            "[1, s]",
            "a whole number or a string: a value is of one kind",
        ),
        (
            "n[0]",
            "`[]` takes a list or bytes, and is given a whole number",
        ),
        (
            "ns[s]",
            "`[]` takes the number of an element, and is given a string",
        ),
        (
            "f\"{b}\"",
            "`f\"\"` takes strings and whole numbers, and is given bytes",
        ),
    ]);
}

const PARTS: &str = "a structure of the type `all::part` is not compared with \
                     a structure of the type `all::part`";

#[test]
fn each_kind_has_its_methods_and_each_method_takes_what_it_takes() {
    each(&[
        ("s.length", "a whole number"),
        ("s.reverse", "a string"),
        ("s.to_i", "a whole number"),
        ("s.to_i(16)", "a whole number"),
        ("s.substring(0, n)", "a string"),
        ("s.to_b(\"UTF-8\")", "bytes"),
        ("b.to_s(\"UTF-8\")", "a string"),
        ("[65, n].to_s(\"ASCII\")", "a string"),
        ("b.length", "a whole number"),
        ("b.size", "a whole number"),
        ("b.first", "a whole number"),
        ("b.last", "a whole number"),
        ("b.min", "a whole number"),
        ("b.max", "a whole number"),
        ("b.index_of(10)", "a whole number"),
        ("parts.first", "a structure of the type `all::part`"),
        ("words.last", "a string"),
        ("floats.min", "a float"),
        ("ns.max", "a whole number"),
        ("words.size", "a whole number"),
        ("words.length", "a whole number"),
        ("n.to_s", "a string"),
        ("f.to_i", "a whole number"),
        ("flag.to_i", "a whole number"),
        ("animal.to_i", "a whole number"),
        ("_io.size", "a whole number"),
        ("_io.pos", "a whole number"),
        ("_io.eof", "a boolean"),
        // Nothing is wrong with what is asked of what is not known.
        ("same.whatever(1, s)", "a value that is not known"),
    ]);
    each(&[
        ("n.to_i", "there is no `to_i` of a whole number"),
        ("n.length", "there is no `length` of a whole number"),
        ("s.size", "there is no `size` of a string"),
        ("b.reverse", "there is no `reverse` of bytes"),
        ("b._io", "there is no `_io` of bytes"),
        ("words.to_s", "there is no `to_s` of a list of strings"),
        ("_io.length", "there is no `length` of a stream"),
        (
            "s.to_i(s)",
            "`to_i` of a string takes a whole number or nothing, and is given a string",
        ),
        (
            "s.substring(1)",
            "`substring` of a string takes two whole numbers, and is given a whole number",
        ),
        (
            "s.substring(1, s)",
            "`substring` of a string takes two whole numbers, and is given a whole number, a string",
        ),
        (
            "s.length(1)",
            "`length` of a string takes nothing, and is given a whole number",
        ),
        (
            "b.to_s",
            "`to_s` of bytes takes a string, and is given nothing",
        ),
        (
            "b.to_s(1)",
            "`to_s` of bytes takes a string, and is given a whole number",
        ),
        (
            "b.to_s(s)",
            "`to_s` takes the name of an encoding as it is written, not worked out",
        ),
        (
            "s.to_b(s)",
            "`to_b` takes the name of an encoding as it is written, not worked out",
        ),
        (
            "b.index_of(s)",
            "`index_of` of bytes takes a whole number, and is given a string",
        ),
        // What is wrong in an argument is told before what takes it.
        (
            "s.length(nowhere)",
            "`nowhere` is no field, parameter or instance of the type `all`",
        ),
    ]);
}

#[test]
fn a_cast_is_what_it_names_and_a_size_is_known_or_is_not() {
    each(&[
        ("any.as<u2>", "a whole number"),
        ("any.as<b12>", "a whole number"),
        ("any.as<b1>", "a boolean"),
        ("any.as<f8be>", "a float"),
        ("any.as<strz>", "a string"),
        ("any.as<bytes>", "bytes"),
        ("any.as<io>", "a stream"),
        ("node.as<part>", "a structure of the type `all::part`"),
        ("node.as<all::part>.side", "a whole number"),
        ("any.as<part[]>", "a list of the type `all::part`"),
        ("any.as<u1[]>[0]", "a whole number"),
        ("any.as<nothing>", "no type has the name `nothing`"),
        (
            "any.as<Part>",
            "`Part` is not a name: a small letter, then small letters, digits and `_`",
        ),
        // The type is looked for first.
        ("nowhere.as<nothing>", "no type has the name `nothing`"),
        (
            "nowhere.as<u1>",
            "`nowhere` is no field, parameter or instance of the type `all`",
        ),
    ]);
    each(&[
        ("sizeof<u4>", "a whole number"),
        ("sizeof<fixed>", "a whole number"),
        ("bitsizeof<b3>", "a whole number"),
        ("fixed._sizeof", "a whole number"),
        ("fixed.b._sizeof", "a whole number"),
        ("four._sizeof", "a whole number"),
        ("three._sizeof", "a whole number"),
        ("ns[0]._sizeof", "a whole number"),
        ("wide._sizeof", "a whole number"),
        ("part.side._sizeof", "a whole number"),
        ("sizeof<part>", unsized_part()),
        ("part._sizeof", unsized_part()),
        (
            "_sizeof",
            "no size is known for the type `all` before a file is read",
        ),
        (
            "b._sizeof",
            "no size is known for bytes before a file is read",
        ),
        (
            "ns._sizeof",
            "no size is known for a list of whole numbers before a file is read",
        ),
        (
            "s._sizeof",
            "no size is known for a string before a file is read",
        ),
        (
            "sizeof<str>",
            "no size is known for a string before a file is read",
        ),
        (
            "(n + 1)._sizeof",
            "no size is known for a whole number before a file is read",
        ),
    ]);
}

fn unsized_part() -> &'static str {
    "no size is known for a structure of the type `all::part` before a file is read"
}

#[test]
fn a_type_is_as_long_as_what_it_holds_whatever_reads_it() {
    // `a` holds `b`, which holds itself: neither has a size, and looking for
    // it ends.
    let mut again = field("again", "b");
    again.cond = Some(expr("true"));
    let root = Type {
        types: vec![
            ty("a", vec![field("b", "b")]),
            ty("b", vec![field("x", "u1"), again]),
            ty("c", vec![field("x", "u1"), field("d", "d")]),
            ty("d", vec![field("x", "u1")]),
        ],
        ..ty("root", vec![field("a", "a"), field("c", "c")])
    };
    let library = Library::alone(root);
    let none = "no size is known for a structure of the type `root::a` before a file is read";
    assert_eq!(kind(&library, "a._sizeof"), none);
    assert_eq!(kind(&library, "c._sizeof"), "a whole number");
}

#[test]
fn a_parent_is_the_type_that_reads_or_what_the_field_says() {
    let asks = |name: &str| Type {
        instances: vec![value("asked", "_parent.n")],
        ..ty(name, vec![field("x", "u1")])
    };
    let with = |by: Vec<Type>, seq: Vec<Attr>| {
        let mut types = vec![asks("read")];
        types.extend(by);
        alone(Type {
            types,
            ..ty("root", seq)
        })
    };
    let n = || field("n", "u1");
    let none: Vec<String> = Vec::new();
    let unknown =
        ["/types/read/instances/asked/value: there is no `n` of a structure of no known type"];

    assert_eq!(with(vec![], vec![n(), field("a", "read")]), none);
    // The same type may read it twice, and an instance reads as a field.
    assert_eq!(
        with(
            vec![],
            vec![n(), field("a", "read"), many("b", "read", "2")]
        ),
        none
    );
    // Nothing reads it, or two types do: its parent is of no known type.
    assert_eq!(with(vec![], vec![n()]), unknown);
    let other = || ty("other", vec![n(), field("a", "read")]);
    assert_eq!(with(vec![other()], vec![n(), field("a", "read")]), unknown);
    assert_eq!(with(vec![other()], vec![n()]), none);
    // A description does not know which others read it.
    let far = Library {
        roots: vec![
            Type {
                imports: vec!["far".into()],
                ..ty("root", vec![n(), field("a", "far::read")])
            },
            Type {
                types: vec![asks("read")],
                ..ty("far", vec![])
            },
        ],
        imports: vec![vec![1], Vec::new()],
    };
    assert_eq!(told(&far), unknown);
    // The type that reads it has no such name.
    let missing = ["/types/read/instances/asked/value: \
                    `n` is no field, parameter or instance of the type `root`"];
    assert_eq!(with(vec![], vec![field("a", "read")]), missing);
    // Inside a switch it is read all the same.
    let mut on = field("a", "read");
    on.what = What::Switch(Switch {
        on: expr("n"),
        cases: vec![(Some(expr("1")), what("read")), (None, what("bytes"))],
    });
    assert_eq!(with(vec![], vec![n(), on]), none);

    // What the field says its parent is, or that it has none.
    let given = |parent: &str| {
        let mut given = field("a", "read");
        given.parent = Some(expr(parent));
        ty("other", vec![field("sub", "sub"), given])
    };
    let sub = || ty("sub", vec![n()]);
    assert_eq!(
        with(vec![given("sub"), sub()], vec![field("o", "other")]),
        none
    );
    assert_eq!(
        with(
            vec![given("_parent"), sub()],
            vec![n(), field("o", "other")]
        ),
        none
    );
    assert_eq!(
        with(vec![given("false"), sub()], vec![field("o", "other")]),
        unknown
    );
    let told = with(vec![given("sub.n"), sub()], vec![field("o", "other")]);
    // What is wrong with it is told there, and nothing more in the type.
    let wanted = "a structure, or `false` is wanted, and this is a whole number";
    assert_eq!(told[0], unknown[0]);
    assert_eq!(told[1..], [format!("/types/other/seq/1/parent: {wanted}")]);
}

#[test]
fn what_each_key_wants_is_told_where_the_key_is() {
    let mut keys = sized("keys", "bytes", "s");
    keys.cond = Some(expr("1"));
    keys.repeat = Some(Repeat::Times(expr("f")));
    keys.process = Some(Process::Rol(expr("s")));
    let mut until = field("until", "u1");
    until.repeat = Some(Repeat::Until(expr("_ + 1")));
    let mut valid = field("valid", "u1");
    valid.valid = Some(Valid {
        eq: Some(expr("s")),
        min: Some(expr("true")),
        max: Some(expr("1.5")),
        any_of: vec![expr("1"), expr("s"), expr("_")],
        expr: Some(expr("_")),
        in_enum: true,
    });
    let mut all = field("all", "u1");
    all.repeat = Some(Repeat::ToEnd);
    all.valid = Some(Valid {
        eq: Some(expr("_ + _index")),
        ..Valid::default()
    });
    let mut xor = sized("by", "bytes", "1");
    xor.process = Some(Process::Xor(expr("s")));
    let mut far = read(field("far", "u1"));
    far.body = match far.body {
        InstanceBody::Read { attr, .. } => InstanceBody::Read {
            pos: Some(expr("s")),
            io: Some(expr("n")),
            attr,
        },
        value => value,
    };
    let mut worked = value("worked", "n");
    if let InstanceBody::Value { cond, .. } = &mut worked.body {
        *cond = Some(expr("n"));
    }
    let root = Type {
        instances: vec![far, worked],
        ..ty(
            "root",
            vec![
                field("n", "u1"),
                field("f", "f4le"),
                sized("s", "str", "n"),
                keys,
                until,
                valid,
                all,
                xor,
            ],
        )
    };
    let string = "is wanted, and this is a string";
    let whole = "is wanted, and this is a whole number";
    assert_eq!(
        wrong(&Library::alone(root)),
        [
            format!("/seq/3/size: a whole number {string}"),
            format!("/seq/3/process: a whole number {string}"),
            "/seq/3/repeat-expr: a whole number is wanted, and this is a float".to_string(),
            format!("/seq/3/if: a boolean {whole}"),
            format!("/seq/4/repeat-until: a boolean {whole}"),
            "/seq/5/valid/eq: a whole number is not compared with a string".into(),
            "/seq/5/valid/min: a whole number is not compared with a boolean".into(),
            "/seq/5/valid/any-of/1: a whole number is not compared with a string".into(),
            format!("/seq/5/valid/expr: a boolean {whole}"),
            "/seq/5/valid/in-enum: the field has no enum for its value to be in".into(),
            format!("/seq/7/process: a whole number or bytes {string}"),
            format!("/instances/far/pos: a whole number {string}"),
            format!("/instances/far/io: a stream {whole}"),
            format!("/instances/worked/if: a boolean {whole}"),
        ]
    );
}

#[test]
fn a_type_is_given_what_its_parameters_take() {
    let takes = Type {
        params: vec![
            param("n", ValueType::Number(Number::Exact(Prim::U8))),
            param(
                "list",
                ValueType::Array(ValueType::Number(Number::Exact(Prim::U8)).into()),
            ),
            param("raw", ValueType::Bytes),
            param("node", ValueType::User(path("other"))),
        ],
        ..ty("takes", vec![])
    };
    let float = || ValueType::Number(Number::Exact(Prim::F64Le));
    let floats = Type {
        params: vec![
            param("f", float()),
            param("list", ValueType::Array(float().into())),
        ],
        ..ty("floats", vec![])
    };
    let of = |given: &str| {
        alone(Type {
            types: vec![takes.clone(), floats.clone(), ty("other", vec![])],
            ..ty(
                "root",
                vec![field("n", "u1"), field("o", "other"), field("a", given)],
            )
        })
    };
    let none: Vec<String> = Vec::new();
    let at = |said: &str| vec![format!("/seq/2/type: {said}")];
    assert_eq!(of("takes(n, [1, 2], [1, 2], o)"), none);
    assert_eq!(of("takes(n, [n, 300], \"a\".to_b(\"ASCII\"), o)"), none);
    assert_eq!(
        of("takes(n, [1], [1])"),
        at("the type has 4 parameters, and is given 3")
    );
    assert_eq!(
        of("takes(1.5, [1], [1], o)"),
        at("the parameter `n` takes a whole number, and is given a float")
    );
    assert_eq!(
        of("takes(n, [1], [300], o)"),
        at("the parameter `raw` takes bytes, and is given a list of whole numbers")
    );
    // Each that does not fit is told.
    let list = "the parameter `list` takes a list of whole numbers, and is given a whole number";
    let node = "the parameter `node` takes a structure of the type `root::other`, \
                and is given a structure of the type `root`";
    assert_eq!(of("takes(n, n, [1], _root)"), [at(list), at(node)].concat());
    // A whole number is given for a float: the lowering makes one of it,
    // though Kaitai's compiler refuses it. It makes none of a list.
    assert_eq!(of("floats(n, [1.5])"), none);
    assert_eq!(
        of("floats(1.5, [n, 1])"),
        at("the parameter `list` takes a list of floats, and is given a list of whole numbers")
    );
}

#[test]
fn a_switch_compares_its_cases_and_names_what_it_looks_at() {
    let on = |on: &str, cases: Vec<(&str, &str)>| {
        let cases = cases.into_iter().map(|(key, case)| {
            let key = (key != "_").then(|| expr(key));
            (key, what(case))
        });
        let mut switch = sized("a", "bytes", "1");
        switch.what = What::Switch(Switch {
            on: expr(on),
            cases: cases.collect(),
        });
        let takes = Type {
            params: vec![param("n", ValueType::Number(Number::Exact(Prim::U8)))],
            ..ty("takes", vec![])
        };
        alone(Type {
            types: vec![takes],
            ..ty(
                "root",
                vec![field("n", "u1"), sized("s", "str", "1"), switch],
            )
        })
    };
    let none: Vec<String> = Vec::new();
    assert_eq!(
        on(
            "n",
            vec![("1", "u1"), ("n + 1", "takes(_on)"), ("_", "bytes")]
        ),
        none
    );
    assert_eq!(
        on(
            "s",
            vec![("\"a\"", "takes(_on)"), ("2", "u4"), ("_", "nothing")]
        ),
        [
            "/seq/2/type/cases/\"a\": the parameter `n` takes a whole number, and is given a string",
            "/seq/2/type/cases/2: a string is not compared with a whole number",
            "/seq/2/type/cases/2: nothing says the byte order of this number",
            "/seq/2/type/cases/_: no type has the name `nothing`",
        ]
    );
    // What it looks at is wrong: the cases are not compared with it.
    assert_eq!(
        on("m", vec![("1", "u1"), ("\"a\"", "u1")]),
        ["/seq/2/type/switch-on: `m` is no field, parameter or instance of the type `root`"]
    );
}

#[test]
fn a_byte_order_and_an_encoding_are_said_or_missing() {
    let string = || What::Str {
        encoding: None,
        zero_ended: true,
    };
    let root = |meta: Type| {
        let inner = ty("inner", vec![field("a", "u4"), Attr::new(string())]);
        alone(Type {
            types: vec![inner],
            ..Type {
                id: "root".into(),
                ..meta
            }
        })
    };
    assert_eq!(
        root(Type::default()),
        [
            "/types/inner/seq/0/type: nothing says the byte order of this number",
            "/types/inner/seq/1: nothing says the encoding of this string",
        ]
    );
    // One around says both, and an order may depend on a value.
    let order = Switch {
        on: expr("n"),
        cases: vec![(Some(expr("1")), Order::Little), (None, Order::Big)],
    };
    let meta = Type {
        endian: Some(Endian::Switch(order.clone())),
        encoding: Some("UTF-8".into()),
        seq: vec![field("n", "u1")],
        ..Type::default()
    };
    assert_eq!(root(meta.clone()), Vec::<String>::new());
    let wrong = Type {
        endian: Some(Endian::Switch(Switch {
            on: expr("m"),
            ..order
        })),
        encoding: Some("nothing-8".into()),
        ..meta
    };
    assert_eq!(
        root(wrong),
        [
            "/meta/encoding: warning: no encoding is known by the name `nothing-8`",
            "/meta/endian/switch-on: `m` is no field, parameter or instance of the type `root`",
        ]
    );
}

#[test]
fn names_are_given_once_and_written_as_a_description_can_or_not() {
    for name in ["a", "a1_", "len_of_2"] {
        assert!(is_name(name), "{name}");
    }
    for name in ["", "A", "aB", "_a", "1a", "a b", "a-b", "é"] {
        assert!(!is_name(name), "{name}");
    }
    let root = Type {
        params: vec![param("a", ValueType::Bool)],
        instances: vec![value("a", "1"), value("c", "1")],
        types: vec![Type {
            seq: vec![field("b", "u1"), field("b", "u1")],
            ..ty("inner", vec![])
        }],
        enums: vec![names("e", &[(1, "x"), (5, "y"), (7, "x"), (8, "no")])],
        ..ty("root", vec![field("a", "u1"), field("b", "u1")])
    };
    assert_eq!(
        alone(root),
        [
            "/seq/0/id: `a` is already the name of /params/0/id",
            "/instances/a: `a` is already the name of /params/0/id",
            "/enums/e/7: `x` is already the name of /enums/e/1",
            "/types/inner/seq/1/id: `b` is already the name of /types/inner/seq/0/id",
        ]
    );
    // What trame makes for itself has names that no description writes, so
    // that they are the names of nothing else.
    let mut first = value("Its Size", "0");
    let size = Expr::Member(Expr::Name("the first".into()).into(), "The Size".into());
    if let InstanceBody::Value { value, .. } = &mut first.body {
        *value = size;
    }
    let made = Type {
        instances: vec![first],
        types: vec![ty("Inner", vec![field("The Size", "u1")])],
        ..ty(", asked", vec![field("the first", "Inner")])
    };
    assert_eq!(alone(made), Vec::<String>::new());
}

#[test]
fn the_structures_of_the_model_are_as_they_are_to_be() {
    for (name, library) in known::all() {
        assert_eq!(wrong(&library), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn an_enum_is_there_and_names_whole_numbers() {
    let mut fields = Vec::new();
    for (id, name, on) in [
        ("a", "u1", "one"),
        ("b", "b1", "one"),
        ("c", "b3", "inner::two"),
        ("d", "u1", "two"),
        ("e", "bytes", "one"),
        ("f", "f4le", "one"),
        ("g", "inner", "one"),
    ] {
        let mut one = field(id, name);
        one.enum_name = Some(path(on));
        fields.push(one);
    }
    let mut worked = value("worked", "\"a\"");
    if let InstanceBody::Value { enum_name, .. } = &mut worked.body {
        *enum_name = Some(path("one"));
    }
    let given = Param {
        enum_name: Some(path("one")),
        ..param("given", ValueType::Str)
    };
    let root = Type {
        params: vec![given],
        instances: vec![worked],
        enums: vec![names("one", &[(1, "x")])],
        types: vec![Type {
            enums: vec![names("two", &[(1, "x")])],
            ..ty("inner", vec![])
        }],
        ..ty("root", fields)
    };
    let is =
        |at: &str, is: &str| format!("{at}/enum: an enum names whole numbers, and this is {is}");
    assert_eq!(
        alone(root),
        [
            is("/params/0", "a string"),
            "/seq/3/enum: no enum has the name `two`".into(),
            is("/seq/4", "bytes"),
            is("/seq/5", "a float"),
            is("/seq/6", "a structure of the type `root::inner`"),
            is("/instances/worked", "a string"),
        ]
    );
}

#[test]
fn what_comes_from_a_description_that_is_not_there_is_no_fault() {
    let root = |imports: Vec<String>| Type {
        imports,
        instances: vec![
            value("a", "far.anything.at_all + 1"),
            value("b", "far::kinds::x.to_i"),
            value("c", "nowhere"),
        ],
        ..ty("root", vec![field("far", "far")])
    };
    let nowhere =
        "/instances/c/value: `nowhere` is no field, parameter or instance of the type `root`";
    // It imports one that the library lacks.
    assert_eq!(alone(root(vec!["far".into()])), [nowhere]);
    let told_alone = alone(root(Vec::new()));
    let missing = [
        "/seq/0/type: no type has the name `far`",
        "/instances/b/value: no enum has the name `far::kinds`",
        nowhere,
    ];
    assert_eq!(told_alone, missing);

    // It is there: what is asked of it is looked at, in either file.
    let far = Type {
        enums: vec![names("kinds", &[(1, "x")])],
        ..ty("far", vec![field("wrong", "nothing")])
    };
    let library = Library {
        roots: vec![root(vec!["far".into()]), far],
        imports: vec![vec![1], Vec::new()],
    };
    let anything =
        "/instances/a/value: `anything` is no field, parameter or instance of the type `far`";
    let found = faults(&library);
    let told: Vec<(usize, String)> = found
        .iter()
        .map(|one| (one.file, one.to_string()))
        .collect();
    let nothing = "/seq/0/type: no type has the name `nothing`";
    let expected = [(0, anything), (0, nowhere), (1, nothing)];
    assert_eq!(told, expected.map(|(file, said)| (file, said.to_string())));
}

#[test]
fn a_name_that_does_not_say_what_it_counts_is_a_warning() {
    let root = |len: &str, num: &str| {
        let mut body = sized("body", "bytes", len);
        body.repeat = Some(Repeat::Times(expr(num)));
        let params = vec![param("count", ValueType::Number(Number::Exact(Prim::U8)))];
        Type {
            params,
            instances: vec![value("total", "1")],
            ..ty(
                "root",
                vec![field("size", "u1"), field("len_body", "u1"), body],
            )
        }
    };
    let found = faults(&Library::alone(root("size", "count")));
    assert!(found.iter().all(|one| one.is_warning()));
    let told: Vec<String> = found.iter().map(|one| one.to_string()).collect();
    assert_eq!(
        told,
        [
            "/seq/0/id: warning: `size` is the size of `body`, which the name `len_body` would say",
            "/params/0/id: warning: `count` is the count of `body`, \
             which the name `num_body` would say",
        ]
    );
    assert_eq!(
        alone(root("len_body", "total")),
        [
            "/instances/total: warning: `total` is the count of `body`, \
          which the name `num_body` would say"
        ]
    );
    // What is worked out has no other name to have.
    assert_eq!(alone(root("size + 1", "count * 2")), Vec::<String>::new());
}

#[test]
fn encodings_have_the_name_that_they_are_usually_given() {
    let of = |name: &str| {
        let mut one = sized("a", "str", "1");
        one.what = What::Str {
            encoding: Some(name.into()),
            zero_ended: false,
        };
        alone(ty("root", vec![one]))
    };
    // The names of the style guide, and others that are read too.
    let known = "ASCII UTF-8 UTF-16BE UTF-32LE ISO-8859-1 ISO-8859-16 windows-1252 IBM437 \
                 Shift_JIS Big5 EUC-KR UTF-16 GBK cp932 Windows-31J";
    for name in known.split(' ') {
        assert_eq!(of(name), Vec::<String>::new(), "{name}");
    }
    let told = [
        ("ascii", "the encoding `ascii` is usually named `ASCII`"),
        ("utf8", "the encoding `utf8` is usually named `UTF-8`"),
        (
            "latin1",
            "the encoding `latin1` is usually named `ISO-8859-1`",
        ),
        (
            "cp1252",
            "the encoding `cp1252` is usually named `windows-1252`",
        ),
        ("SJIS", "the encoding `SJIS` is usually named `Shift_JIS`"),
        ("nothing", "no encoding is known by the name `nothing`"),
    ];
    for (name, said) in told {
        assert_eq!(
            of(name),
            [format!("/seq/0/encoding: warning: {said}")],
            "{name}"
        );
    }
}

#[test]
fn what_only_the_model_says_is_looked_at_as_far_as_it_goes() {
    // The alternatives of a text are fields, and may hold others.
    let mut inner = Attr::new(what("nothing"));
    inner.cond = Some(expr("1"));
    let mut choice = Attr::new(What::Text(Text::Choice(vec![
        Attr::new(What::Text(Text::Not(what("missing").into()))),
        inner,
    ])));
    choice.id = Some("a".into());
    assert_eq!(
        alone(ty("root", vec![choice])),
        [
            "/seq/0/type/0/type: no type has the name `missing`",
            "/seq/0/type/1/type: no type has the name `nothing`",
            "/seq/0/type/1/if: a boolean is wanted, and this is a whole number",
        ]
    );
    // What a type is given to stand for is not known, and nothing is wrong
    // with what is asked of it.
    let mut library = Library::alone(Type::default());
    let hash = library.define(Type {
        type_params: vec!["item".into()],
        instances: vec![value("asked", "item.anything")],
        ..ty(
            "list",
            vec![Attr {
                id: Some("item".into()),
                ..Attr::new(What::TypeParam("item".into()))
            }],
        )
    });
    let used = What::Composite {
        hash,
        args: vec![expr("m")],
        types: vec![what("u1")],
    };
    library.roots[0] = Type {
        instances: vec![value("asked", "a.item.anything")],
        ..ty(
            "root",
            vec![Attr {
                id: Some("a".into()),
                ..Attr::new(used)
            }],
        )
    };
    assert_eq!(
        told(&library),
        ["/seq/0/type: `m` is no field, parameter or instance of the type `root`"]
    );
}

/// Runs on a stack of this many bytes: a program has 8 MB for its first
/// thread, and a thread 2 MB.
fn on_a_stack<T: Send + 'static>(bytes: usize, run: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::Builder::new().stack_size(bytes);
    thread.spawn(run).unwrap().join().unwrap()
}

/// Instances that are each worked out from the next: `v0` from `v1`, and so
/// on. They are written in this order.
fn chain(length: usize, order: impl IntoIterator<Item = usize>) -> Library {
    let one = |at: usize| match at + 1 == length {
        true => value(&format!("v{at}"), "1"),
        false => value(&format!("v{at}"), &format!("v{}", at + 1)),
    };
    let instances: Vec<Instance> = order.into_iter().map(one).collect();
    assert_eq!(instances.len(), length);
    Library::alone(Type {
        instances,
        ..ty("root", vec![])
    })
}

#[test]
fn what_goes_through_too_many_levels_is_told_and_no_crash() {
    // A chain is as long as it is, whichever way it is written, and takes no
    // time that grows with the square of its length.
    let long = 20_000;
    let half = long / 2;
    let in_turn = move |at: usize| at / 2 + at % 2 * half;
    let orders: [Vec<usize>; 3] = [
        (0..long).collect(),
        (0..long).rev().collect(),
        // One of the first half, one of the second, and so on.
        (0..long).map(in_turn).collect(),
    ];
    for order in orders {
        let (kind, told) = on_a_stack(2 << 20, move || {
            let library = chain(long, order);
            (kind(&library, "v0"), told(&library))
        });
        assert_eq!(kind, "a whole number");
        assert_eq!(told, Vec::<String>::new());
    }
    // What the end of it is, is told of the start.
    let of_a_string = on_a_stack(2 << 20, move || {
        let mut library = chain(long, 0..long);
        library.roots[0].instances[long - 1] = value(&format!("v{}", long - 1), "\"a\"");
        library.roots[0].seq.push(sized("body", "bytes", "v0"));
        wrong(&library)
    });
    assert_eq!(
        of_a_string,
        ["/seq/0/size: a whole number is wanted, and this is a string"]
    );
    // One that comes back to itself has no end either.
    let round = on_a_stack(2 << 20, move || {
        let mut library = chain(long, 0..long);
        library.roots[0].instances[long - 1] = value(&format!("v{}", long - 1), "v0 + 1");
        told(&library)
    });
    assert_eq!(round, Vec::<String>::new());

    // Types that each hand their own parent down to the next, the last one
    // written first: as many as are gone through, and one more.
    let handed = |types: usize| {
        on_a_stack(2 << 20, move || {
            let one = |at: usize| {
                let mut next = field("next", &format!("t{}", at + 1));
                next.parent = Some(expr("_parent"));
                ty(&format!("t{at}"), vec![next])
            };
            let last = Type {
                instances: vec![value("up", "_parent.n")],
                ..ty(&format!("t{types}"), vec![])
            };
            let first = ty("root", vec![field("n", "u1"), field("next", "t0")]);
            let types = std::iter::once(last).chain((0..types).rev().map(one));
            alone(Type {
                types: types.collect(),
                ..first
            })
        })
    };
    assert_eq!(handed(MAX_LEVELS - 2), Vec::<String>::new());
    let told = handed(MAX_LEVELS - 1);
    let last = format!("/types/t{}/instances/up/value", MAX_LEVELS - 1);
    let too_deep = "this goes through more levels than are followed";
    assert_eq!(told, [format!("{last}: {too_deep}")]);

    // What a size is asked of is looked at once, however many are asked for
    // inside: a test that does not end says that it is not.
    let sizes = on_a_stack(2 << 20, || {
        let library = all_kinds();
        let mut one = expr("0");
        for _ in 0..80 {
            let part = Expr::Index(expr("parts").into(), one.into());
            let side = Expr::Member(part.into(), "side".into());
            one = Expr::Member(side.into(), "_sizeof".into());
        }
        let typing = Typing::of(&library);
        let kind = typing.kind(&Scope::of(0), &one);
        kind.map(|kind| typing.said(&kind))
    });
    assert_eq!(sizes, Ok("a whole number".into()));

    // One expression, deeper than any that is read.
    let deep = on_a_stack(2 << 20, || {
        let nested = |levels: usize| {
            let mut one = Expr::Bool(true);
            for _ in 1..levels {
                one = Expr::Unary(UnOp::Not, one.into());
            }
            one
        };
        let library = Library::alone(ty("root", vec![]));
        let typing = Typing::of(&library);
        let (most, more) = (nested(MAX_LEVELS), nested(MAX_LEVELS + 1));
        let kinds = [&most, &more].map(|one| typing.kind(&Scope::of(0), one));
        kinds.map(|kind| kind.map(|kind| matches!(kind, Kind::Bool)))
    });
    assert_eq!(deep[0], Ok(true));
    assert_eq!(deep[1].as_ref().unwrap_err().to_string(), too_deep);
}

#[test]
fn types_and_texts_inside_each_other_have_a_bound_or_need_none() {
    // Types nested deeper than a description may, and each read by the one
    // around it, which is its parent.
    let types = on_a_stack(2 << 20, || {
        let mut inner = Type {
            instances: vec![value("up", "_parent._parent.n")],
            ..ty("t", vec![field("n", "u1")])
        };
        for _ in 0..200 {
            inner = Type {
                types: vec![inner],
                ..ty("t", vec![field("n", "u1"), field("t", "t")])
            };
        }
        let library = Library::alone(inner);
        told(&library)
    });
    assert_eq!(types, Vec::<String>::new());
    // A text of texts goes as deep as the stored form keeps.
    let texts = |deep: usize| {
        on_a_stack(2 << 20, move || {
            let mut one = what("bytes");
            for _ in 0..deep {
                one = What::Text(Text::Not(one.into()));
            }
            alone(ty("root", vec![Attr::new(one)]))
        })
    };
    let bound = trame_core::model::store::MAX_TEXT_DEPTH;
    assert_eq!(texts(bound), Vec::<String>::new());
    let said = "/seq/0/type: this goes through more levels than are followed";
    assert_eq!(texts(bound + 1), [said]);
}
