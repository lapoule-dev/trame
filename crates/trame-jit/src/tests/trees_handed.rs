//! A structure that a function is handed: its place among the fields that
//! the run recorded so far. What gives its data is shown the same run by
//! both engines: the fields, those that are still being read marked so, the
//! streams, and how deep the run is.

use super::handed::{given, handing, held, same};
use super::*;
use trame_core::plan::{Broken, Each, Functions, Given, run_with};

const TREE: (u8, Each) = (0, Each::Tree);
const TREES: (u8, Each) = (1, Each::Tree);

fn left(plan: &Plan, input: &[u8]) -> String {
    let told = given(plan, input);
    told.split(',').next().unwrap().to_string()
}

#[test]
fn both_engines_show_what_was_recorded_so_far() {
    // The place is counted from the field that is open, and the function is
    // called inside two that are.
    let inner = seq([
        set(1, Num::Found + 1),
        field(1, skip(1)),
        handing([held(TREE, slot(0), 0), held(TREE, slot(1), 0)]),
        skip(1),
    ]);
    let body = seq([
        set(0, Num::Found + 1),
        field(2, field(1, skip(1))),
        field(0, inner),
    ]);
    let plan = one(2, body);
    let told = given(&plan, b"abc");
    let (first, second) = told.split_once("; ").unwrap();
    let spans = "2@0-1:1 1@0-1:0 0@1-1:open 1@1-2:0";
    assert!(
        first.starts_with(&format!("0 of {spans} with 0, ")),
        "{told}"
    );
    assert!(
        second.starts_with(&format!("3 of {spans} with 0, ")),
        "{told}"
    );
}

#[test]
fn both_engines_say_how_deep_the_run_is() {
    let deep = |levels: usize| {
        let handed = seq([handing([held(TREE, 1, 0)]), skip(Num::Left)]);
        let body = (0..levels).fold(handed, |body, _| field(0, body));
        let told = given(&one(0, body), b"ab");
        let left = told.split(", ").nth(1).unwrap().split(' ').next().unwrap();
        left.parse::<usize>().unwrap()
    };
    let most = deep(0);
    assert!(most < MAX_DEPTH && most > MAX_DEPTH - 8, "{most}");
    for levels in [1, 2, 17, 90] {
        assert_eq!(deep(levels), most - levels);
    }
}

#[test]
fn an_element_of_a_list_is_found_from_its_last_record() {
    // Three elements: the whole, the first field, and a structure that was
    // not read.
    let list = seq([
        set(0, 0),
        record(0, (num(1), num(0)), 1),
        record(0, (num(2), num(0)), 1),
        record(0, (num(0), num(0)), 1),
        field(0, skip(1)),
        field(0, skip(1)),
    ]);
    let handed = |given: Given| one(2, seq([list.clone(), handing([given]), skip(Num::Left)]));
    let element = |from_last: i64| handed(held(TREE, slot(0), from_last));
    assert!(left(&element(2), b"abc").starts_with("1 of 0@0-1:0 0@1-2:0"));
    assert!(left(&element(3), b"abc").starts_with("0 of "));
    for from_last in [1, 4, 5, -1, i64::MAX] {
        assert_eq!(same(&element(from_last), b"abc"), None, "{from_last}");
    }
    // The list itself, whose last element is nowhere, and what of it is.
    assert_eq!(same(&handed(held(TREES, slot(0), 3)), b"abc"), None);
    let two = seq([
        set(0, 0),
        record(0, (num(1), num(0)), 1),
        record(0, (num(2), num(0)), 1),
        field(0, skip(2)),
    ]);
    let two = seq([two, handing([held(TREES, slot(0), 2)]), skip(1)]);
    assert!(given(&one(2, two), b"abc").starts_with("[0 of 0@0-2:0"));
}

#[test]
fn a_structure_that_is_nowhere_is_no_match() {
    let handed = |at: i64| {
        let body = [field(0, skip(1)), handing([held(TREE, at, 0)]), skip(2)];
        same(&one(0, seq(body)), b"abc")
    };
    assert!(handed(1).is_some() && handed(2).is_some());
    for at in [0, -1, 3, 4, 1 << 32, (1 << 32) + 1, i64::MIN, i64::MAX] {
        assert_eq!(handed(at), None, "{at}");
    }
}

#[test]
fn a_function_is_not_called_when_nothing_tells_the_data() {
    let plan = one(0, seq([handing([held(TREE, 1, 0)]), skip(1)]));
    assert!(plan.hands_trees());
    assert!(!one(0, handing([held((1, Each::Int), 0, 0)])).hands_trees());
    let quiet = || Functions::new().with("told", |_| panic!("it is called"));
    let not_told = Err(Error::Function(Broken::NotTold("told".into())));
    let (answer, _, _) = run_with(&plan, b"a", most_steps(1), &quiet());
    assert_eq!(answer, not_told);
    let program = Program::compile(&plan).unwrap().with_functions(quiet());
    assert_eq!(program.run(b"a"), not_told);
    // One that is not there is none first.
    let nowhere = one(0, seq([handing([held(TREE, 0, 0)]), skip(1)]));
    let program = Program::compile(&nowhere).unwrap().with_functions(quiet());
    assert_eq!(program.run(b"a"), Ok(None));
}
