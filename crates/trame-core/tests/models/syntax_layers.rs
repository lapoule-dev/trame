//! A layer that is a syntax, in a model written by hand: what the run
//! answers of the tree, the bounds that it keeps to, and what the lowering
//! refuses of a model that no description gives.

use std::sync::Arc;

use trame_core::contents::Shown;
use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Attr, Codec, Layer, Level, Library, Type, What, known};
use trame_core::plan::{self, Error, Functions, Parsed, most_steps};

/// The plan of the record in JSON of the model, and what tells a run what
/// its fields are.
fn record() -> (Arc<Lowered>, Functions) {
    let library = known::record_in_json();
    let lowered = Arc::new(lower(&library).unwrap());
    let shown = Shown::new(Arc::new(library), Arc::clone(&lowered), Vec::new());
    (lowered, Functions::new().telling(Arc::new(shown)))
}

/// A number of two bytes and one of four, in base64, in a text of JSON.
const INPUT: &[u8] = br#"{"other": [1, 2], "payload": "BwAJAAAA"}"#;

fn run(most: u64) -> (Result<Option<Parsed>, Error>, u64) {
    let (lowered, functions) = record();
    let (found, _, steps) = plan::run_with(&lowered.plan, INPUT, most, &functions);
    (found, steps)
}

#[test]
fn the_run_answers_what_a_plan_asks_of_a_tree() {
    let (lowered, _) = record();
    let (found, _) = run(most_steps(INPUT.len()));
    let parsed = found.unwrap().expect("no match");
    assert_eq!(
        json(&lowered, &parsed, INPUT).unwrap(),
        r#"{"document":{"payload":{"id":7,"size":9}}}"#
    );
    // Nobody is asked for the functions that the run answers, and the run
    // is told what its fields are, as one that hands a structure is.
    assert_eq!(lowered.plan.functions().len(), 0);
    assert!(lowered.plan.hands_trees());
    // The text of the leaf, and what it decodes to.
    let texts: Vec<&[u8]> = parsed.streams.iter().map(|one| &*one.bytes).collect();
    assert!(texts.contains(&&b"BwAJAAAA"[..]), "{texts:?}");
    assert!(texts.contains(&&[7, 0, 9, 0, 0, 0][..]), "{texts:?}");
}

#[test]
fn a_run_that_is_not_told_what_its_fields_are_gives_up_by_name() {
    let (lowered, _) = record();
    let found = plan::run(&lowered.plan, INPUT);
    let error = found.expect_err("an answer with nothing to answer from");
    assert_eq!(
        error.to_string(),
        "` tree` is handed a structure, and nothing was given that tells its data"
    );
}

#[test]
fn what_is_asked_of_a_tree_takes_steps_of_the_run() {
    let (lowered, _) = record();
    let (found, taken) = run(most_steps(INPUT.len()));
    let whole = found.unwrap().expect("no match");
    assert_eq!(lowered.left_out(&whole), []);
    // The record is asked for by no field: reading it is tried, with steps
    // of its own, as many as the run was given. With too few steps for the
    // text the run gives up for want of one; with enough for the text
    // there are enough for the record, and the count is that of both.
    let needed = (0..taken).find(|most| run(*most).0.is_ok()).unwrap();
    assert!(needed > 0 && needed < taken, "{needed} of {taken}");
    for most in 0..needed {
        let (found, steps) = run(most);
        assert_eq!(found, Err(Error::TooManySteps { most }));
        assert_eq!(steps, most);
    }
    for most in [needed, needed + 1, taken] {
        let (found, steps) = run(most);
        assert_eq!((found, steps), (Ok(Some(whole.clone())), taken));
    }
}

#[test]
fn a_layer_with_no_size_is_refused_by_name_before_its_syntax_is_read() {
    let doc = Type {
        id: "doc".into(),
        ..Type::default()
    };
    let field = Attr {
        layers: vec![Layer::new(Codec::Json, Level::Tree)],
        ..Attr::new(What::User {
            path: vec!["doc".into()],
            args: Vec::new(),
        })
    };
    let root = Type {
        id: "t".into(),
        seq: vec![field],
        types: vec![doc],
        ..Type::default()
    };
    let refused = lower(&Library::alone(root)).expect_err("lowered");
    let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
    assert_eq!(refused, ["t/_unnamed0: enrich/layer with no size"]);
}
