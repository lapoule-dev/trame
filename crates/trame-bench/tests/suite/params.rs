//! What the reports say of a description whose first type has parameters:
//! neither the manifest of the corpus nor a specification of the suite
//! gives them a value.

use trame_bench::suite::Outcome;
use trame_cli::corpus::read::{NotRun, Parsers};
use trame_core::lower::NEEDS_VALUES;

use crate::{Suite, asserts};

#[test]
fn a_first_type_that_takes_values_is_refused_without_them() {
    let description = "params: [{id: n, type: u1}]\nseq: [{id: a, size: n}]\n";
    let suite = Suite::new();
    suite.add("t", description, b"a", &asserts(&[("a", "[1]")]));
    let refused = vec![NEEDS_VALUES.to_string()];
    assert_eq!(suite.row().outcome, Outcome::Refused(refused.clone()));
    let parsers = Parsers::new(&suite.0.join("formats"), "t.ksy");
    for parser in [parsers.reference, parsers.compiled] {
        assert_eq!(parser.err(), Some(NotRun::Refused(refused.clone())));
    }
}
