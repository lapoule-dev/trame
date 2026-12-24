//! What the bounds of a run and the functions it is given change, where no
//! other test of this crate asked: a plan checked once, a run inside
//! another, a type that gives up, and the room that streams take.

use trame_core::found::Found;
use trame_core::plan::build::*;
use trame_core::plan::{
    Arg, Broken, Codec, Error, Functions, Given, How, Left, MAX_DEPTH, NotRead, Num, Op, Over,
    Plan, Reader, Ready, Rule, Streams, most_decoded, run_with,
};

fn plan(slots: usize, body: Op) -> Plan {
    let rule = Rule {
        name: "rule".into(),
        params: 0,
        slots,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: vec![rule],
        fields: vec!["a".into()],
    }
}

fn read(name: &str, args: impl Into<Vec<Given>>) -> Op {
    typed(name, args, [], skip(Num::Left))
}

/// One that stops before it knows, with steps left.
struct Stops;

impl Reader for Stops {
    fn read(&self, _: &[u8]) -> Result<(usize, Found), String> {
        panic!("it is asked with what is left")
    }

    fn read_within(&self, _: &[u8], _: &mut Left) -> Result<(usize, Found), NotRead> {
        Err(NotRead::GaveUp("it goes too deep".into()))
    }
}

fn functions() -> Functions {
    Functions::new()
        .with_type("one", |_| Ok(Box::new(|_: &[u8]| Ok((1, Found::null())))))
        .with_type("stops", |_| Ok(Box::new(Stops)))
        .with_type("zeros", |args| match *args {
            [Arg::Int(count)] => Ok(Box::new(move |_: &[u8]| {
                Ok((0, Found::bytes(&vec![0; count as usize])))
            })),
            _ => Err("it takes one number".into()),
        })
}

#[test]
fn a_plan_that_was_checked_is_run_within_the_steps_and_with_the_functions_given() {
    let ready = Ready::new(plan(0, seq([read("one", []), end()]))).unwrap();
    let (answer, work, steps) = ready.run_with(b"a", 1 << 20, &functions());
    assert_eq!(answer.as_ref().unwrap().as_ref().unwrap().end, 1);
    // As many steps as it takes, and one fewer.
    let enough = ready.run_with(b"a", steps, &functions());
    assert_eq!(enough, (answer.clone(), work, steps));
    let most = steps - 1;
    let fewer = ready.run_with(b"a", most, &functions()).0;
    assert_eq!(fewer, Err(Error::TooManySteps { most }));
    // Without the function, there is none.
    let gone = Err(Error::Function(Broken::TypeNotGiven("one".into())));
    assert_eq!(ready.run_with(b"a", steps, &Functions::new()).0, gone);

    // Inside another run too.
    let inside = |functions: &Functions| {
        let mut left = Left {
            steps,
            levels: MAX_DEPTH,
        };
        ready.run_inside(b"a", functions, &mut left).0
    };
    assert_eq!(inside(&functions()), answer);
    assert_eq!(inside(&Functions::new()), gone);
}

#[test]
fn a_type_that_gives_up_with_steps_left_says_why() {
    let answer = run_with(&plan(0, read("stops", [])), b"a", 1 << 20, &functions()).0;
    let (name, why) = ("stops".into(), "it goes too deep".into());
    let expected = Err(Error::Function(Broken::GaveUp { name, why }));
    assert_eq!(answer, expected);
}

#[test]
fn a_function_that_was_not_given_is_not_there() {
    assert!(functions().has_type("one"));
    assert!(!functions().has_type("two"));
}

#[test]
fn what_is_asked_of_a_type_takes_room_too() {
    let most = most_decoded(0);
    // Its bytes, with what they are and how long they are, as in
    // `plan_types.rs`, then nine bytes for each number that is asked for.
    let zeros = |count: u64, asked: usize| {
        let names = (0..asked).map(|_| (vec!["a".to_string()], [0, 1]));
        let count = Given::Int(num(count as i64));
        let body = typed("zeros", [count], names, skip(Num::Left));
        run_with(&plan(2, body), b"", u64::MAX, &functions()).0
    };
    for asked in [0, 1, 3] {
        let room = most - 13 - 9 * asked as u64;
        assert!(matches!(zeros(room, asked), Ok(Some(_))), "{asked}");
        let more = Err(Error::TooMuchDecoded { most });
        assert_eq!(zeros(room + 1, asked), more, "{asked}");
    }
}

#[test]
fn a_codec_has_the_room_that_the_streams_before_leave() {
    // Eight bytes each time.
    let input = b"0001020304050607";
    let decode = |streams: &mut Streams| {
        let how = How::Codec(Codec::Hex);
        let limit = input.len() as u64;
        streams.decode(input, how, 0, limit, &mut (1 << 20))
    };
    for (most, times) in [(7, 0), (8, 1), (15, 1), (16, 2), (23, 2), (24, 3)] {
        let mut streams = Streams::new(input.len(), most);
        for index in 0..times {
            assert_eq!(decode(&mut streams), Ok(Ok(index)), "{most}");
        }
        assert_eq!(decode(&mut streams), Err(Over::Bytes), "{most}");
    }
}

#[test]
fn the_streams_of_a_run_say_how_many_readers_they_keep() {
    let shown = format!("{:?}", Streams::new(0, 0));
    assert!(shown.contains("made: 0 readers"), "{shown}");
}
