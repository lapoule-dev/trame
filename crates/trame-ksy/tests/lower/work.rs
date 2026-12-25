//! The work of a lowering: what bounds it, and what is written once.
//!
//! A description can say in a few lines what a plan would write as a power of
//! their number. Conditions that follow one another, each the else side of
//! the one before, are written once each. What is still written out at each
//! place that names it is counted, in steps, and a lowering that would pass
//! its bound is refused by name.
//!
//! Every lowering here runs apart and is given a time: a test ends on its
//! own, whatever the lowering does.

use std::collections::BTreeSet;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;
use std::{panic, thread};

use trame_core::lower::{Lowered, MAX_TRY, MAX_WORK, lower_counted};
use trame_core::plan::Op;
use trame_ksy::import::import;
use trame_testing::lowering::{library, numbered, rule, shows, spans, unread};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

/// How long a lowering may take before it is said not to end: several times
/// what the one that takes all its steps takes on a busy machine.
const LIMIT: Duration = Duration::from_secs(300);

/// What lowering a description gives, and the steps it took. It runs apart,
/// and is left behind if it has not ended in time.
fn lower_in_time(source: &str) -> (Result<Lowered, Vec<String>>, usize) {
    let library = library(source);
    let (done, found) = mpsc::channel();
    let apart = thread::spawn(move || drop(done.send(lower_counted(&library))));
    match found.recv_timeout(LIMIT) {
        Ok((lowered, steps)) => (
            lowered.map_err(|refused| refused.iter().map(ToString::to_string).collect()),
            steps,
        ),
        Err(RecvTimeoutError::Timeout) => panic!("the lowering has not ended after {LIMIT:?}"),
        // It panicked, and so does the test.
        Err(RecvTimeoutError::Disconnected) => panic::resume_unwind(apart.join().unwrap_err()),
    }
}

