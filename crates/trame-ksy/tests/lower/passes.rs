//! The values of a file told in one pass over its fields: what the pass
//! tells to the end, where it stops, and which plans have none. That it tells
//! the same as what is made in memory is held by [`written`], for each file
//! that these tests read.

use trame_core::computed::Known;
use trame_core::contents::{Event, Json, Pass, contents};
use trame_core::lower::Lowered;
use trame_core::plan::{Functions, MAX_DEPTH, Span, run};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::{described, library, lowered, written};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

/// What a pass tells of these bytes, as JSON: with `...` where it stops, and
/// `no pass` for a plan that has none.
fn told(source: &str, input: &[u8]) -> String {
    let (library, lowered) = (library(source), lowered(source));
    written(&library, &lowered, &Functions::default(), input).unwrap();
    let known = Known::of(&library, &lowered);
    let Some(pass) = Pass::of(&lowered, known.as_ref()) else {
        return "no pass".into();
    };
    let parsed = run(&lowered.plan, input).unwrap().expect("a match");
    let mut json = Json::default();
    let mut tell = |event: Event| json.write(event);
    match pass.tell(&lowered, &parsed, input, &mut tell) {
        Ok(()) => json.finish(),
        Err(_) => json.finish() + "...",
    }
}

/// The same with quotes that a table can be read with.
fn quoted(json: &str) -> String {
    json.replace('"', "'")
}

#[test]
fn a_pass_tells_each_value_where_it_comes() {
    table(
        "
        {id: a, type: u1}, {id: b, type: s2} => 01 feff => {'a':1,'b':-2}
        {id: a, type: b1}, {id: b, type: b3}, {id: c, type: b12} => 9234 => {'a':true,'b':1,'c':564}
        {id: a, size: 2}, {id: b, type: str, size: 2} => 0102 'ok' => {'a':'0102','b':'ok'}
        {id: a, type: str, size: 1} => ff => {'a':{'encoding':'ASCII','bytes':'ff'}}
        {id: a, type: f4}, {id: b, type: u1} => 0000003f 01 => {'a':0.5,'b':1}
        {id: a, type: u2, repeat: eos}, {id: b, type: u1, repeat: eos} => 0100 0200 => {'a':[1,2],'b':[]}
        {id: a, type: b4, repeat: expr, repeat-expr: 2} => 12 => {'a':[1,2]}
        {id: a, type: u1, if: false} => => {}
        ",
        |cells| quoted(&told(&described(&format!("seq: [{}]", cells[0])), &bytes(cells[1]))),
    );
}

/// Parts of two numbers, `a` and `b`, that compute this: an instance ends at
/// each `;`.
fn of_parts(instances: &str, input: &str) -> String {
    told(&parts(instances), &bytes(input))
}

fn parts(instances: &str) -> String {
    let instances = instances.replace(';', ",");
    described(&format!(
        "
seq:
  - {{id: n, type: u1}}
  - {{id: parts, type: part, repeat: expr, repeat-expr: n}}
types:
  part:
    seq: [{{id: a, type: u1}}, {{id: b, type: u1, enum: kinds}}]
    instances: {{{instances}}}
  inner:
    seq: [{{id: c, type: u1}}]
    instances: {{y: {{value: c + 1}}, z: {{pos: 1, type: u1}}}}
enums: {{kinds: {{3: three}}}}
"
    ))
}

#[test]
fn what_is_computed_and_what_is_read_elsewhere_come_in_the_order_of_the_description() {
    table(
        "
        v: {value: a + 1} => 'v':2 'v':6
        v: {value: a > 2} => 'v':false 'v':true
        v: {value: a / 2.0} => 'v':0.5 'v':2.5
        v: {value: a + 2, enum: kinds} => 'v':{'name':'three','value':3} 'v':7
        ## One that names a later one is worked out after it.
        v: {value: w + 1}; w: {value: a} => 'v':2,'w':1 'v':6,'w':5
        v: {pos: a, type: u1} => 'v':1 'v':9
        v: {value: a}; w: {pos: a, type: u1} => 'v':1,'w':1 'v':5,'w':9
        w: {pos: a, type: u1}; v: {value: a} => 'w':1,'v':1 'w':9,'v':5
        v: {pos: a, type: u1, repeat: expr, repeat-expr: 2}; w: {value: a}
            => 'v':[1,2],'w':1 'v':[9,9],'w':5
        v: {pos: a, type: inner}; w: {value: a}
            => 'v':{'c':1,'y':2,'z':1},'w':1 'v':{'c':9,'y':10,'z':1},'w':5
        ",
        |cells| {
            let told = quoted(&of_parts(cells[0], "02 01 02 05 01 09 09"));
            let rest = |part: &str| {
                let start = told.find(part).expect("the part") + part.len();
                let whole = &told[start..];
                let ends = ["},{'a':5", "}]}"].map(|end| whole.find(end));
                whole[..ends.into_iter().flatten().min().unwrap()].to_string()
            };
            format!("{} {}", rest("{'a':1,'b':2,"), rest("{'a':5,'b':1,"))
        },
    );
}

