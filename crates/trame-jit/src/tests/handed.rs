//! What a function is handed that stands in the run, handed by machine
//! code: what the reference engine hands, and no match where it is none.

use super::store::Dir;
use super::*;
use trame_core::contents::{Builder, Contents};
use trame_core::found::Found;
use trame_core::plan::{
    Arg, Each, Functions, Given, Held, Left, MAX_ARGS, MAX_LISTS, NotRead, Piece, Reader, SoFar,
    Trees, Unhanded, run_with,
};

/// Says how many levels it is told are left.
struct Levels;

impl Reader for Levels {
    fn read(&self, _: &[u8]) -> Result<(usize, Found), String> {
        Err("it is asked with what is left".into())
    }

    fn read_within(&self, _: &[u8], left: &mut Left) -> Result<(usize, Found), NotRead> {
        let levels = Found::int(left.levels as i64);
        Ok((0, Found::structure([("levels", levels)])))
    }
}

/// Gives, in place of the data of a structure, all that the engine says of
/// the run. A step is taken for each place before that of the structure.
struct Recorded;

impl Trees for Recorded {
    fn tree<'a>(
        &'a self,
        run: SoFar<'a>,
        at: u32,
        steps: &mut u64,
    ) -> Option<Result<Contents<'a>, Unhanded>> {
        let spans = run.found.spans;
        if at as usize > spans.len() {
            return Some(Err(Unhanded::Nowhere));
        }
        *steps = steps.checked_sub(u64::from(at))?;
        let spans = spans.iter().map(|span| {
            let inside = match span.is_open() {
                true => "open".into(),
                false => span.inside.to_string(),
            };
            let Span {
                field, start, end, ..
            } = span;
            format!("{field}@{start}-{end}:{inside}")
        });
        let spans: Vec<String> = spans.collect();
        let (levels, streams) = (run.levels, run.found.streams.len());
        let mut to = Builder::with_room(1);
        to.made_str(&format!(
            "{at} of {} with {streams}, {levels} left",
            spans.join(" ")
        ));
        Some(Ok(to.finish()))
    }
}

fn functions() -> Functions {
    fn one(arg: &Arg) -> String {
        match arg {
            Arg::Tree(tree) => tree.to_json(),
            Arg::List(items) => format!("{:?}", items.iter().map(one).collect::<Vec<_>>()),
            other => format!("{other:?}"),
        }
    }
    let told = |args: &[Arg]| {
        let trees = args.iter().any(|arg| one(arg).contains(" left"));
        match trees {
            true => (args.iter().map(one).collect::<Vec<_>>().join("; ")).replace(['"', '\\'], ""),
            false => format!("{args:?}"),
        }
    };
    Functions::new()
        // What it was handed, as text, whatever the bytes.
        .with("told", move |args| {
            let told = told(args).into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(told.clone())))
        })
        .with_type("told", move |args| {
            let told = Found::structure([("told", Found::text(&told(args)))]);
            Ok(Box::new(move |_: &[u8]| Ok((0, told.clone()))))
        })
        .with_type("levels", |_| Ok(Box::new(Levels)))
        .telling(Arc::new(Recorded))
}

pub(super) fn held(of: (u8, Each), at: impl Into<Num>, len: impl Into<Num>) -> Given {
    Given::Held {
        of: Held {
            lists: of.0,
            each: of.1,
        },
        at: at.into(),
        len: len.into(),
    }
}

pub(super) const TEXT: (u8, Each) = (0, Each::Str);
pub(super) const BYTES: (u8, Each) = (0, Each::Bytes);

/// The function handed these, over nothing.
pub(super) fn handing(args: impl Into<Vec<Given>>) -> Op {
    let decoder = Decoder::Function {
        name: "told".into(),
        args: args.into(),
    };
    sub(0, decode(decoder, field(0, skip(Num::Left))))
}

/// The answer of a program and the steps it takes, which must be those of
/// the reference engine with the same functions.
fn agree_with(
    plan: &Plan,
    program: &Program,
    input: &[u8],
    most: u64,
) -> (Result<Option<Parsed>, Error>, u64) {
    let (answer, _, steps) = run_with(plan, input, most, &functions());
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    let (end, taken) = program.run_bounded(input, &mut spans, &mut streams, most);
    let parsed = |end| Parsed {
        end,
        spans,
        streams,
    };
    let compiled = (end.map(|end| end.map(parsed)), taken);
    assert_eq!(compiled, (answer, steps), "{plan:?}\non {input:?}");
    compiled
}

/// Both engines give the same answer with the steps of a run, with as many
/// as it takes and with one fewer. Gives the answer.
pub(super) fn same(plan: &Plan, input: &[u8]) -> Option<Parsed> {
    let program = Program::compile(plan).unwrap();
    let program = program.with_functions(functions());
    let (answer, steps) = agree_with(plan, &program, input, most_steps(input.len()));
    assert_eq!(
        agree_with(plan, &program, input, steps),
        (answer.clone(), steps)
    );
    let most = steps - 1;
    let (fewer, _) = agree_with(plan, &program, input, most);
    assert_eq!(fewer, Err(Error::TooManySteps { most }));
    answer.unwrap()
}

/// What the last function of a run gave.
pub(super) fn given(plan: &Plan, input: &[u8]) -> String {
    let parsed = same(plan, input).expect("no match");
    String::from_utf8(parsed.streams.last().unwrap().bytes.clone()).unwrap()
}

