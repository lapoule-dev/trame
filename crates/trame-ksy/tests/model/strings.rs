//! The strings of a description: escapes in double quotes, and strings with
//! values inside them (`f"..."`), from the description to the model, what it
//! depends on, the census and the lowering.

use trame_core::model::deps::Via;
use trame_core::model::{InstanceBody, Type};
use trame_ksy::deps;
use trame_ksy::import::import;
use trame_ksy::scan::Census;
use trame_testing::lowering::{library, refused, refuses};
use trame_testing::tables::table;

/// The first computed instance of a type, in its storage form.
fn form(ty: &Type) -> String {
    match &ty.instances[0].body {
        InstanceBody::Value { value, .. } => value.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_description_gives_the_strings_it_writes_to_the_model() {
    // As a value is written in single quotes, and what is refused of it: a
    // zero that digits follow is a character of octal digits, as in Ruby.
    table(
        r#"
        "\a\b\t\n\v\f\r\e\"\\\0\7\101\u00e9" => "\u0007\u0008\t\n\u000b\u000c\r\u001b\"\\\u0000\u0007Aé"
        "\0\65\65" => "\u000055"
        f"" => f""
        f"tab\there" => f"tab\there"
        f"{label}: {count + 1}" => f"{label}: {(count + 1)}"
        f"is {"text"}" => f"is text"
        f"<{f"{count}"}>" => f"<{f"{count}"}>"
        f"\u007b{count}\u007d" => f"\u007b{count}\u007d"
        f"abc={count" => refused at line 2, attr/value: unterminated string at offset 12
        f"{}" => refused at line 2, attr/value: unexpected token at offset 3
        "\8" => refused at line 2, attr/value: unknown escape at offset 1
        "\x41" => refused at line 2, attr/value: unknown escape at offset 1
        "#,
        |cells| match import(&format!(
            "meta: {{id: t}}\ninstances: {{v: {{value: '{}'}}}}\n",
            cells[0]
        )) {
            Ok(ty) => form(&ty),
            Err(error) => {
                let why = error
                    .msg
                    .strip_prefix(&format!("`{}`: ", cells[0]))
                    .unwrap();
                format!("refused at line {}, {}: {why}", error.line, error.construct)
            }
        },
    );
    // Out of quotes, and as a block, which ends with a line break that is no
    // text.
    for value in [
        "f\"[{count}]\"",
        "|\n      f\"[{count}]\"",
        "f\"[{count}]{''}\"",
    ] {
        let ty = import(&format!(
            "meta: {{id: t}}\ninstances:\n  v:\n    value: {value}\n"
        ));
        assert_eq!(form(&ty.unwrap()), "f\"[{count}]\"", "{value}");
    }
}

#[test]
fn what_a_value_of_such_a_string_names_is_what_its_type_depends_on() {
    let source = r#"
meta: {id: t}
seq: [{id: first, type: inner}]
types:
  inner: {seq: [{id: a, type: u1, if: 'f"{_parent.first.a}{kind::one.to_i}" == f"{missing::none.to_i}"'}]}
enums: {kind: {1: one}}
"#;
    let found = deps::measure(&library(source));
    // The type that names its parent inside a value cannot be read alone.
    assert_eq!((found.types, found.alone), (2, 1));
    assert_eq!(found.refs.get(&Via::Label), Some(&1));
    assert_eq!(
        found.missing,
        [("t::inner".to_string(), Via::Label, "missing".to_string())]
    );
}

#[test]
fn the_census_counts_such_a_string_and_what_its_values_use() {
    let source = r#"
meta: {id: t}
seq: [{id: count, type: u1}]
instances: {shown: {value: 'f"n={count + 1} of {total.to_s}"'}, plain: {value: '"text"'}}
"#;
    let mut census = Census::default();
    census.add("t.ksy", source);
    assert!(census.rejected.is_empty(), "{:?}", census.rejected);
    // The text of such a string is not one more literal string.
    table(
        "
        literal: string with values inside => 1
        literal: string => 1
        operator: + => 1
        name: a field => 2
        method: .to_s => 1
        literal: integer => 1
        ",
        |cells| census.count(&format!("expr/{}", cells[0])).uses.to_string(),
    );
}

#[test]
fn the_lowering_refuses_such_a_string_by_name_where_a_number_is_asked() {
    // A computed instance that nothing asks for stops no plan, whatever it
    // says: it is not read.
    let source = "{meta: {id: t}, seq: [{id: count, type: u1}, {id: x, size: '$'}], instances: {shown: {value: 'f\"n={count}\"'}}}";
    refuses(
        source,
        "f\"{count}\" => t/x: expr/string with values inside",
    );
    assert_eq!(refused(&source.replace('$', "count")), ["lowered"]);
}