#[test]
fn a_pass_stops_where_a_value_is_to_be_made_or_said_why_it_is_not_there() {
    // One that was left out has no value, and stops nothing.
    let one = |instances| of_parts(instances, "01 05 02");
    assert_eq!(
        one("v: {pos: a, type: u1}"),
        r#"{"n":1,"parts":[{"a":5,"b":2}]}"#
    );
    // The number that the plan did not work out would come last.
    let stopped = r#"{"n":1,"parts":[{"a":5,"b":2..."#;
    assert_eq!(one("v: {value: a, if: a == 1}"), stopped);
    assert_eq!(one("v: {value: a / (a - 5)}"), stopped);
    // Text that is there in other bytes.
    let text = "seq: [{id: a, type: u1}, {id: b, type: str, size: 2, encoding: UTF-16LE}]";
    assert_eq!(
        told(&described(text), &bytes("01 6100")),
        r#"{"a":1,"b":..."#
    );
    // A structure without a field may be of a type that computes something.
    let empty = "seq: [{id: a, type: none}, {id: b, type: some}]\n\
                 types: {none: {}, some: {seq: [{id: c, type: u1}], instances: {v: {value: c}}}}";
    assert_eq!(told(&described(empty), &[1]), r#"{"a":..."#);
    let computes_nothing = "seq: [{id: a, type: none}]\ntypes: {none: {}}";
    assert_eq!(told(&described(computes_nothing), &[]), r#"{"a":{}}"#);
}

#[test]
fn a_plan_that_never_says_some_value_has_no_pass() {
    assert_eq!(of_parts("v: {value: '\"x\"'}", "01 05 02"), "no pass");
    assert_eq!(
        of_parts("v: {value: a}; w: {value: '[a, b]'}", "01 05 02"),
        "no pass"
    );
    // Nor has one whose numbers are asked of the evaluator.
    let source = parts("v: {value: a}");
    let (library, lowered) = (library(&source), lowered(&source));
    let known = Known::of(&library, &lowered).unwrap();
    assert!(Pass::of(&lowered, Some(&known)).is_some());
    assert!(Pass::of(&lowered, Some(&known.by_name_only())).is_none());
}

/// A plan with something of each sort that a pass tells.
fn of_each_sort() -> Lowered {
    lowered(&described(
        "
seq:
  - {id: a, type: u1}
  - {id: b, type: b3}
  - {id: c, type: b5}
  - {id: d, type: part}
  - {id: e, type: part, repeat: expr, repeat-expr: a}
  - {id: f, type: u2, repeat: expr, repeat-expr: 2}
  - {id: g, type: strz}
types:
  part:
    seq: [{id: h, type: u1}, {id: i, size: 1}]
    instances: {j: {pos: 0, type: s1}}
",
    ))
}

#[tag(drawn)]
#[test]
fn fields_that_are_not_those_of_a_run_stop_a_pass_and_nothing_else() {
    let lowered = of_each_sort();
    let pass = Pass::of(&lowered, None).unwrap();
    let input = bytes("02 a1 0102 0304 0506 0700 0800 6f6b00");
    let run = run(&lowered.plan, &input).unwrap().expect("a match");
    drawn(400, 10, |choices: &mut Choices| {
        let mut parsed = run.clone();
        for _ in 0..choices.below(4) {
            let at = choices.below(parsed.spans.len());
            let any = |choices: &mut Choices| match choices.one_in(5) {
                true => u64::MAX,
                false => choices.below(20) as u64,
            };
            let span: &mut Span = &mut parsed.spans[at];
            match choices.below(4) {
                0 => span.field = any(choices) as u32,
                1 => span.start = any(choices),
                2 => span.end = any(choices),
                _ => span.inside = any(choices) as u32,
            }
        }
        let mut events = Vec::new();
        let told = pass.tell(&lowered, &parsed, &input, &mut |event| events.push(event));
        let mut all = Vec::new();
        let made = contents(&lowered, &parsed, &input);
        match &made {
            Ok(made) => {
                made.root().tell(|event| all.push(event));
                assert_eq!(events[..], all[..events.len()], "{:?}", parsed.spans);
                assert!(told.is_err() || events.len() == all.len());
            }
            // A pass does not look at the bytes of what holds others.
            Err(why) if why.to_string().ends_with("not bytes of the input") => {}
            Err(why) => assert!(told.is_err(), "{why} {:?}", parsed.spans),
        }
    });
}

#[test]
fn what_is_deeper_than_a_run_goes_stops_a_pass() {
    let lowered = lowered(&described("seq: [{id: a, type: some}]\ntypes: {some: {}}"));
    let pass = Pass::of(&lowered, None).unwrap();
    let nested = |depth: usize| {
        let mut parsed = run(&lowered.plan, &[]).unwrap().expect("a match");
        let field = parsed.spans[0];
        let at = |at: usize| Span {
            inside: (depth - 1 - at) as u32,
            ..field
        };
        parsed.spans = (0..depth).map(at).collect();
        pass.tell(&lowered, &parsed, &[], &mut |_| {})
    };
    assert!(nested(MAX_DEPTH).is_ok());
    assert!(nested(MAX_DEPTH + 1).is_err());
}