fn lowered(source: &str) -> Lowered {
    lower_in_time(source)
        .0
        .unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

/// The steps that lowering a description takes.
fn steps(source: &str) -> usize {
    lower_in_time(source).1
}

/// The slots that the rule of the first type fills up to its last field:
/// what is worked out after it is recorded, and nothing is read by it.
fn slots(source: &str) -> usize {
    let lowered = lowered(source);
    let Op::Seq(ops) = &rule(&lowered, "t").body else {
        panic!("one operation");
    };
    let last = ops.iter().rposition(|op| matches!(op, Op::Field { .. }));
    let mut filled = BTreeSet::new();
    for op in &ops[..=last.unwrap()] {
        op.each(&mut |op| {
            if let Op::Let { slot, .. }
            | Op::Prim {
                into: Some(slot), ..
            } = op
            {
                filled.insert(*slot);
            }
        });
    }
    filled.len()
}

/// One type that reads a byte `n`, then as many bytes as this expression
/// says.
fn sized(size: &str) -> String {
    format!("meta: {{id: t}}\nseq: [{{id: n, type: u1}}, {{id: x, size: '{size}'}}]\n")
}

/// Holds that `size(n)` bytes are read after each first byte `n`, and nothing
/// when one of them is missing.
#[track_caller]
fn reads(source: &str, size: impl Fn(usize) -> usize) {
    let plan = lowered(source).plan;
    assert_eq!(plan.check(), Ok(()), "{source}");
    for n in 0..=255 {
        let end = 1 + size(n);
        let input = [&[n as u8][..], &vec![b'x'; end]].concat();
        let expected = format!("{end}: t/n 0..1, t/x 1..{end}");
        assert_eq!(spans(&plan, &input), expected, "{source}: {n}");
        if end > 1 {
            assert_eq!(spans(&plan, &input[..end - 1]), "no match", "{source}: {n}");
        }
    }
}

/// `count` conditions, each the else side of the one before, of which the one
/// at `n` is of the value one further: `n == from ? 1 : n == from + 1 ? 2 : ... : last`.
fn else_ifs(from: usize, count: usize, last: usize) -> String {
    let ifs = (0..count).map(|at| format!("n == {} ? {} : ", from + at, at + 1));
    ifs.collect::<String>() + &last.to_string()
}

/// The most conditions that follow one another in an expression that is read:
/// each nests the expression two deeper, and one that nests more than
/// sixty-four deep is not read.
const MOST: usize = 31;

#[test]
fn conditions_that_follow_one_another_are_lowered_whatever_their_number() {
    // Eight were a plan of a few thousand numbers, and thirty one of as many
    // thousand millions: each doubled what the next ones took.
    for count in [1, 2, 8, MOST] {
        reads(&sized(&else_ifs(1, count, count + 2)), |n| {
            if (1..=count).contains(&n) {
                n
            } else {
                count + 2
            }
        });
    }
    assert!(import(&sized(&else_ifs(1, MOST + 1, 0))).is_err());
    // Each side of each condition is a chain of conditions. The first one
    // says other than 9: the last one is the length.
    let chain = |from| format!("({})", else_ifs(from, 12, 9));
    let nested = format!("{} == 9 ? {} : {}", chain(0), chain(20), chain(40));
    reads(&sized(&nested), |n| {
        if (20..32).contains(&n) { n - 19 } else { 9 }
    });

    // Each condition more is as much more of the plan, whether it is the else
    // side of the one before or its condition, and as many steps more.
    let weight = |size: &str| format!("{:?}", lowered(&sized(size)).plan).len();
    let after = [8, 16, MOST].map(|count| weight(&else_ifs(1, count, 0)));
    assert!(
        after[1] < 2 * after[0] && after[2] < 2 * after[1],
        "{after:?}"
    );
    let within = [5, 10, 15].map(|count| {
        let cond = (0..count).fold("n == 1".to_string(), |cond, at| {
            format!("({cond} ? n == {} : n == {})", at + 2, at + 3)
        });
        weight(&format!("{cond} ? 1 : 2"))
    });
    assert!(
        within[1] < 2 * within[0] && within[2] < 2 * within[1],
        "{within:?}"
    );
    let taken = [3, 2, 1, 0].map(|less| steps(&sized(&else_ifs(1, MOST - less, 0))));
    let more = taken[1] - taken[0];
    assert_eq!([taken[2] - taken[1], taken[3] - taken[2]], [more, more]);
    assert!(taken[3] < 2000, "{taken:?}");
}

#[test]
fn a_conditional_is_the_same_number_whichever_side_is_the_heavy_one() {
    // The else side is a number, a sum as heavy as the condition, a heavier
    // one; then the same on the other side, and in the condition.
    shows(
        &sized("$"),
        "00 | 03 | 04 | 0c | 10 | 6e | ff",
        "
        n == 3 ? 2 : 5 => 5 2 5 5 5 5 5
        n == 3 ? 2 : n + 1 => 1 2 5 13 17 111 256
        n == 3 ? 2 : n + 1 + 1 => 2 2 6 14 18 112 257
        n == 3 ? 2 : (n & 3) * 5 + (n >> 6) + 1 => 1 2 1 1 1 12 19
        n != 3 ? n + 1 + 1 : 2 => 2 2 6 14 18 112 257
        (n & 1) + (n & 2) + (n & 4) == 7 ? 2 : n => 0 3 4 12 16 110 2
        (n > 9 ? n < 20 : n == 4) ? (n > 15 ? 1 : 2) : (n > 100 ? n - 100 : 3) => 3 3 2 2 1 10 155
        n == 0 ? 0 : (n == 1 ? 7 : n == 2 ? 6 : 5) + (n == 3 ? 1 : n == 4 ? 2 : n & 1) => 0 6 7 5 5 5 6
        ",
    );
    // Nothing in a plan says that a condition is 0 or 1. With a number in its
    // place, a conditional whose else side is the heavy one is what it is
    // with the same else side written as one number.
    let [heavy, light] =
        ["n ? 10 : 2 + 1 + 1", "n ? 10 : 4"].map(|size| lowered(&sized(size)).plan);
    assert_ne!(format!("{heavy:?}").len(), format!("{light:?}").len());
    let read = |plan| {
        let each = (0..=255).map(|n| spans(plan, &[&[n][..], &[b'x'; 2048]].concat()));
        each.collect::<Vec<_>>()
    };
    let mut lengths = read(&heavy);
    assert_eq!(lengths, read(&light));
    lengths.dedup();
    assert_eq!(lengths.len(), 256);
}

/// Each value is the next one five times over: five times as many numbers to
/// write it out.
const FIVE: &str = "V + V + V + V + V";
/// Each value is the next one, named three times and five.
const SAME: &str = "V + V - V";
const XOR: &str = "V ^ V ^ V ^ V ^ V";
/// Each value names the next one four times and divides by it: nothing is
/// there to work out where the next one is zero, so it is written out at each
/// place, and is 2 wherever `n` is not zero.
const DIVIDED: &str = "V / V + V / V";

/// The instances `v0` to `v{length - 1}`, each written as `shape` with the
/// next one for `V`, and the field `n` in the last.
fn values(length: usize, shape: &str) -> String {
    let one = format!("  v#: {{value: '{}'}}\n", shape.replace('V', "v#+"));
    numbered(0..length, "", &one).replace(&format!("v{length}"), "n")
}

/// A field whose length is the first of a chain of [`values`].
fn chain(length: usize, shape: &str) -> String {
    format!("{}instances:\n{}", sized("v0"), values(length, shape))
}

/// `count` instances read at the start of the file, each of a length that is
/// the first of a chain of [`values`], after one field.
fn placed(count: usize, length: usize, shape: &str) -> String {
    let at = numbered(0..count, "", "  at#: {pos: 0, size: v0}\n");
    format!(
        "meta: {{id: t}}\nseq: [{{id: n, type: u1}}]\ninstances:\n{}{at}",
        values(length, shape)
    )
}

#[tag(slow)]
#[test]
fn what_is_past_the_bound_is_refused_by_name_or_left_unread() {
    // A try may take an eighth of what a lowering may.
    assert_eq!((MAX_WORK, MAX_TRY * 8), (1 << 22, MAX_WORK));
    let one_try = "work/more than 524288 steps in one try";
    let in_all = "work/more than 4194304 steps in all";
    // Twelve values, each the next four times over: 4^12 times the field. It
    // takes the steps of one try, and no more.
    let (refused, steps) = lower_in_time(&chain(12, DIVIDED));
    assert_eq!(
        (refused.unwrap_err(), steps),
        (vec![format!("t/x: {one_try}")], MAX_TRY)
    );
    // Each instance takes a whole try alone, and so do they together and by
    // halves: eight tries take all a lowering may, and the instances that
    // were not tried by then are left unread without a try. The field is
    // read.
    let count = 12;
    let (lowered, steps) = lower_in_time(&placed(count, 12, DIVIDED));
    let lowered = lowered.unwrap();
    let unread = unread(&lowered);
    let why = |why: &str| unread.iter().filter(|one| one.ends_with(why)).count();
    let (alone, untried) = (why(one_try), why(in_all));
    assert_eq!(
        (unread.len(), alone + untried),
        (count, count),
        "{unread:?}"
    );
    assert!(alone > 0 && untried > 0, "{unread:?}");
    assert_eq!(steps, MAX_WORK);
    assert_eq!(spans(&lowered.plan, b"\x02xx"), "1: t/n 0..1");
}

#[test]
fn a_chain_of_values_is_lowered_whatever_its_length() {
    // Each value names the next several times and is the same number: the
    // first one is the field, however long the chain. An expression is
    // followed sixty-four deep through the values it names.
    let refused = |source: &str| lower_in_time(source).0.err();
    let deep = Some(vec!["t/x: expr/nested more than 64 deep".to_string()]);
    for (shape, most) in [(SAME, 21), (XOR, 12)] {
        for length in [1, 4, 5, most] {
            reads(&chain(length, shape), |n| n);
        }
        assert_eq!(refused(&chain(most + 1, shape)), deep, "{shape}");
    }
    assert_eq!(refused(&chain(13, FIVE)), deep);
    // Four values, each the next five times over, are 625 times the field,
    // and twelve 5^12 times: nothing where it is 0, and more than any file
    // elsewhere.
    let plan = |source: &str| lowered(source).plan;
    let four = plan(&chain(4, FIVE));
    let input = [&[1][..], &[b'x'; 625]].concat();
    assert_eq!(spans(&four, &input), "626: t/n 0..1, t/x 1..626");
    assert_eq!(spans(&four, &input[..625]), "no match");
    let twelve = plan(&chain(12, FIVE));
    assert_eq!(
        [0, 1].map(|n| spans(&twelve, &[n, 9])),
        ["1: t/n 0..1, t/x 1..1", "no match"]
    );
    // Values that are written out at each place: 2 where the field is not
    // zero, and nothing to read where it is.
    let divided = plan(&chain(4, DIVIDED));
    assert_eq!(
        [0, 1, 255].map(|n| spans(&divided, &[n, 0, 0])),
        ["no match", "3: t/n 0..1, t/x 1..3", "3: t/n 0..1, t/x 1..3"]
    );

    // A value is kept at each fourth of those that name the next five times,
    // and at each fifth of those that name it three times: as many values
    // more are then as many steps more, and a slot. One value fewer than the
    // first that is kept: the field alone.
    for (shape, each) in [(FIVE, 4), (XOR, 4), (SAME, 5)] {
        let taken = [1, 2, 3].map(|times| steps(&chain(times * each, shape)));
        assert_eq!(taken[1] - taken[0], taken[2] - taken[1], "{shape}");
        assert!(taken[2] < 20_000, "{shape}: {taken:?}");
        let kept = [each - 1, each, 2 * each, 3 * each].map(|length| slots(&chain(length, shape)));
        assert_eq!(kept, [1, 2, 3, 4], "{shape}");
    }
}

/// An instance that is refused takes more tries, to find which one it is.
/// The others are read as if it were not there.
#[test]
fn an_instance_that_is_refused_takes_tries_and_changes_no_other() {
    let with = |refused: &str| {
        let read = numbered(0..8, ", ", "i#: {pos: '# + n', type: u1}");
        let text = format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}], instances: {{{read}{refused}}}}}"
        );
        (steps(&text), spans(&lowered(&text).plan, &[1; 9]))
    };
    let ((one, all), (several, others)) = (with(""), with(", z: {pos: 0, size: 'z.size'}"));
    assert_eq!(all, others);
    assert!(several > one, "{several} {one}");
}

