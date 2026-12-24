//! Text lowered from the model, read by both engines: the same answer, the
//! same fields, the same steps and the same data, on what follows each
//! syntax and on what breaks it. JSON written with a composite is among
//! them.

#[path = "../../trame-core/tests/composite_json/mod.rs"]
mod composite_json;
#[path = "../../trame-core/tests/text_inputs/mod.rs"]
mod text_inputs;

use text_inputs::{cut_and_altered, json_known, json_made, lines_known, lines_made};
use text_inputs::{yaml_known, yaml_made};
use trame_core::contents::Unwritten;
use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Library, known};
use trame_core::plan::{Error, MAX_DEPTH, Parsed, most_steps, run_bounded};
use trame_jit::Program;

/// A structure of the model as a plan, and the plan as compiled code.
struct Both {
    lowered: Lowered,
    program: Program,
    matched: usize,
    not: usize,
}

impl Both {
    fn new(library: &Library) -> Both {
        let lowered = lower(library).unwrap_or_else(|refused| {
            let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
            panic!("{refused:?}")
        });
        let program = Program::compile(&lowered.plan).unwrap();
        Both {
            lowered,
            program,
            matched: 0,
            not: 0,
        }
    }

    /// The answer of both engines, which must be the same, with the steps
    /// that each took.
    #[track_caller]
    fn agree(&mut self, input: &[u8]) -> Result<Option<Parsed>, Error> {
        let most = most_steps(input.len());
        let (answer, _, steps) = run_bounded(&self.lowered.plan, input, most);
        let reference = (answer, steps);
        let (mut spans, mut streams) = (Vec::new(), Vec::new());
        let (end, steps) = (self.program).run_bounded(input, &mut spans, &mut streams, most);
        let parsed = |end| Parsed {
            end,
            spans,
            streams,
        };
        let compiled = (end.map(|end| end.map(parsed)), steps);
        assert!(
            compiled == reference,
            "{}\ncompiled:  {compiled:?}\nreference: {reference:?}",
            String::from_utf8_lossy(input)
        );
        match &reference.0 {
            Ok(Some(_)) => self.matched += 1,
            _ => self.not += 1,
        }
        reference.0
    }

    /// The same answer on an input, cut and altered at every place, and
    /// the same data from what each engine found in the input as it is.
    #[track_caller]
    fn agree_around(&mut self, input: &[u8], others: &[u8]) {
        cut_and_altered(input, others, |input| drop(self.agree(input)));
        let Some(reference) = self.agree(input).unwrap() else {
            return;
        };
        let compiled = self.program.run(input).unwrap().expect("a match");
        // Half a character of UTF-16 alone is of the syntax, and no text.
        let data = json(&self.lowered, &reference, input);
        assert_eq!(json(&self.lowered, &compiled, input), data);
        match data {
            Ok(data) => assert!(!data.is_empty()),
            Err(why) => assert!(matches!(why, Unwritten::NoValue(_)), "{why}"),
        }
    }
}

#[test]
fn both_engines_read_json_from_the_model_alike() {
    let mut both = Both::new(&known::json());
    let written = [text_inputs::MENU.to_vec(), text_inputs::EDGE.to_vec()];
    // Seed 11, 100 texts.
    for input in [json_known(), written.to_vec(), json_made(11, 100)].concat() {
        both.agree_around(&input, b"\"\\,}]0 e");
    }
    assert_eq!((both.matched, both.not), (11_724, 33_211));
}

#[test]
fn both_engines_read_json_written_with_a_composite_alike() {
    let mut both = Both::new(&composite_json::json_with_a_composite());
    let written = [text_inputs::MENU.to_vec(), text_inputs::EDGE.to_vec()];
    // Seed 11, 100 texts: the inputs of JSON as the model writes it, and
    // as many that match.
    for input in [json_known(), written.to_vec(), json_made(11, 100)].concat() {
        both.agree_around(&input, b"\"\\,}]0 e");
    }
    assert_eq!((both.matched, both.not), (11_724, 33_211));
}

#[test]
fn both_engines_read_yaml_from_the_model_alike() {
    let mut both = Both::new(&known::yaml());
    let written = [text_inputs::BUILD.to_vec(), text_inputs::NOTES.to_vec()];
    // Seed 12, 100 texts.
    for input in [yaml_known(), written.to_vec(), yaml_made(12, 100)].concat() {
        both.agree_around(&input, b" -:\n#'\"\t");
    }
    assert_eq!((both.matched, both.not), (28_697, 30_319));
}

#[test]
fn both_engines_read_lines_from_the_model_alike() {
    let mut both = Both::new(&known::lines());
    let written = [text_inputs::POEM.to_vec(), text_inputs::DOS.to_vec()];
    // Seed 13, 100 texts.
    for input in [lines_known(), written.to_vec(), lines_made(13, 100)].concat() {
        both.agree_around(&input, b"\n\r\x7f a");
    }
    assert_eq!((both.matched, both.not), (12_068, 5_154));
}

#[test]
fn json_nested_too_deep_gives_up_the_same_way_in_both_engines() {
    let mut both = Both::new(&known::json());
    let nested = |depth: usize| [vec![b'['; depth], vec![b']'; depth]].concat();
    let first = (1..MAX_DEPTH)
        .find(|depth| both.agree(&nested(*depth)).is_err())
        .expect("no depth of JSON is refused");
    assert!(first > 50, "refused at {first} levels of JSON");
    for depth in [first, first + 1, MAX_DEPTH, 100_000] {
        assert_eq!(both.agree(&nested(depth)), Err(Error::TooDeep), "{depth}");
    }
    assert_eq!(both.agree(&vec![b'['; 100_000]), Err(Error::TooDeep));
    let deepest = both.agree(&nested(first - 1)).unwrap().expect("a match");
    assert_eq!(deepest.end, 2 * (first - 1));
}
