//! The bytes of a file that fields explain when a run makes bytes of its
//! own: they are no bytes of the file.

use trame_bench::read::given;
use trame_core::plan::build::{decimal, field, lit, make, seq};
use trame_core::plan::{self, Plan, Rule, Span};

#[test]
fn bytes_that_are_made_give_no_byte_of_the_file() {
    let body = seq([
        field(0, lit(b"ab")),
        make([decimal(1234)], [], 0, 1),
        make([], [], 0, 1),
        lit(b"cd"),
    ]);
    let rule = Rule {
        name: String::new(),
        params: 0,
        slots: 2,
        body,
        gives: Vec::new(),
    };
    let plan = Plan {
        rules: vec![rule],
        fields: vec!["a".into()],
    };
    let mut parsed = plan::run(&plan, b"abcd").unwrap().expect("no match");
    assert_eq!((parsed.streams.len(), given(&parsed)), (2, 2));
    // Nor do fields that hold all of them, were there any.
    for stream in &parsed.streams {
        parsed.spans.push(Span {
            start: stream.start,
            end: stream.start + stream.bytes.len() as u64,
            field: 0,
            inside: 0,
        });
    }
    assert_eq!(given(&parsed), 2);
}
