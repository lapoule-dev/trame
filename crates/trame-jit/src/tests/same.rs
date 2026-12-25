//! `Op::Open` and `Op::Again`: compiled code finds what is being read where
//! the reference engine does.

use super::*;
use trame_testing::drawn::drawn;
use trame_testing::tag;

fn nothing() -> Op {
    seq([])
}

/// The fields that both engines find, each with how many bytes it covers.
fn found(plan: &Plan, input: &[u8]) -> Vec<(u32, u64)> {
    found_by(plan, &Program::compile(plan).unwrap(), input)
}

fn found_by(plan: &Plan, program: &Program, input: &[u8]) -> Vec<(u32, u64)> {
    let most = most_steps(input.len());
    let what = || format!("{input:?}\n{plan:?}");
    let answer = agree_within(plan, program, input, most, &what).0;
    let spans = answer.unwrap().expect("no match").spans;
    let one = |span: &Span| (span.field, span.end - span.start);
    spans.iter().map(one).collect()
}

/// A node is a byte: where the next one is. A node that is being read is
/// not read again: `b` covers as many bytes as the number that is found.
/// `rule` is the rule of a node, which is as many slots wide.
fn node(rule: usize, slots: usize) -> (usize, usize, Op) {
    let told = at(0, slot(1), field(1, skip(Num::Left)));
    let next = choice([
        seq([again(rule, [], 1), told, skip(Num::Left)]),
        field(0, call(rule, [])),
    ]);
    let there = choice([at(slot(0), Num::Pos + Num::Left, next), nothing()]);
    let body = seq([keep(Prim::U8, 0), there, skip(Num::Left)]);
    (0, slots, open(rule, [], body))
}

#[tag(drawn)]
#[test]
fn compiled_code_follows_nodes_until_one_that_is_being_read() {
    let plan = rules(vec![(0, 0, field(0, call(1, []))), node(1, 2)]);
    let program = Program::compile(&plan).unwrap();
    let (ends, comes_back) = (Cell::new(0), Cell::new(0));
    drawn(300, 40, |c| {
        let len = 1 + c.below(38);
        let input: Vec<u8> = (0..len).map(|_| c.below(len + 1) as u8).collect();
        // The same by hand: the nodes met, and the first met twice.
        let (mut met, mut at) = (Vec::new(), 0);
        let again = loop {
            if let Some(before) = met.iter().position(|&node| node == at) {
                break Some(before);
            }
            let Some(next) = input.get(at) else {
                break None;
            };
            met.push(at);
            at = usize::from(*next);
        };
        let mut expected: Vec<u32> = met.iter().map(|_| 0).collect();
        // A node starts once its own field is there.
        let number = again.map(|before| before as u64 + 1);
        expected.extend(number.map(|_| 1));
        let fields = found_by(&plan, &program, &input);
        let names: Vec<u32> = fields.iter().map(|field| field.0).collect();
        assert_eq!(names, expected, "{input:?}");
        match number {
            Some(number) => assert_eq!(fields.last(), Some(&(1, number))),
            None => ends.set(ends.get() + 1),
        }
        comes_back.set(comes_back.get() + usize::from(number.is_some()));
    });
    let (ends, comes_back) = (ends.get(), comes_back.get());
    assert!(ends > 50 && comes_back > 50, "{ends} {comes_back}");
}

#[test]
fn rules_that_share_their_code_do_not_read_the_same() {
    // Two rules of nodes, one shape: rule 1 goes on in rule 2, on its own
    // place, and that is another reading.
    let ask = |rule: usize| choice([again(rule, [], 0), field(2, nothing())]);
    let body = |rule: usize, other: usize| open(rule, [], seq([ask(rule), ask(other)]));
    let plan = rules(vec![
        (0, 0, seq([call(1, []), call(2, [])])),
        (0, 1, body(1, 2)),
        (0, 1, body(2, 1)),
    ]);
    let units = plan.units();
    assert_eq!(units[1].key, units[2].key);
    assert_ne!(units[1].calls, units[2].calls);
    // Each finds itself and not the other.
    assert_eq!(found(&plan, b""), [(2, 0), (2, 0)]);
}

