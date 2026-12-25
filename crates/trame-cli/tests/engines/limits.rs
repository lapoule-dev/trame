//! A type that keeps more values than a plan once allowed: its data. That
//! every engine reads it alike is held in `shapes`.

use trame_testing::agreement::whole;
use trame_testing::engines::parsers;

#[test]
fn a_type_that_keeps_many_values_gives_them_in_its_data() {
    // Eighteen lengths of one byte, as the header of an archive may hold,
    // then the eighteen bodies they size: each length is kept until its
    // body is read.
    let each = |of: &dyn Fn(usize) -> String| (0..18).map(of).collect::<Vec<_>>();
    let lengths = each(&|at| format!("  - {{id: len{at}, type: u1}}\n")).concat();
    let bodies = each(&|at| format!("  - {{id: body{at}, size: len{at}}}\n")).concat();
    let parsers = parsers(&format!("meta: {{id: t}}\nseq:\n{lengths}{bodies}"));
    let input = [&[0, 1, 2].repeat(6)[..], b"abcdefghijklmnopqr"].concat();
    let said = each(&|at| format!("\"len{at}\":{}", at % 3)).join(",");
    let mut left = &input[18..];
    let mut held = Vec::new();
    for at in 0..18 {
        let (body, rest) = left.split_at(at % 3);
        let hex: String = body.iter().map(|byte| format!("{byte:02x}")).collect();
        held.push(format!("\"body{at}\":\"{hex}\""));
        left = rest;
    }
    let data = format!("{{{said},{}}}", held.join(","));
    assert_eq!(whole(&parsers, &input), Some((36, data)));
}