#[test]
fn a_step_is_counted_for_each_thing_that_is_looked_at_or_written() {
    // The rule and each of its fields. A type that a field reads is a rule
    // more, and its field a field more.
    let fields = |count: usize| numbered(0..count, ", ", "{id: 'f#', type: u1}");
    let of = |count: usize| steps(&format!("{{meta: {{id: t}}, seq: [{}]}}", fields(count)));
    assert_eq!([1, 2, 3, 40].map(of), [2, 3, 4, 41]);
    assert_eq!(
        steps("{meta: {id: t}, seq: [{id: a, type: s}], types: {s: {seq: [{id: b, type: u1}]}}}"),
        4
    );
    // Each expression and each number written, all of it twice, since the
    // plan is written again once the first writing has found that `n` is to
    // be kept: `(rule and two fields + ...) x 2`.
    table(
        "
        n => (3 + 2) x 2
        # Two expressions more, and a number for each: `1`, and the sum.
        n + 1 => (3 + 6) x 2
        n + 1 + 1 => (3 + 10) x 2
        # The condition is six steps and each side two; the conditional is one,
        # and four for the numbers that join them.
        n == 1 ? 2 : 3 => (3 + 15) x 2
        # An else side of two numbers more is four steps more, as anywhere, and
        # two for the second time it is written: it is no heavier than the
        # condition. On the other side they are written once.
        n == 1 ? 2 : n + 1 => (3 + 21) x 2
        n == 1 ? n + 1 : 3 => (3 + 19) x 2
        # A heavier else side is written once, and the condition twice: eight
        # numbers join them, however heavy it is.
        n == 1 ? 2 : n + 1 + 1 => (3 + 27) x 2
        n == 1 ? 2 : n + 1 + 1 + 1 => (3 + 31) x 2
        ",
        |cells| {
            let taken = steps(&sized(cells[0]));
            assert_eq!(taken % 2, 0);
            format!("(3 + {}) x 2", taken / 2 - 3)
        },
    );
    // The instances are read in one try, which writes the plan twice. An
    // instance is 12 steps there, one of them each time it is read, and one
    // more each time it finds where its stream starts among what the rule is
    // given: the first one read asks for it, and has nothing to compare it
    // with.
    assert_eq!(
        [1, 2, 3].map(|count| steps(&placed(count, 1, "V"))),
        [19, 33, 47]
    );
    // A chain one value longer is four times the numbers: the steps say what
    // the plan costs, where the description is a line longer.
    assert_eq!(
        [2, 3, 4, 5].map(|length| steps(&chain(length, DIVIDED))),
        [140, 556, 2220, 8876]
    );
}

