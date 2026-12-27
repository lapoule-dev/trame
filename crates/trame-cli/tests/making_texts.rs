//! Texts made from what they are worth: JSON, the block style of YAML, and
//! lines. What was written is read again and is worth the same, or it is
//! refused.

use trame_cli::{Engine, Making, Parser, given};
use trame_core::contents::contents;
use trame_core::lower::lower;
use trame_core::model::{Attr, Library, Text, What, known};
use trame_core::plan::{ByteSet, run};
use trame_core::write::Writer;
use trame_testing::drawn::drawn;
use trame_testing::model::{literal, named, number, ty, user};
use trame_testing::settings;
use trame_testing::tables::table;
use trame_testing::texts;

/// The text that values make, between quotes, or why there is none.
fn made(parser: &Parser, values: &str) -> String {
    let given = match given::values(values) {
        Ok(given) => given,
        Err(why) => return why,
    };
    let how = Making {
        rest: given.rest.as_ref(),
        adjust: false,
    };
    match parser.make_with(&given.values, &how) {
        Ok(made) => {
            let bytes = made.bytes.escape_ascii().to_string();
            format!("`{}`", bytes.replace("\\\"", "\""))
        }
        Err(why) => why.to_string(),
    }
}

#[track_caller]
fn makes(library: &Library, lines: &str) {
    let parser = Parser::new(library, Engine::Reference).unwrap();
    table(lines, |cells| {
        let [values] = cells else {
            panic!("so many cells: {cells:?}");
        };
        made(&parser, values)
    });
}

#[test]
fn json_is_written() {
    makes(
        &known::json(),
        r#"
        1 => `1`
        -12 => `-12`
        "1" => `"1"`
        a b => `"a b"`
        "true" => `"true"`
        true => `true`
        null => `null`
        "" => `""`
        1.50 => `1.5`
        5.0 => `5`
        -0 => `-0`
        6.02e+23 => `602000000000000000000000`
        1234567890123456789012345678901234567890123 => `1234567890123456700000000000000000000000000`
        1.5e-9 => `0.0000000015`
        .5 => `0.5`
        1119869540911824.25 => `1119869540911824.3`
        1234567890123.125 => `1234567890123.125`
        1e400 => number, at byte 0: a number too large for a float
        01 => `1`
        0x1f => `31`
        [] => `[]`
        {} => `{}`
        [1, two, "3", [], {}, [[4]]] => `[1,"two","3",[],{},[[4]]]`
        {a: 1, "b c": [x, {d: null}], "": e} => `{"a":1,"b c":["x",{"d":null}],"":"e"}`
        {a: 1, a: 2} => `{"a":1,"a":2}`
        {1: 2, null: 3} => `{"1":2,"null":3}`
        "a\"b\\c/d\n\t\x01\x7f" => `"a\\"b\\\\c/d\\n\\t\\u0001\x7f"`
        "é € 😀" => `"\xc3\xa9 \xe2\x82\xac \xf0\x9f\x98\x80"`
        "\ud800" => while parsing a quoted scalar, found invalid Unicode character escape code at line 1
        "#,
    );
}

#[test]
fn yaml_is_written() {
    makes(
        &known::yaml(),
        r#"
        {a: 1} => `a: 1\n`
        {a: 1, b: two, c: "3", d: null, e: ""} => `a: 1\nb: two\nc: \'3\'\nd:\ne: \'\'\n`
        {a: {b: {c: 1}}, d: 2} => `a:\n  b:\n    c: 1\nd: 2\n`
        {a: [1, 2], b: [x]} => `a:\n- 1\n- 2\nb:\n- x\n`
        [1, two] => `- 1\n- two\n`
        [{a: 1, b: 2}, {c: 3}] => `- a: 1\n  b: 2\n- c: 3\n`
        [[1, 2], [3]] => `- - 1\n  - 2\n- - 3\n`
        {a: [{b: [{c: 1}]}]} => `a:\n- b:\n  - c: 1\n`
        {a: [], b: {}} => `a: []\nb: {}\n`
        [[], {}, [[]], {a: []}] => `- []\n- {}\n- - []\n- a: []\n`
        [] => `[]\n`
        {} => `{}\n`
        1 => `1\n`
        x => `x\n`
        null => `~\n`
        "" => `\'\'\n`
        "a: b" => `\'a: b\'\n`
        "- a" => `\'- a\'\n`
        "---" => `\'---\'\n`
        "..." => `\'...\'\n`
        "--- a" => `\'--- a\'\n`
        ["---", "..."] => `- ---\n- ...\n`
        {"---": 1} => `---: 1\n`
        "[]" => `\'[]\'\n`
        "x\ny" => `"x\\ny"\n`
        "{}" => `\'{}\'\n`
        .inf => `.inf\n`
        {a: "x: y", b: "x #y", c: "- x", d: " x", e: "x ", f: "'x", g: "it's", h: "\"x\""} => `a: \'x: y\'\nb: \'x #y\'\nc: \'- x\'\nd: \' x\'\ne: \'x \'\n\'f\': "\'x"\ng: it\'s\nh: \'"x"\'\n`
        {a: "true", b: "null", c: "1.5", d: "0x1", e: "~"} => `a: \'true\'\nb: \'null\'\nc: \'1.5\'\nd: \'0x1\'\ne: \'~\'\n`
        {a: "x\ny", b: "x\n", c: "\n", d: "x\n\ny\n", e: "a\tb"} => `a: "x\\ny"\nb: "x\\n"\nc: "\\n"\nd: "x\\n\\ny\\n"\ne: a\tb\n`
        {"a b": 1, "a:b": 2, "a: b": 3, "": 4, "1": 5} => `a b: 1\na:b: 2\n\'a: b\': 3\n\'\': 4\n\'1\': 5\n`
        {a: é} => `a: \xc3\xa9\n`
        {a: [[[1], []], [[x: 1]]]} => `a:\n- - - 1\n  - []\n- - - x: 1\n`
        "#,
    );
}