#[test]
fn what_is_over_is_forgotten_however_it_ended() {
    let marks = [2, 2, 2, 2].map(|mark| field(mark, nothing()));
    let asked = || {
        choice([
            seq([again(1, [num(4)], 0), field(1, nothing())]),
            field(0, nothing()),
        ])
    };
    let last = || times(1 << 40, nothing());
    for (body, first) in [
        (nothing(), call(1, [])),
        (fail(), choice([call(1, []), nothing()])),
        (fail(), not(call(1, []))),
        (last(), tried([call(1, [])], marks.clone())),
        (call(2, []), tried([call(1, [])], marks.clone())),
        // Two of them, and one that stays.
        (
            call(2, []),
            tried([choice([again(1, [num(4)], 0), call(1, [])])], marks),
        ),
    ] {
        let whole = |body: Op| open(1, [num(4)], body);
        let list = rules(vec![
            (0, 1, seq([first, asked()])),
            (0, 1, whole(body)),
            (0, 1, open(1, [num(4)], seq([asked(), last()]))),
        ]);
        let last = found(&list, b"ab").pop();
        assert_eq!(last, Some((0, 0)), "{list:?}");
    }
    // What is around is still being read when what is inside is given up.
    let marks = [2, 2, 2, 2].map(|mark| field(mark, nothing()));
    let inside = seq([field(0, nothing()), tried([call(2, [])], marks), asked()]);
    let list = rules(vec![
        (0, 0, call(1, [])),
        (0, 1, open(1, [num(4)], inside)),
        (0, 0, open(1, [num(5)], last())),
    ]);
    assert_eq!(found(&list, b""), [(0, 0), (2, 0), (1, 0)]);
}

#[test]
fn the_deepest_list_is_kept_and_looked_through() {
    // As many as a run may be deep, in the stack of an ordinary thread.
    let marks = || [2, 2, 2, 2].map(|mark| field(mark, nothing()));
    for slots in [1, 16, 17, 256] {
        let next = seq([
            not(again(0, [slot(0) + 1], 0)),
            tried([call(1, [slot(0) + 1])], marks()),
        ]);
        let plan = rules(vec![
            (0, 1, call(1, [num(0)])),
            (1, slots, open(1, [slot(0)], next)),
        ]);
        let run = move || found(&plan, b"");
        let fields = std::thread::spawn(run).join().unwrap();
        assert_eq!(fields, [(2, 0)]);
    }
}

#[test]
fn asking_past_the_last_step_leaves_none_for_what_is_tried_next() {
    // Forty nodes, the last of which asks for one that is not there: it
    // takes three steps, and may have one or two.
    let marks = || [2, 2, 2, 2].map(|mark| field(mark, nothing()));
    let one = || tried([times(1, field(0, nothing()))], marks());
    let last = seq([
        tried([again(0, [num(1)], 0), nothing()], marks()),
        one(),
        one(),
        one(),
    ]);
    let next = switch_or(slot(0), [case(39, last)], call(1, [slot(0) + 1]));
    let plan = rules(vec![
        (0, 0, tried([call(1, [num(0)])], marks())),
        (1, 1, open(1, [slot(0)], next)),
    ]);
    let program = Program::compile(&plan).unwrap();
    let what = || format!("{plan:?}");
    let left_out = |most: u64| {
        let answer = agree_within(&plan, &program, b"", most, &what).0;
        let spans = answer.unwrap().expect("no match").spans;
        spans.iter().filter(|span| span.field == 2).count()
    };
    // The nodes take a step each, and without that all of it is left out.
    let counts: Vec<usize> = (38..=47).map(left_out).collect();
    assert_eq!(counts, [1, 1, 4, 4, 4, 3, 2, 1, 0, 0]);
}