#[test]
fn a_step_is_counted_for_each_value_that_one_handed_is_compared_with() {
    // A structure that takes `count` values of the one that holds it, and
    // names each `times` times.
    let handed = |count: usize, times: usize| {
        let given = numbered(0..count, "", "{id: 'a#', type: u1}, ");
        let named = numbered(0..count, "", "{size: _root.a#}, ");
        steps(&format!(
            "{{meta: {{id: t}}, seq: [{given}{{id: inner, type: s}}], types: {{s: {{seq: [{}]}}}}}}",
            named.repeat(times)
        ))
    };
    // The plan is written three times. A value more is 18 steps whatever
    // their number. The first time, the structure asks for it, and compares
    // it with the others: `count - 1` steps. Each of the two other times, it
    // finds it among those it is given, after `count` of them, and the
    // structure that holds it hands it: a step, and one for each of those
    // handed before it. Named once more, it is a field more, 3 steps each
    // time, and is found once more each time.
    for count in 2..=6 {
        let more = |times| handed(count, times) - handed(count - 1, times);
        let once = 18 + (count - 1) + 4 * count;
        assert_eq!([more(1), more(2)], [once, once + 9 + 3 * count], "{count}");
    }
    // A value that divides is handed with whether it is there, which is
    // looked for as the value is and found where it is: after one comparison
    // when the value was handed first, after two when it was the second. One
    // that is always there is handed alone, in whichever order.
    let taken = |q: &str| {
        ["q}, {size: _root.a1", "a1}, {size: _root.q"].map(|named| {
            steps(&format!(
                "{{meta: {{id: t}}, seq: [{{id: a0, type: u1}}, {{id: a1, type: u1}}, {{id: inner, type: s}}], instances: {{q: {{value: '{q}'}}}}, types: {{s: {{seq: [{{size: _root.{named}}}]}}}}}}"
            ))
        })
    };
    assert_eq!(taken("8 / a0"), [83, 84]);
    let [first, last] = taken("a0 + 1");
    assert_eq!(first, last);
}