/// A syntax that nothing knows but by its description.
#[test]
fn settings_are_written() {
    makes(
        &settings::settings(),
        r#"
        {} => ``
        {host: {}} => `[host]\n`
        {host: {id: 12, on: true, off: false, "no": null}, "a b": {}} => `[host]\nid=12\non=yes\noff=no\nno=none\n[\'a b\']\n`
        {host: {title: "it's a reed", path: "a\\b\nc", empty: ""}} => `[host]\ntitle=\'it\\\'s a reed\'\npath=\'a\\\\b\\nc\'\nempty=\'\'\n`
        {host: {ratio: -1.25, much: 1e21, tags: [a, 1, [], [null]]}} => `[host]\nratio=-1.25\nmuch=1000000000000000000000\ntags=(\'a\';1;();(none;);)\n`
        {host: {a: {b: 1}}} => host.a: the description has no way to write it
        {host: 1} => host: the description has no way to write it
        {"it's": {"é=": "\r"}} => `[\'it\\\'s\']\n\'\xc3\xa9=\'=\'\\x0d\'\n`
        "#,
    );
}

#[test]
fn lines_are_written() {
    makes(
        &known::lines(),
        r#"
        {lines: []} => ``
        {lines: [{line: a}]} => `a\n`
        {lines: [{line: a}, {line: ""}, {line: "b c"}]} => `a\n\nb c\n`
        {lines: [{line: "a\nb"}]} => lines[0].line: the description has no way to write it
        {lines: [{line: é}]} => lines[0].line: the description has no way to write it
        {lines: [{line: 1}]} => lines[0].line: the description has no way to write it
        {lines: [{line: a, other: b}]} => lines[0].other: the description has no such field
        {lines: [{}]} => lines[0].line: it is not given
        {lines: a} => lines[0]: the description has no way to write it
        {} => lines: nothing is given, and 0 elements follows from the rest
        [a] => its fields are given by their names
        "#,
    );
}

/// The first value that a text is not worth, though it was asked for.
#[test]
fn the_first_value_that_differs_is_told_by_its_path() {
    let library = known::json();
    let lowered = lower(&library).unwrap();
    let writer = Writer::new(&library, &lowered, Vec::new());
    let lines = r#"
        [1, two, {a: null}] => [1,"two",{"a":null}] => the same
        {a: 1, b: null, c: 2} => {"a":1,"c":2} => the same
        1 => "1" => : 1, is 1
        {a: {b c: [x, [1, 2]]}} => {"a":{"b c":["x",[1,3]]}} => a.b c[1][1]: 2, is 3
        {a: [1, 2]} => {"a":[1]} => a: 2 elements, is 1 elements
        {a: 1, b: {}} => {"a":1,"b":{"c":0}} => b.c: nothing, is 0
        {a: 1, b: 2} => {"a":1} => b: 2, is nothing
        {a: 1, b: 2} => {"b":2,"a":1} => a: 1, is nothing
        [{a: x}, {a: y}] => [{"a":"x"},{"b":"y"}] => [1].a: y, is nothing
    "#;
    table(lines, |cells| {
        let [values, text] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let given = given::values(values).unwrap().values;
        let made = writer.make(&given, None).unwrap();
        let fields = run(&lowered.plan, text.as_bytes()).unwrap().unwrap();
        let read = contents(&lowered, &fields, text.as_bytes()).unwrap();
        match made.same(&given, read.root()) {
            Ok(others) => format!("the same{}", ".".repeat(others.len())),
            Err(other) => format!("{}: {}, is {}", other.path, other.given, other.is),
        }
    });
}