#[test]
fn compiled_code_hands_what_stands_in_the_run() {
    // Between arguments of one number, which come before and after.
    let made = make([decimal(-12), Piece::Const(b"!".to_vec())], [], 1, 2);
    let args = [
        Given::Int(slot(0)),
        held(TEXT, 1, slot(0)),
        Given::Bool(num(1)),
        held(TEXT, slot(1), slot(2)),
        held(BYTES, Num::Pos, 2),
        held(TEXT, 0, 0),
        Given::Str {
            on: slot(0) - 2,
            of: vec!["warp".into(), "weft".into()],
        },
    ];
    let plan = one(3, seq([keep(Prim::U8, 0), made, handing(args), skip(5)]));
    assert_eq!(
        given(&plan, b"\x03\xc3\xa9t\x00\xff"),
        "[Int(3), Str(\"\u{e9}t\"), Bool(true), Str(\"-12!\"), Bytes([195, 169]), \
         Str(\"\"), Str(\"weft\")]"
    );
    // As many as there may be, each of two numbers.
    let most = one(0, seq([handing(vec![held(TEXT, 0, 2); MAX_ARGS]), skip(2)]));
    assert_eq!(given(&most, b"ab").matches("Str(\"ab\")").count(), MAX_ARGS);
}

#[test]
fn compiled_code_hands_lists() {
    let each = seq([keep(Prim::U8, 1), record(0, (slot(1), num(0)), 2)]);
    for kind in [Each::Int, Each::Bool, Each::Float] {
        let args = [held((1, kind), slot(0), 3), Given::Int(num(7))];
        let plan = one(3, seq([times(3, each.clone()), handing(args)]));
        let told = given(&plan, b"\x05\x00\xff");
        assert!(told.starts_with("[List([") && told.ends_with("]), Int(7)]"));
        assert_eq!(
            told == "[List([Int(5), Int(0), Int(255)]), Int(7)]",
            kind == Each::Int
        );
    }
    // Lists of what stands in the file, in a list.
    let body = [
        record(1, (num(1), num(2)), 2),
        record(1, (num(0), num(0)), 2),
        record(0, (slot(1), num(2)), 2),
        record(0, (num(-1), num(0)), 2),
        handing([held((2, Each::Str), slot(0), 2)]),
        skip(3),
    ];
    assert_eq!(
        given(&one(3, seq(body)), b"abc"),
        "[List([List([Str(\"bc\"), Str(\"\")]), List([])])]"
    );
}

#[test]
fn compiled_code_matches_nothing_where_what_it_hands_is_not_there() {
    let wrong = [
        (BYTES, -1, 0),
        (BYTES, 2, 2),
        (BYTES, 3, -1),
        (BYTES, i64::MAX, i64::MAX),
        (TEXT, 0, 1),
        ((1, Each::Int), 0, 1),
        ((1, Each::Int), 0, -1),
        ((1, Each::Int), i64::MIN, 1),
        ((MAX_LISTS, Each::Bytes), 1, 1),
    ];
    for (of, at, len) in wrong {
        let handed = handing([Given::Int(num(1)), held(of, at, len)]);
        let plan = one(0, seq([handed.clone(), skip(3)]));
        assert_eq!(same(&plan, b"\xffbc"), None, "{of:?} {at} {len}");
        let plan = one(0, choice([handed, skip(1)]));
        assert_eq!(same(&plan, b"\xffbc").unwrap().end, 1);
    }
}

#[test]
fn a_type_is_handed_the_same_and_told_how_deep_the_run_is() {
    let args = |count: usize| vec![held(TEXT, 0, 2); count];
    let told = typed(
        "told",
        [Given::Int(num(4)), held(BYTES, 1, 1)],
        [],
        skip(Num::Left),
    );
    let found = same(&one(0, told), b"ab").unwrap().streams.remove(0);
    let found = String::from_utf8_lossy(&found.bytes).into_owned();
    assert!(found.contains("[Int(4), Bytes([98])]"), "{found}");
    // The depth comes after the numbers of all the arguments.
    let asked = || [(vec!["levels".to_string()], [0, 1])];
    let kept = |count: usize| {
        let read = typed("levels", args(count), asked(), skip(Num::Left));
        let written = make([decimal(slot(1))], [], 0, 2);
        let plan = one(3, seq([read, written, skip(2)]));
        given(&plan, b"ab")
    };
    let levels: usize = kept(0).parse().unwrap();
    assert!(levels > MAX_DEPTH / 2 && levels < MAX_DEPTH);
    assert!((1..=MAX_ARGS).all(|count| kept(count) == levels.to_string()));
}

#[test]
fn a_stored_unit_hands_what_the_run_that_takes_it_holds() {
    let args = [held(TEXT, 1, slot(0)), held((1, Each::Bytes), slot(1), 1)];
    let body = [
        keep(Prim::U8, 0),
        record(1, (num(0), num(1)), 2),
        handing(args),
        skip(Num::Left),
    ];
    let plan = one(3, seq(body));
    let dir = Dir::new();
    dir.units().compile(&plan).unwrap();
    let units = dir.units();
    let taken = units.compile(&plan).unwrap().with_functions(functions());
    assert_eq!((units.counts().taken, units.counts().compiled), (1, 0));
    let texts = ir(&plan).unwrap();
    let travelled = Program::from_ir(&plan, &texts).unwrap();
    for program in [taken, travelled.with_functions(functions())] {
        for (input, told) in [
            (&b"\x02abc"[..], "[Str(\"ab\"), List([Bytes([2])])]"),
            (b"\x01abc", "[Str(\"a\"), List([Bytes([1])])]"),
        ] {
            let parsed = program.run(input).unwrap().unwrap();
            assert_eq!(parsed.streams[1].bytes, told.as_bytes());
        }
    }
}