/// `count` times this, as a sum that nests no deeper than it must.
fn sum(of: &str, count: usize) -> String {
    match count {
        1 => of.to_string(),
        _ => format!("({} + {})", sum(of, count / 2), sum(of, count - count / 2)),
    }
}

/// A description with, for each `HEAVY(n)` in it, a value of 259 numbers, the
/// lightest that is kept: 65 times the low two bits of `n`.
fn heavy(source: &str) -> String {
    let mut out = source.replace("HEAVY(6 / n)", &sum("(6 / n)", 65));
    for name in ["n", "m", "x", "_io.pos"] {
        out = out.replace(
            &format!("HEAVY({name})"),
            &sum(&format!("({name} & 3)"), 65),
        );
    }
    out
}

#[test]
fn a_value_is_kept_from_256_numbers_on() {
    // Each term is three numbers, and a sum joins them: 64 terms are 255
    // numbers, written out where they are named, and 65 are 259.
    for (terms, kept) in [(1, 1), (64, 1), (65, 2), (66, 2)] {
        let source = format!(
            "{}instances:\n  w: {{value: '{}'}}\n",
            sized("w"),
            sum("(n & 3)", terms)
        );
        assert_eq!(slots(&source), kept, "{terms}");
        reads(&source, |n| terms * (n & 3));
    }
    let two = "{meta: {id: t}, seq: [{id: n, type: u1}, {id: x, size: w}, {id: y, size: w}], instances: {w: {value: 'HEAVY(n)'}}}";
    assert_eq!(slots(&heavy(two)), 2);
}

/// Holds where each field is: `description => first bytes => places`, eight
/// hundred bytes following the first ones.
#[track_caller]
fn finds(source: &str, lines: &str) {
    table(lines, |cells| {
        let plan = lowered(&heavy(&source.replace('$', cells[0]))).plan;
        spans(&plan, &[&bytes(cells[1])[..], &[b'x'; 800]].concat())
    });
}