/// A word with no `;` after it is written as it is. What did not do in one
/// alternative, where a `;` comes, may do in the next one.
#[test]
fn what_was_wrong_in_an_alternative_is_tried_again_in_another() {
    let choice = |all: [What; 2]| Attr::new(What::Text(Text::Choice(all.map(Attr::new).into())));
    let letters = What::Text(Text::Run {
        set: ByteSet::span(b'a', b'z'),
        min: 1,
        max: None,
    });
    let no_more = What::Text(Text::Not(Box::new(What::Magic(b";".to_vec()))));
    let mut whole = ty("t", vec![choice([user("closed"), user("ended")])]);
    whole.types = vec![
        ty("closed", vec![named("w", user("word")), literal(";")]),
        ty("ended", vec![named("w", user("word")), literal(".")]),
        ty(
            "word",
            vec![choice([user("bare"), What::Magic(b"#".to_vec())])],
        ),
        ty("bare", vec![Attr::new(letters), Attr::new(no_more)]),
    ];
    makes(
        &Library::alone(whole),
        "
        {w: ab} => `ab.`
        {w: \"#\"} => `#;`
        ",
    );
}

/// A constant is what the description says, whether it has a name or not and
/// whether it is given or not. Another is refused by its name. This is the
/// same of a text and of what is none, whoever writes it.
#[test]
fn a_constant_is_written_whether_it_is_given_or_not() {
    let letters = What::Text(Text::Run {
        set: ByteSet::span(b'a', b'z'),
        min: 1,
        max: None,
    });
    let of = |first: Attr| {
        let text = vec![first.clone(), named("w", letters.clone()), literal("\n")];
        let none = vec![first, named("w", number("u1"))];
        [text, none].map(|seq| Library::alone(ty("t", seq)))
    };
    let [text, none] = of(named("m", literal("#a\n").what));
    let [text_unnamed, none_unnamed] = of(literal("#a\n"));
    let of = [
        ("text", text),
        ("text, no name", text_unnamed),
        ("none", none),
        ("none, no name", none_unnamed),
    ];
    let engines = [Engine::Reference, Engine::Compiled];
    let of = of.map(|(of, library)| {
        let parsers = engines.map(|engine| Parser::new(&library, engine).unwrap());
        (of, parsers)
    });
    table(
        r##"
        text => {w: ab} => `#a\nab\n`
        => {m: "#a\n", w: ab} => `#a\nab\n`
        => {w: ab, m: "#a\n"} => `#a\nab\n`
        => {m: "#b\n", w: ab} => m: it is always "#a\n"
        => {m: "#a\n"} => w: it is not given
        text, no name => {w: ab} => `#a\nab\n`
        => {m: "#a\n", w: ab} => m: the description has no such field
        none => {w: 97} => `#a\na`
        => {m: 23610a, w: 97} => `#a\na`
        => {w: 97, m: 23610a} => `#a\na`
        => {m: 23620a, w: 97} => m: it is always "#a\n"
        none, no name => {w: 97} => `#a\na`
        => {m: 23610a, w: 97} => m: the description has no such field
        "##,
        |cells| {
            let (_, parsers) = of.iter().find(|(name, _)| *name == cells[0]).unwrap();
            let [one, other] = parsers.each_ref().map(|parser| made(parser, cells[1]));
            assert_eq!(one, other, "{cells:?}");
            one
        },
    );
}

/// A text is the same to the last byte with what its values do not say, and
/// another that is worth the same without.
#[test]
fn a_text_that_is_read_is_written_again() {
    let of = [
        (&texts::JSON, known::json()),
        (&texts::YAML, known::yaml()),
        (&texts::LINES, known::lines()),
    ];
    for (syntax, library) in of {
        let parser = Parser::new(&library, Engine::Tiered).unwrap();
        drawn(60, 60, |choices| {
            let text = syntax.text(choices);
            let shown = text.escape_ascii();
            let Some(fields) = parser.fields(&text).unwrap() else {
                return;
            };
            let Ok(Some(data)) = parser.data(&text) else {
                return;
            };
            let values = given::values(&data.json).unwrap().values;
            let rest = parser.rest(&text, &fields);
            let rest = rest.unwrap_or_else(|why| panic!("{why}: `{shown}`"));
            let how = Making {
                rest: Some(&rest),
                adjust: false,
            };
            let made = parser.make_with(&values, &how);
            let made = made.unwrap_or_else(|why| panic!("{why}: `{shown}`"));
            assert_eq!(made.bytes, text, "`{shown}`");
            let made = parser.make(&values);
            let made = made.unwrap_or_else(|why| panic!("{why}: `{shown}`"));
            let again = parser.data(&made.bytes).unwrap().unwrap();
            assert_eq!(again.json, data.json, "`{shown}`");
        });
    }
}
