//! Text lowered from the model, read by both engines: the same answer, the
//! same fields, the same steps and the same data, on what follows each
//! syntax and on what breaks it. JSON written with a composite is among
//! them.

#[path = "../../trame-core/tests/composite_json/mod.rs"]
mod composite_json;

use std::cell::RefCell;

use trame_core::contents::Unwritten;
use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Library, known};
use trame_core::plan::{Error, Parsed, most_steps, run_bounded};
use trame_jit::Program;
use trame_testing::drawn::drawn;
use trame_testing::tag;
use trame_testing::texts;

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

    /// The same answer, and the same data from what each engine found.
    #[track_caller]
    fn agree_on_data(&mut self, input: &[u8]) {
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

#[tag(drawn)]
#[test]
fn both_engines_read_text_from_the_model_alike() {
    for (library, syntax) in [
        (known::json(), texts::JSON),
        (composite_json::json_with_a_composite(), texts::JSON),
        (known::yaml(), texts::YAML),
        (known::lines(), texts::LINES),
    ] {
        let mut both = Both::new(&library);
        for input in syntax.known() {
            both.agree_on_data(&input);
        }
        let both = RefCell::new(both);
        drawn(1000, 120, |c| {
            both.borrow_mut().agree_on_data(&syntax.near(c));
        });
        let Both { matched, not, .. } = both.into_inner();
        assert!(matched > 300 && not > 100, "{matched} {not}");
    }
}
