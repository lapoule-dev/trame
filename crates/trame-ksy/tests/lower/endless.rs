//! Instances that pass a bound of the run: left out when nothing the file
//! needs asks for them, each for the bound it passes. The plans are run on
//! bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Functions, most_steps};
use trame_ksy::import::import;

fn lowered(rest: &str) -> Lowered {
    let source = format!("meta: {{id: t, endian: le}}\n{rest}");
    let library = Library::alone(import(&source).unwrap());
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("refused: {refused:?}"));
    assert_eq!(lowered.unread, Vec::<String>::new());
    lowered
}

/// The data and the instances left out, for a run of so many steps, and how
/// many it took.
fn found(lowered: &Lowered, input: &[u8], most: u64) -> Result<(String, u64), plan::Error> {
    let (answer, _, steps) = plan::run_with(&lowered.plan, input, most, &Functions::new());
    let parsed = answer?.expect("no match");
    let mut out = json(lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    Ok((out, steps))
}

#[test]
fn an_instance_that_can_pass_no_bound_is_written_as_it_was() {
    let goes_on = |instance: &str| {
        let types = "types: {empty: {seq: []}, one: {seq: [{id: a, type: u1}]}}";
        let source = format!("seq: [{{id: n, type: u1}}]\ninstances: {{far: {instance}}}\n{types}");
        let lowered = lowered(&source);
        format!("{:?}", lowered.plan).contains("Tried {")
    };
    for none in [
        "{pos: 1, type: u1}",
        "{pos: 1, size: n}",
        "{pos: 1, contents: [1]}",
    ] {
        assert!(!goes_on(none), "{none}");
    }
    for some in [
        "{pos: 1, type: one}",
        "{pos: 1, type: u1, repeat: expr, repeat-expr: n}",
        "{pos: 1, type: u1, repeat: eos}",
        "{pos: 1, size: n, process: xor(1)}",
    ] {
        assert!(goes_on(some), "{some}");
    }
}

/// A sequence that takes steps, and instances, one of which takes none.
const ROWS: &str = "
seq: [{id: rows, type: row, repeat: eos}]
instances:
  some: {pos: 0, type: row, repeat: expr, repeat-expr: 10}
  byte: {pos: 1, type: u1}
  one: {pos: 1, type: row}
types: {row: {seq: [{id: v, type: u1}]}}
";

#[test]
fn what_is_left_out_takes_no_step_from_what_the_file_needs() {
    let lowered = lowered(ROWS);
    let input = [7; 20];
    let row = r#"{"v":7}"#;
    let rows = |count: usize| vec![row; count].join(",");
    let (whole, steps) = found(&lowered, &input, most_steps(input.len())).unwrap();
    let all = format!(
        r#"{{"rows":[{}],"some":[{}],"byte":7,"one":{row}}}"#,
        rows(20),
        rows(10)
    );
    assert_eq!(whole, all);
    // The sequence and the instances have as many each.
    let mut seen = Vec::new();
    for most in 0..steps {
        let told = match found(&lowered, &input, most) {
            Ok((told, taken)) => {
                assert!(taken <= 2 * most, "{taken} of {most}");
                told
            }
            Err(error) => {
                assert_eq!(error, plan::Error::TooManySteps { most });
                "an error".into()
            }
        };
        if seen.last() != Some(&told) {
            seen.push(told);
        }
    }
    // The sequence takes more than all the instances: they are all there
    // as soon as it is.
    assert_eq!(seen, ["an error".to_string(), all]);

    // With one row in the sequence they are not: the first that has no step
    // left is left out, and so are those after it that need one.
    let source = ROWS.replace("repeat: eos", "repeat: expr, repeat-expr: 1");
    let lowered = self::lowered(&source.replace("repeat-expr: 10", "repeat-expr: 3"));
    let mut seen = Vec::new();
    for most in 0..steps {
        let told = found(&lowered, &[7, 8, 9], most).map_or("an error".into(), |(told, _)| told);
        if seen.last() != Some(&told) {
            seen.push(told);
        }
    }
    let rows = r#"{"rows":[{"v":7}]"#;
    let some = r#""some":[{"v":7},{"v":8},{"v":9}]"#;
    let why = "reading it takes too many steps";
    let expected = [
        "an error".to_string(),
        format!(r#"{rows},"byte":8}}; some (t/some): {why}; one (t/one): {why}"#),
        format!(r#"{rows},{some},"byte":8}}; one (t/one): {why}"#),
        format!(r#"{rows},{some},"byte":8,"one":{{"v":8}}}}"#),
    ];
    assert_eq!(seen, expected);
}
