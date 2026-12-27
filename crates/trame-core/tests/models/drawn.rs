//! What holds of every library, on libraries drawn at random of all that
//! the model says: it is stored and read again the same, its check ends
//! within its bound, and what is lowered of it is a plan that runs.

use std::cell::Cell;

use trame_core::json::json;
use trame_core::lower::lower;
use trame_core::model::check::{Wrong, faults, faults_bounded};
use trame_core::model::deps::Deps;
use trame_core::model::hash::Hashes;
use trame_core::model::store::{parse, to_bytes};
use trame_core::model::tree::Tree;
use trame_core::plan::run_bounded;
use trame_testing::drawn::drawn;
use trame_testing::tag;
use trame_testing::{libraries, plans};

#[tag(drawn)]
#[test]
fn a_library_is_stored_and_read_again_the_same_with_the_same_hashes() {
    let (read, refused) = (Cell::new(0), Cell::new(0));
    drawn(1000, 400, |c| {
        let library = libraries::library(c);
        let bytes = to_bytes(&library);
        let back = parse(&bytes).unwrap_or_else(|error| panic!("{error}: {library:?}"));
        assert_eq!(back, library);
        assert_eq!(to_bytes(&back), bytes, "{library:?}");
        let (tree, again) = (Tree::new(&library), Tree::new(&back));
        let (hashes, of_back) = (Hashes::of(&tree), Hashes::of(&again));
        for ty in 0..tree.nodes().len() {
            assert_eq!(hashes.get(ty), of_back.get(ty), "type {ty} of {library:?}");
        }
        // Other bytes are refused at a place in them, or are all that is
        // written of what they are read as.
        let mut other = bytes.clone();
        let written: Vec<usize> = (0..bytes.len()).filter(|at| bytes[*at] > 1).collect();
        let at = match c.one_in(3) {
            true => c.below(bytes.len()),
            false => c.pick(&written),
        };
        match c.one_in(4) {
            true => other.truncate(at),
            false => other[at] ^= 1 << c.below(8),
        }
        match parse(&other) {
            Ok(found) => {
                assert_eq!(to_bytes(&found), other, "at {at} of {library:?}");
                read.set(read.get() + 1);
            }
            Err(error) => {
                assert!(error.at <= other.len(), "{error}, at {at} of {library:?}");
                refused.set(refused.get() + 1);
            }
        }
    });
    assert!(
        read.get() > 50 && refused.get() > 200,
        "{read:?} {refused:?}"
    );
}

#[tag(drawn)]
#[test]
fn a_tree_is_the_same_with_the_names_of_another_of_its_library() {
    let opaque = Cell::new(0);
    drawn(1000, 400, |c| {
        let library = libraries::library(c);
        let tree = Tree::with_opaque(&library);
        let again = Tree::with_names(&library, tree.names());
        assert_eq!(format!("{again:?}"), format!("{tree:?}"));
        let last = tree.nodes().len() - 1;
        opaque.set(opaque.get() + usize::from(tree.opaque(last).is_some()));
    });
    assert!(opaque.get() > 20, "{opaque:?}");
}

#[tag(drawn)]
#[test]
fn the_check_of_a_library_ends_within_its_bound() {
    let (sound, short) = (Cell::new(0), Cell::new(0));
    drawn(1000, 400, |c| {
        let library = libraries::library(c);
        let tree = Tree::new(&library);
        let all = faults(&tree);
        // No more steps than the sequences hold: a type, its sequence, and
        // the choices and the switches in it.
        let most = to_bytes(&library).len();
        assert_eq!(faults_bounded(&tree, most), all, "{library:?}");
        let few = c.below(4);
        let found = faults_bounded(&tree, few);
        let gave_up = found.iter().any(|fault| fault.wrong == Wrong::TooManySteps);
        match gave_up {
            true => assert_eq!(found.len(), 1, "{few} steps: {library:?}"),
            false => assert_eq!(found, all, "{few} steps: {library:?}"),
        }
        sound.set(sound.get() + usize::from(all.is_empty()));
        short.set(short.get() + usize::from(gave_up));
    });
    assert!(sound.get() > 100 && short.get() > 50, "{sound:?} {short:?}");
}

#[tag(drawn)]
#[test]
fn what_is_lowered_of_a_library_is_a_plan_that_runs() {
    let (lowered, read) = (Cell::new(0), Cell::new(0));
    drawn(3000, 300, |c| {
        let library = libraries::library(c);
        // The lowering panics on some of those that name what is nowhere,
        // which no description does once it is read.
        if !Deps::of(&Tree::new(&library)).missing().is_empty() {
            return;
        }
        let found = match lower(&library) {
            Ok(found) => found,
            Err(refused) => {
                assert!(!refused.is_empty(), "nothing is said of {library:?}");
                return;
            }
        };
        assert_eq!(found.plan.check(), Ok(()), "{library:?}");
        lowered.set(lowered.get() + 1);
        let input = plans::input(c);
        let (answer, _, steps) = run_bounded(&found.plan, &input, 1000);
        assert!(steps <= 1000, "{library:?}");
        // The data of what matches is JSON, whatever was found.
        if let Ok(Some(parsed)) = answer {
            let data = json(&found, &parsed, &input);
            let data = data.unwrap_or_else(|error| panic!("{error}: {library:?} on {input:x?}"));
            match serde_json::from_str::<serde_json::Value>(&data) {
                Ok(_) => {}
                // It reads 128 levels and no more: a type that reads itself
                // goes deeper.
                Err(error) if error.to_string().starts_with("recursion limit") => {}
                Err(error) => panic!("{error}: {data}: {library:?} on {input:x?}"),
            }
            read.set(read.get() + 1);
        }
    });
    assert!(
        lowered.get() > 500 && read.get() > 100,
        "{lowered:?} {read:?}"
    );
}
