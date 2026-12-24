//! What holds of every plan, on plans and inputs drawn at random: compiled
//! code gives the answer of the reference engine, with its steps, and a rule
//! has one code wherever it stands and however it came.

use std::cell::RefCell;

use trame_core::plan::{Left, Ready, Stream};
use trame_testing::drawn::drawn;
use trame_testing::plans::{self, AGAIN, Kind, PAST};

use super::store::Dir;
use super::*;
use trame_testing::tag;

/// The most steps of a run: fewer than there are by default, which many of
/// the plans drawn would take.
const MOST: u64 = 5000;

/// How often each of these happened. A property that holds of nothing is
/// worth nothing.
struct Seen<const N: usize> {
    of: [&'static str; N],
    times: [Cell<usize>; N],
}

impl<const N: usize> Seen<N> {
    fn new(of: [&'static str; N]) -> Seen<N> {
        let times = std::array::from_fn(|_| Cell::new(0));
        Seen { of, times }
    }

    fn add(&self, of: &str, holds: bool) {
        if let Some(at) = self.of.iter().position(|one| *one == of) {
            self.times[at].set(self.times[at].get() + usize::from(holds));
        }
    }

    /// Each happened once in so many of these at least.
    fn enough(&self, all: usize, once_in: [usize; N]) {
        let times = self.times.each_ref().map(Cell::get);
        let enough = times.iter().zip(once_in).all(|(n, once)| n * once >= all);
        assert!(enough, "{:?} {times:?} of {all}", self.of);
    }
}

/// Whether a field was found from inside a stream in one that comes before
/// it, which is what only a place reads.
fn crossed(parsed: &Parsed, len: usize) -> bool {
    let stream = |address: u64| match address <= len as u64 {
        true => 0,
        false => parsed.streams.partition_point(|one| one.start <= address),
    };
    let mut open: Vec<(usize, usize)> = Vec::new();
    for (index, span) in parsed.spans.iter().enumerate() {
        while open.pop_if(|(end, _)| *end <= index).is_some() {}
        let own = stream(span.start);
        if open.last().is_some_and(|(_, held)| own < *held) {
            return true;
        }
        open.push((index + 1 + span.inside as usize, own));
    }
    false
}

/// Both engines give the same answer with the same steps on plans that have
/// these kinds of operations among others: with the usual bound, with the
/// steps a run took and with one fewer, and inside another run.
fn agree_on<const N: usize>(kinds: &[Kind], of: [(&'static str, usize); N]) {
    const CASES: u32 = 300;
    let functions = plans::functions();
    let seen = Seen::new(of.map(|(of, _)| of));
    drawn(CASES, 500, |c| {
        // How much is left to a run inside another, for each input.
        let left = |c: &mut Choices| Left {
            steps: c.pick(&[60, 2, 9, 2000]),
            levels: 12 + c.below(40),
        };
        let inputs = [(); 4].map(|()| (plans::input(c), left(c)));
        let plan = plans::plan_of(c, kinds);
        assert_eq!(plan.check(), Ok(()), "{plan:?}");
        let program = Program::compile(&plan).unwrap();
        let program = program.with_functions(functions.clone());
        let ready = Ready::new(plan.clone()).unwrap();
        for (input, left) in &inputs {
            let what = || format!("{plan:?}\non {input:?}, {left:?}");
            let agree = |most| agree_with((&plan, &program), input, most, &functions, &what);
            let (answer, steps) = agree(MOST);
            let (exact, _) = agree(steps);
            let most = steps - 1;
            let (fewer, _) = agree(most);
            // Bytes that would be too many end a run as steps do.
            let gives_up = matches!(
                answer,
                Err(Error::TooManySteps { .. } | Error::TooMuchDecoded { .. })
            );
            if !plans::goes_on(&plan) {
                assert_eq!(fewer, Err(Error::TooManySteps { most }), "{}", what());
                assert!(gives_up || exact == answer, "{}", what());
            }
            let (mut taken, mut also) = (*left, *left);
            let (inside, _) = ready.run_inside(input, &functions, &mut taken);
            let compiled = program.run_inside(input, &mut also);
            assert_eq!((&compiled, also), (&inside, taken), "{}", what());

            for answer in [answer, inside] {
                let parsed = match &answer {
                    Ok(Some(parsed)) => parsed,
                    Ok(None) => {
                        seen.add("failed", true);
                        continue;
                    }
                    Err(error) => {
                        seen.add("ended", true);
                        seen.add("broken", matches!(error, Error::Function(_)));
                        continue;
                    }
                };
                assert!(parsed.end > 0 || !plan.moves()[0], "{}", what());
                let has = |field| parsed.spans.iter().any(|span| span.field == field);
                let there = |span: &Span| span.start > input.len() as u64;
                seen.add("matched", true);
                seen.add("decoded", !parsed.streams.is_empty());
                seen.add("made", parsed.streams.iter().any(Stream::is_made));
                seen.add("read there", parsed.spans.iter().any(there));
                seen.add("crossed", crossed(parsed, input.len()));
                seen.add("past", has(PAST));
                seen.add("again", has(AGAIN));
            }
        }
    });
    seen.enough(CASES as usize, of.map(|(_, once_in)| once_in));
}

#[tag(drawn)]
#[test]
fn both_engines_agree_on_plans_of_every_kind() {
    let kinds = [Kind::Seq, Kind::Field, Kind::Seq, Kind::Field];
    agree_on(&kinds, [("matched", 1), ("failed", 1), ("ended", 10)]);
}

#[tag(drawn)]
#[test]
fn both_engines_agree_on_plans_that_go_from_stream_to_stream() {
    let kinds = [Kind::Decode, Kind::At, Kind::Make, Kind::Decode, Kind::At];
    let of = [
        ("decoded", 2),
        ("made", 10),
        ("read there", 5),
        ("crossed", 50),
    ];
    agree_on(&kinds, of);
}

#[tag(drawn)]
#[test]
fn both_engines_agree_on_plans_that_go_past_a_bound_or_come_back() {
    let kinds = [Kind::Call, Kind::Tried, Kind::Again, Kind::Times];
    agree_on(&kinds, [("matched", 1), ("past", 10), ("again", 10)]);
}

#[tag(drawn)]
#[test]
fn both_engines_agree_on_plans_that_name_what_they_do_not_hold() {
    let kinds = [Kind::Function, Kind::Type, Kind::Seq];
    agree_on(&kinds, [("decoded", 2), ("broken", 10)]);
}

/// The same rules in another order, their fields numbered otherwise.
pub(super) fn shuffled(plan: &Plan, c: &mut Choices) -> Plan {
    // The first rule stays the first: it is where a plan starts.
    let mut order: Vec<usize> = (0..plan.rules.len()).collect();
    for index in (2..order.len()).rev() {
        order.swap(index, 1 + c.below(index));
    }
    let place = |rule: usize| order.iter().position(|old| *old == rule).unwrap();
    let turn = 1 + c.below(plan.fields.len() + 1) as u32;
    let count = plan.fields.len() as u32 + 2;
    let renumber = |field: u32| (field + turn) % count;
    let mut moved = Plan {
        rules: order.iter().map(|old| plan.rules[*old].clone()).collect(),
        fields: vec![String::new(); count as usize],
    };
    for (field, name) in plan.fields.iter().enumerate() {
        moved.fields[renumber(field as u32) as usize] = name.clone();
    }
    for rule in &mut moved.rules {
        rule.name = format!("moved {}", rule.name);
        plans::each(&mut rule.body, &mut |op| match op {
            Op::Call { rule, .. } | Op::Open { rule, .. } | Op::Again { rule, .. } => {
                *rule = place(*rule);
            }
            Op::Field { field, .. } | Op::Worth { field, .. } => *field = renumber(*field),
            _ => {}
        });
    }
    moved
}

#[tag(drawn)]
#[test]
fn a_rule_has_one_code_wherever_it_stands_and_however_it_came() {
    let functions = plans::functions();
    let texts: RefCell<HashMap<Hash, String>> = RefCell::default();
    let (dir, units) = (Dir::new(), Units::new());
    let (rules, compiled) = (Cell::new(0), Cell::new(0));
    drawn(200, 300, |c| {
        let input = plans::input(c);
        let turns = Choices::of((0..6).map(|_| c.below(1 << 32) as u32).collect());
        let plan = plans::plan(c);
        let twin = shuffled(&plan, &mut { turns });
        let what = || format!("{plan:?}\n{twin:?}\non {input:?}");
        // The same rules elsewhere: nothing new to compile.
        let before = units.len();
        let program = units.compile(&plan).unwrap();
        rules.set(rules.get() + plan.rules.len());
        compiled.set(compiled.get() + units.len() - before);
        let there = units.len();
        let moved = units.compile(&twin).unwrap();
        assert_eq!(units.len(), there, "{}", what());
        // One key, one text, whatever plan the unit comes from.
        let of = [ir(&plan).unwrap(), ir(&twin).unwrap()];
        for (key, text) in of.iter().flatten() {
            let mut texts = texts.borrow_mut();
            let known = texts.entry(*key).or_insert_with(|| text.clone());
            assert_eq!(known, text, "{}", what());
        }
        // Kept by one, and taken by another, which compiles nothing.
        dir.units().compile(&plan).unwrap();
        let kept = dir.units();
        let taken = kept.compile(&plan).unwrap();
        let counts = kept.counts();
        assert_eq!(counts.taken, of[0].len() as u64, "{counts:?} {}", what());
        assert_eq!(counts.compiled, 0, "{counts:?} {}", what());

        for (plan, program) in [
            (&plan, program),
            (&twin, moved),
            (&plan, taken),
            (&plan, Program::from_ir(&plan, &of[0]).unwrap()),
        ] {
            let program = program.with_functions(functions.clone());
            let _ = agree_with((plan, &program), &input, MOST, &functions, &what);
        }
    });
    // Worth something only if rules did come back in other plans.
    let (compiled, rules) = (compiled.get(), rules.get());
    assert!(compiled * 20 < rules * 19, "{compiled} for {rules} rules");
}

/// What a number is worth when the slots hold these: the definition,
/// applied here.
fn worth(value: &Num, slots: &[i64]) -> i64 {
    match value {
        Num::Const(value) => *value,
        Num::Slot(index) => slots[*index],
        Num::Bin(op, a, b) => op.apply(worth(a, slots), worth(b, slots)),
        other => unreachable!("{other:?}"),
    }
}

#[tag(drawn)]
#[test]
fn a_number_is_worth_the_same_in_compiled_code() {
    const CASES: u32 = 700;
    let seen = Seen::new(["float", "no number", "neither"]);
    drawn(CASES, 200, |c| {
        let (slots, depth) = (1 + c.below(4), 1 + c.below(6));
        let turn = 1i64 << c.below(64);
        let mut held = [(); 6].map(|()| (0..slots).map(|_| plans::word(c)).collect::<Vec<_>>());
        let value = plans::number(c, depth, slots);
        // The slots are read from the input, then what the number is worth,
        // which the plan compares with what it works out.
        let mut ops: Vec<Op> = (0..=slots).map(|slot| keep(Prim::S64Le, slot)).collect();
        ops.push(check(value.clone().is(slot(slots))));
        let plan = one(slots + 1, seq(ops));
        let program = Program::compile(&plan).unwrap();
        for held in &mut held {
            let wanted = worth(&value, held);
            for (wanted, matches) in [(wanted, true), (wanted ^ turn, false)] {
                let words = [&held[..], &[wanted]].concat();
                let input: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
                let what = || format!("{value:?} on {held:x?}, {wanted:x}");
                agree(&plan, &program, &input, &what);
                let read = program.run(&input).unwrap();
                assert_eq!(read.is_some(), matches, "{}", what());
            }
            let float = !matches!(wanted >> 52, 0 | -1);
            seen.add("no number", wanted == trame_core::plan::NAN);
            seen.add("float", float && wanted != trame_core::plan::NAN);
            seen.add("neither", !float);
        }
    });
    seen.enough(6 * CASES as usize, [5, 20, 5]);
}
