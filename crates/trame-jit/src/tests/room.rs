//! Room for the spans of a run: made for all the fields of a rule at once,
//! while the run goes on, and never for more fields than there may be.

use trame_core::plan::MAX_FIELDS;
use trame_testing::drawn::drawn;
use trame_testing::{plans, tag};

use super::*;

/// The answer of a run that may hold so many fields and starts with a list
/// that has room for so many, and its steps.
fn run_with_room(
    program: &Program,
    input: &[u8],
    (fields, first): (usize, usize),
) -> (Result<Option<Parsed>, Error>, u64) {
    let bounds = Bounds {
        fields,
        steps: 5000,
        decoded: most_decoded(input.len()),
    };
    let (mut spans, mut streams) = (Vec::with_capacity(first), Vec::new());
    let (answer, steps) = program.run_within(input, &mut spans, &mut streams, bounds);
    let parsed = |end| Parsed {
        end,
        spans,
        streams,
    };
    (answer.map(|end| end.map(parsed)), steps)
}

/// The most fields that a run holds at once, whose answer is `answer` when
/// it may hold as many as it wants.
fn peak(program: &Program, input: &[u8]) -> usize {
    let (mut least, mut most) = (0, 5000);
    while least < most {
        let middle = (least + most) / 2;
        match run_with_room(program, input, (middle, 0)).0 {
            Err(Error::TooManyFields) => least = middle + 1,
            _ => most = middle,
        }
    }
    least
}

#[tag(drawn)]
#[test]
fn the_answer_is_the_same_wherever_room_is_made() {
    let (moved, held) = (Cell::new(0), Cell::new(0));
    drawn(300, 500, |c| {
        let inputs = [(); 3].map(|()| plans::input(c));
        let first = c.below(4);
        let plan = plans::plan(c);
        let program = Program::compile(&plan).unwrap();
        let program = program.with_functions(plans::functions());
        for input in &inputs {
            let what = || format!("{plan:?}\non {input:?}, {first}");
            let run = |room| run_with_room(&program, input, room);
            let expected = run((MAX_FIELDS, 5000));
            for first in [0, first] {
                assert_eq!(run((MAX_FIELDS, first)), expected, "{}", what());
            }
            let peak = peak(&program, input);
            assert_eq!(run((peak, first)), expected, "{}", what());
            if let Some(fewer) = peak.checked_sub(1) {
                let answer = run((fewer, first)).0;
                assert_eq!(answer, Err(Error::TooManyFields), "{}", what());
            }
            let kept = match &expected.0 {
                Ok(Some(parsed)) => parsed.spans.len(),
                _ => 0,
            };
            assert!(peak >= kept, "{peak} {}", what());
            moved.set(moved.get() + usize::from(peak > first));
            held.set(held.get() + usize::from(peak > kept));
        }
    });
    assert!(moved.get() > 100 && held.get() > 100, "{moved:?} {held:?}");
}

#[test]
fn a_run_holds_as_many_fields_as_it_ever_had() {
    let (one_field, nothing) = (|| field(0, skip(1)), || field(0, seq([])));
    for (body, most, kept) in [
        (seq([one_field(), one_field()]), 2, 2),
        (field(0, seq([one_field(), one_field()])), 3, 3),
        // What is given up counted while it was there, and a field does
        // from where it starts.
        (
            choice([seq([one_field(), one_field(), lit(b"x")]), one_field()]),
            2,
            1,
        ),
        (seq([ahead(one_field()), one_field()]), 1, 1),
        (seq([not(seq([one_field(), lit(b"x")])), skip(1)]), 1, 0),
        (many(seq([one_field(), one_field()])), 6, 4),
        // Given up, and more room is made after.
        (
            seq([
                not(seq([nothing(), nothing(), nothing(), nothing(), lit(b"x")])),
                skip(4),
                many(one_field()),
            ]),
            4,
            1,
        ),
    ] {
        let program = Program::compile(&one(0, body.clone())).unwrap();
        assert_eq!(peak(&program, b"abcde"), most, "{body:?}");
        let (answer, _) = run_with_room(&program, b"abcde", (most, 0));
        assert_eq!(answer.unwrap().unwrap().spans.len(), kept, "{body:?}");
    }
}

#[test]
fn a_field_is_closed_where_it_is_once_others_were_moved() {
    // Room is made in it, by a repetition and then by what follows it.
    let last = seq([many(field(1, lit(b"a"))), field(2, lit(b"b"))]);
    let plan = one(0, field(0, last));
    for length in [0, 255, 256, 1024, 20_000] {
        let input = [vec![b'a'; length], vec![b'b']].concat();
        let spans = same(&plan, &input).unwrap().unwrap().spans;
        assert_eq!(spans.len(), length + 2);
        let first = (spans[0].end, spans[0].inside as usize);
        assert_eq!(first, (length as u64 + 1, length + 1));
    }
}

#[test]
fn room_is_made_once_for_the_fields_that_follow_one_another() {
    let one_field = || field(0, skip(1));
    for (body, times) in [
        (seq([one_field(), one_field(), one_field()]), 1),
        (field(0, seq([one_field(), sub(2, one_field())])), 1),
        (seq([also(one_field()), skip(1), one_field()]), 1),
        (seq([one_field(), many(lit(b"x")), one_field()]), 1),
        (seq([one_field(), many(one_field()), one_field()]), 3),
        (seq([one_field(), choice([one_field(), one_field()])]), 3),
        (seq([one_field(), field(0, call(0, [])), one_field()]), 2),
        (lit(b"x"), 0),
    ] {
        let text = &ir(&one(0, body.clone())).unwrap()[0].1;
        let grow = std::mem::offset_of!(Context, grow);
        let asked = text.matches(&format!("v0+{grow}\n")).count();
        assert_eq!(asked, times, "{body:?}\n{text}");
    }
}
