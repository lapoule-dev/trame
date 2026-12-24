//! What is tried, by runs that are given less than the usual room.

use super::*;

#[test]
fn a_field_too_many_ends_a_run_that_tries_and_is_no_mark() {
    let within = |fields: usize| {
        let empty = || seq([]);
        let ways = [seq([field(0, empty()), field(0, empty())]), empty()];
        let marks = [1, 1, 1, 1].map(|mark| field(mark, empty()));
        let plan = Plan {
            rules: vec![Rule {
                name: "tries".into(),
                params: 0,
                slots: 0,
                body: tried(ways, marks),
                gives: Vec::new(),
            }],
            fields: vec!["a".into(), "mark".into()],
        };
        let bounds = run::Bounds {
            fields,
            ..run::Bounds::usual(b"")
        };
        let ran = run::run_watched(&plan, b"", bounds, run::Plain);
        ran.answer.map(|parsed| parsed.unwrap().spans.len())
    };
    assert_eq!(within(2), Ok(2));
    assert_eq!(within(1), Err(Error::TooManyFields));
}

#[test]
fn a_rule_has_a_stream_when_what_is_done_past_a_bound_makes_one() {
    let decoded = decode(Decoder::Xor(num(1)), seq([]));
    let units = |past: Op| {
        let nothing = || seq([]);
        let body = tried([nothing()], [nothing(), nothing(), nothing(), past]);
        let rule = |body: Op| Rule {
            name: String::new(),
            params: 0,
            slots: 0,
            body,
            gives: Vec::new(),
        };
        let plan = Plan {
            rules: vec![rule(body), rule(at(0, 0, seq([])))],
            fields: Vec::new(),
        };
        (plan.units()[1].key, plan.rules[1].unit().key)
    };
    // The other rule goes to places of the input alone, or of any stream.
    let (here, alone) = units(seq([]));
    assert_eq!(here, alone);
    let (here, alone) = units(decoded);
    assert_ne!(here, alone);
}
