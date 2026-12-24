//! The numbers that a description computes, worked out without a name looked
//! for: they are those of the evaluator, on descriptions that are drawn.

use std::cell::Cell;

use trame_core::lower::lower;
use trame_core::plan::Functions;
use trame_testing::descriptions::{description, file};
use trame_testing::drawn::drawn;
use trame_testing::lowering::{computes, described, library, written};
use trame_testing::tag;

#[tag(drawn)]
#[test]
fn what_is_computed_quickly_is_what_the_evaluator_gives() {
    let (all, matched) = (Cell::new(0), Cell::new(0));
    drawn(1500, 1200, |choices| {
        let inputs = [(); 3].map(|()| file(choices, 60));
        let library = library(&description(choices));
        let Ok(lowered) = lower(&library) else {
            return;
        };
        for input in inputs {
            // It compares the two.
            let data = written(&library, &lowered, &Functions::default(), &input);
            all.set(all.get() + 1);
            matched.set(matched.get() + usize::from(matches!(data, Ok(Some(_)))));
        }
    });
    assert!(matched.get() * 4 > all.get(), "{matched:?} of {all:?}");
}

#[test]
fn what_is_not_known_quickly_is_asked_of_the_evaluator() {
    // Each element is a structure whose fields say all that it computes,
    // but for a division by zero, a field that is not there, or a number
    // that is past 64 bits with its sign.
    let source = "
seq: [{id: list, type: one, repeat: eos}]
types:
  one:
    seq: [{id: a, type: u1}, {id: b, type: b64}, {id: c, type: u1, if: a > 1}]
    instances:
      whole: {value: b}
      ratio: {value: 10 / a}
      after: {value: ratio + 1}
      of_c: {value: c - 1}
";
    computes(
        &described(source),
        &Functions::default(),
        r#"
02 0000000000000003 09 => {"list":[{"a":2,"b":3,"c":9,"whole":3,"ratio":5,"after":6,"of_c":8}]}
01 ffffffffffffffff 00 0000000000000004 02 0000000000000005 00 => {"list":[{"a":1,"b":18446744073709551615,"whole":18446744073709551615,"ratio":10,"after":11},{"a":0,"b":4,"whole":4},{"a":2,"b":5,"c":0,"whole":5,"ratio":5,"after":6,"of_c":-1}]}; list/0/of_c (t::one/of_c): it cannot be worked out: value of what was not read; list/1/ratio (t::one/ratio): it cannot be worked out: division by zero; list/1/after (t::one/after): it cannot be worked out: division by zero; list/1/of_c (t::one/of_c): it cannot be worked out: value of what was not read
"#,
    );
}
