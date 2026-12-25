//! Instances that pass a bound of the run: left out when nothing the file
//! needs asks for them, each for the bound it passes. The plans are run on
//! bytes by the reference engine.

use trame_core::plan::{self, Functions, most_steps};
use trame_testing::lowering::{lowered, told};
use trame_testing::tables::table;

#[test]
fn an_instance_that_can_pass_no_bound_is_written_as_it_was() {
    table(
        "
        {pos: 1, type: u1} => false
        {pos: 1, size: n} => false
        {pos: 1, contents: [1]} => false
        {pos: 1, type: one} => true
        {pos: 1, type: u1, repeat: expr, repeat-expr: n} => true
        {pos: 1, type: u1, repeat: eos} => true
        {pos: 1, size: n, process: xor(1)} => true
        ",
        |cells| {
            let types = "types: {empty: {seq: []}, one: {seq: [{id: a, type: u1}]}}";
            let source = format!(
                "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}], instances: {{far: {}}}, {types}}}",
                cells[0]
            );
            format!("{:?}", lowered(&source).plan)
                .contains("Tried {")
                .to_string()
        },
    );
}

#[test]
fn what_is_left_out_takes_no_step_from_what_the_file_needs() {
    // A sequence that takes steps, and instances, one of which takes none.
    // What is found when a run may take more and more steps.
    let seen = |rows: &str, some: usize, input: &[u8]| {
        let lowered = lowered(&format!(
            "{{meta: {{id: t}}, seq: [{{id: rows, type: row, repeat: {rows}}}],
              instances: {{some: {{pos: 0, type: row, repeat: expr, repeat-expr: {some}}}, byte: {{pos: 1, type: u1}}, one: {{pos: 1, type: row}}}},
              types: {{row: {{seq: [{{id: v, type: u1}}]}}}}}}"
        ));
        let run = |most: u64| {
            let (answer, _, steps) = plan::run_with(&lowered.plan, input, most, &Functions::new());
            answer.map(|parsed| (told(&lowered, &parsed.expect("a match"), input), steps))
        };
        let (_, steps) = run(most_steps(input.len())).unwrap();
        let mut seen: Vec<String> = Vec::new();
        for most in 0..=steps {
            let found = match run(most) {
                // The sequence and the instances have as many each.
                Ok((found, taken)) => {
                    assert!(taken <= 2 * most, "{taken} of {most}");
                    found
                }
                Err(error) => {
                    assert_eq!(error, plan::Error::TooManySteps { most });
                    "an error".into()
                }
            };
            if seen.last() != Some(&found) {
                seen.push(found);
            }
        }
        seen
    };
    // The sequence takes more than all the instances: they are all there as
    // soon as it is.
    let row = |count: usize| vec![r#"{"v":7}"#; count].join(",");
    let all = format!(
        r#"{{"rows":[{}],"some":[{}],"byte":7,"one":{}}}"#,
        row(20),
        row(10),
        row(1)
    );
    assert_eq!(seen("eos", 10, &[7; 20]), ["an error".to_string(), all]);
    // With one row in the sequence they are not: the first that has no step
    // left is left out, and so are those after it that need one.
    let expected = r#"
an error
{"rows":[{"v":7}],"byte":8}; some (t/some): WHY; one (t/one): WHY
{"rows":[{"v":7}],"some":[{"v":7},{"v":8},{"v":9}],"byte":8}; one (t/one): WHY
{"rows":[{"v":7}],"some":[{"v":7},{"v":8},{"v":9}],"byte":8,"one":{"v":8}}"#;
    let expected = expected.replace("WHY", "reading it takes too many steps");
    assert_eq!(
        seen("expr, repeat-expr: 1", 3, &[7, 8, 9]).join("\n"),
        expected.trim_start()
    );
}
