//! `Op::Worth`: a field that is worth a number, and that no byte says.

use trame_core::plan::build::*;
use trame_core::plan::{MAX_FIELDS, MAX_NESTING, Num, Op, Plan, Span, run};
use trame_core::prim::Prim;
use trame_testing::drawn::drawn;
use trame_testing::tag;

use crate::named;

fn one(slots: usize, op: Op) -> Plan {
    named(&["whole", "number"], vec![(0, slots, op)])
}

fn spans(plan: &Plan, input: &[u8]) -> Option<Vec<Span>> {
    run(plan, input).unwrap().map(|parsed| parsed.spans)
}

/// Whatever the number is, and wherever the run stands.
#[tag(drawn)]
#[test]
fn a_field_is_worth_its_number_and_takes_no_byte() {
    drawn(200, 40, |c| {
        let at = c.below(4);
        let number = c.pick(&[0, 1, -1, at as i64, i64::MIN, i64::MAX, 1 << 40]);
        let read = seq([
            skip(at as i64),
            set(0, number),
            worth(1, slot(0)),
            skip(Num::Left),
        ]);
        let worth = |inside| Span {
            start: number as u64,
            end: number as u64,
            field: 1,
            inside,
        };
        let whole = Span {
            start: 0,
            end: 4,
            field: 0,
            inside: 1,
        };
        let input = [7; 4];
        assert_eq!(
            spans(&one(1, field(0, read)), &input),
            Some(vec![whole, worth(0)])
        );
    });
}

#[test]
fn what_is_given_up_takes_its_numbers_with_it() {
    let tried = choice([
        seq([worth(1, 1), prim(Prim::U8), worth(1, 2), prim(Prim::U8)]),
        seq([worth(1, 3), skip(Num::Left)]),
    ]);
    let found = |input: &[u8]| -> Vec<u64> {
        let spans = spans(&one(0, tried.clone()), input).unwrap();
        spans.iter().map(|span| span.start).collect()
    };
    assert_eq!(found(b"ab"), [1, 2]);
    assert_eq!(found(b"a"), [3]);
    // What must not be there leaves nothing, and what is only looked at does.
    let looked = |op: Op| spans(&one(0, op), b"").unwrap().len();
    assert_eq!(looked(not(seq([worth(1, 1), fail()]))), 0);
    assert_eq!(looked(ahead(worth(1, 1))), looked(ahead(field(1, end()))));
}

#[test]
fn it_is_a_field_for_the_bounds_and_for_the_check() {
    let many = |op: fn(Num) -> Op| one(1, times(MAX_FIELDS as i64 + 1, op(slot(0))));
    assert!(run(&many(|number| worth(1, number)), b"").is_err());
    assert!(run(&many(|_| skip(0)), b"").is_err() || MAX_FIELDS > 1 << 20);
    let error = |op: Op| one(1, op).check().unwrap_err().to_string();
    assert!(error(worth(2, 0)).contains("field 2 of 2"));
    assert!(error(worth(1, slot(1))).contains("slot"));
    let nested = |deep: usize| (1..deep).fold(num(0), |sum, _| sum + 1);
    assert!(one(1, worth(1, nested(MAX_NESTING - 1))).check().is_ok());
    assert!(one(1, worth(1, nested(MAX_NESTING))).check().is_err());
}

#[test]
fn a_plan_without_its_fields_has_none() {
    let plan = one(
        1,
        seq([worth(1, slot(0)), field(0, worth(1, 3)), prim(Prim::U8)]),
    );
    let bare = plan.bare();
    assert_eq!(bare.check(), Ok(()));
    assert_eq!(spans(&bare, b"a"), Some(vec![]));
    assert_eq!(spans(&plan, b"a").unwrap().len(), 3);
    assert_eq!(plan.moves(), [true]);
    // A repetition of it alone does not move.
    assert_eq!(one(1, worth(1, 0)).moves(), [false]);
}
