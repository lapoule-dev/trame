//! The operations of a plan, its check and the engine that runs it as it is
//! written.

mod bounds;
mod drawn;
mod explained;
mod functions;
mod inside;
mod made;
mod numbers;
mod same;
mod streams_from_outside;
mod tried;
mod types;
mod worth;

use trame_core::plan::{Op, Plan, Rule};

fn rule(slots: usize, body: Op) -> Rule {
    Rule {
        name: "rule".into(),
        params: 0,
        slots,
        body,
        gives: Vec::new(),
    }
}

/// A plan of rules, each with its parameters, its slots and its body, whose
/// fields have these names.
fn named(fields: &[&str], list: Vec<(usize, usize, Op)>) -> Plan {
    let rule = |(params, slots, body)| Rule {
        params,
        ..rule(slots, body)
    };
    Plan {
        rules: list.into_iter().map(rule).collect(),
        fields: fields.iter().map(|name| name.to_string()).collect(),
    }
}

fn rules(list: Vec<(usize, usize, Op)>) -> Plan {
    named(&["a", "b"], list)
}

fn one(slots: usize, body: Op) -> Plan {
    rules(vec![(0, slots, body)])
}