#[test]
fn a_value_that_is_kept_is_the_same_wherever_it_is_named() {
    finds(
        "{meta: {id: t}, seq: [{id: n, type: u1}$}\n",
        "
        # Two fields name it: it is worked out before the first, once.
        , {id: x, size: w}, {id: y, size: w}], instances: {w: {value: 'HEAVY(n)'}} => 00 => 1: t/n 0..1, t/x 1..1, t/y 1..1
        => 01 => 131: t/n 0..1, t/x 1..66, t/y 66..131
        => 07 => 391: t/n 0..1, t/x 1..196, t/y 196..391
        # The first field that names it is not read: the next one finds it.
        , {id: x, size: w, if: n > 200}, {id: y, size: w}], instances: {w: {value: 'HEAVY(n)'}} => 01 => 66: t/n 0..1, t/y 1..66
        => c9 => 131: t/n 0..1, t/x 1..66, t/y 66..131
        # A condition, a number of elements and a length name it.
        , {id: x, size: w - 64, if: w == 65, repeat: expr, repeat-expr: w - 63}], instances: {w: {value: 'HEAVY(n)'}} => 02 => 1: t/n 0..1
        => 01 => 3: t/n 0..1, t/x 1..3, t/x 1..2, t/x 2..3
        # An instance read at a position names it first, and another after.
        ], instances: {w: {value: 'HEAVY(n)'}, at: {pos: w - 64, size: w}, next: {pos: 1, size: w}} => 01 => 1: t/n 0..1, t/at 1..66, t/next 1..66
        => 03 => 1: t/n 0..1, t/at 131..326, t/next 1..196
        # The value is given back, worked out where the rule of its type ends:
        # nothing is put before a field there.
        , {id: h, type: header}, {id: x, size: h.w}], types: {header: {seq: [{id: n, type: u1}], instances: {w: {value: 'HEAVY(n)'}}}}
          => 0002 => 132: t/n 0..1, t/h 1..2, t::header/n 1..2, t/x 2..132
        => 0000 => 2: t/n 0..1, t/h 1..2, t::header/n 1..2, t/x 2..2
        ",
    );
}

#[test]
fn a_value_is_written_out_where_keeping_it_would_be_another_number() {
    finds(
        "{meta: {id: t}, seq: [{id: n, type: u1}$}\n",
        "
        # What is checked of a field names the field: a value of it cannot be
        # worked out before the field is read.
        , {id: x, type: u1, valid: {expr: own == 130}}], instances: {own: {value: 'HEAVY(x)'}} => 0002 => 2: t/n 0..1, t/x 1..2
        => 0206 => 2: t/n 0..1, t/x 1..2
        => 0201 => no match
        # One that depends on where the stream is, named by the bytes of an
        # instance: it is asked for in its turn, before the plan goes there.
        ], instances: {p: {value: 'HEAVY(_io.pos)'}, at: {pos: 6, size: p}} => 00 => 1: t/n 0..1, t/at 6..71
        # One that divides by what may be zero is worked out only where it is
        # used: a file in which the field is not read matches.
        , {id: x, size: d, if: n != 0}], instances: {d: {value: 'HEAVY(6 / n)'}} => 00 => 1: t/n 0..1
        => 01 => 391: t/n 0..1, t/x 1..391
        => 04 => 66: t/n 0..1, t/x 1..66
        => 07 => 1: t/n 0..1, t/x 1..1
        # One that names an element of an array: the element is read again
        # before the field that names the value.
        , {id: arr, type: u1, repeat: expr, repeat-expr: 2}, {id: x, size: w}, {id: y, size: w}], instances: {w: {value: '(arr[1] & 3) + HEAVY(n)'}}
          => 000703 => 9: t/n 0..1, t/arr 1..3, t/x 3..6, t/y 6..9
        => 010702 => 137: t/n 0..1, t/arr 1..3, t/x 3..70, t/y 70..137
        # Two structures have a heavy value of the same name. The one that holds
        # the other names both, then the one that is held: each is its own.
        , {id: in, type: s}, {id: x, size: in.w}, {id: y, size: w}], instances: {w: {value: 'HEAVY(n)'}}, types: {s: {seq: [{id: m, type: u1}], instances: {w: {value: 'HEAVY(m)'}}}}
          => 0102 => 197: t/n 0..1, t/in 1..2, t::s/m 1..2, t/x 2..132, t/y 132..197
        => 0300 => 197: t/n 0..1, t/in 1..2, t::s/m 1..2, t/x 2..2, t/y 2..197
        , {id: in, type: s}, {id: y, size: w}], instances: {w: {value: 'HEAVY(n)'}},
            types: {s: {seq: [{id: m, type: u1}, {id: x, size: _root.w}, {id: z, size: w}], instances: {w: {value: 'HEAVY(m)'}}}}
          => 0102 => 262: t/n 0..1, t/in 1..197, t::s/m 1..2, t::s/x 2..67, t::s/z 67..197, t/y 197..262
        => 0003 => 197: t/n 0..1, t/in 1..197, t::s/m 1..2, t::s/x 2..2, t::s/z 2..197, t/y 197..197
        ",
    );
}
