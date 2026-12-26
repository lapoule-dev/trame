//! Structures that may not have been read: where one is known to be there,
//! it is not asked whether it is, and costs what one that always is does.
//! What is read is held against Kaitai in the tests of the engines.

use trame_testing::lowering::lowered;
use trame_testing::tables::table;

/// How many values each of these types gives back, for each line: the parts
/// of a description, and what is asked under which condition.
#[test]
fn one_that_is_known_to_be_there_is_not_asked() {
    // `s` gives `q` back, and whether it was read where that is asked.
    let once = "{id: f, type: s, if: a == 9}";
    let chosen = "{id: f, type: {switch-on: a, cases: {9: s, 8: z, 7: s}}}";
    let both = "{id: f, type: {switch-on: a, cases: {9: s, _: z}}, if: b == 1}";
    let given = |f: &str, seq: &str, more: &str| {
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: a, type: u1}}, {{id: b, type: u1}}, {f}, {seq}],
              instances: {{k: {{value: a == 9}}}},
              types: {{s: {{seq: [{{id: q, type: u1}}]}}, z: {{seq: [{{id: p, type: u1}}]}}, {more}}}}}"
        );
        let rules = lowered(&source).plan.rules;
        let rule = rules.iter().find(|rule| rule.name == "t::s");
        rule.expect("a rule for `s`").gives.len().to_string()
    };
    table(
        r#"
        f.q == 1 => 2
        a == 9 and f.q == 1 => 1
        a == 8 and f.q == 1 => 2
        a != 9 or f.q == 1 => 1
        not (a == 9) or f.q == 1 => 1
        k and f.q == 1 => 1
        a == 9 ? f.q == 1 : b == 1 => 1
        a == 9 ? b == 1 : f.q == 1 => 2
        "#,
        |cells| {
            given(
                once,
                &format!("{{id: x, type: u1, if: '{}'}}", cells[0]),
                "",
            )
        },
    );
    table(
        r#"
        f.as<s>.q == 1 => 2
        a == 9 and f.as<s>.q == 1 => 1
        a == 7 and f.as<s>.q == 1 => 1
        a == 8 and f.as<s>.q == 1 => 2
        "#,
        |cells| {
            given(
                chosen,
                &format!("{{id: x, type: u1, if: '{}'}}", cells[0]),
                "",
            )
        },
    );
    table(
        r#"
        b == 1 and f.as<s>.q == 1 => 2
        a == 9 and f.as<s>.q == 1 => 2
        a == 9 and b == 1 and f.as<s>.q == 1 => 1
        # Any of its cases is a structure: its own condition says it.
        f._io.size == 9 => 2
        b == 1 and f._io.size == 9 => 1
        "#,
        |cells| {
            given(
                both,
                &format!("{{id: x, type: u1, if: '{}'}}", cells[0]),
                "",
            )
        },
    );
    // From elsewhere, by what holds there: what a type is handed under a
    // condition, and what it asks of the structure that has the field.
    table(
        r#"
        {id: x, type: u(f)} => y.q == 1 => 2
        {id: x, type: u(f), if: a == 9} => y.q == 1 => 1
        {id: x, type: u(f), if: a == 8} => y.q == 1 => 2
        {id: x, type: u(f)} => _parent.a == 9 and _parent.f.q == 1 => 1
        {id: x, type: u(f)} => _parent.a == 8 and _parent.f.q == 1 => 2
        "#,
        |cells| {
            let seq = format!("{{id: n, type: u1, if: '{}'}}", cells[1]);
            let more = format!("u: {{params: [{{id: y, type: s}}], seq: [{seq}]}}");
            given(once, cells[0], &more)
        },
    );
}
