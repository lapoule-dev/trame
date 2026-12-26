//! Lists of numbers that are one field of a file.

use super::*;

/// The types of numbers, as a description names them.
const NUMBERS: [&str; 18] = [
    "u1", "s1", "u2le", "u2be", "s2le", "s2be", "u4le", "u4be", "s4le", "s4be", "u8le", "u8be",
    "s8le", "s8be", "f4le", "f4be", "f8le", "f8be",
];

/// The numbers of a list that take their eight bytes, or fewer, each way that
/// matters: any of them, those at the ends, and floats that are no number.
fn drawn_bytes(c: &mut Choices, size: usize, count: usize) -> Vec<u8> {
    let nan = |c: &mut Choices| match size {
        4 => 0x7fc0_0000_u32
            .wrapping_add(c.pick(&[0, 1]))
            .to_be_bytes()
            .to_vec(),
        _ => vec![0x7f, 0xf8, 0, 0, 0, 0, 0, c.pick(&[0, 1])],
    };
    let one = |_| match c.below(5) {
        0 => vec![0; size],
        1 if size >= 4 => nan(c),
        _ => (0..size).map(|_| c.byte()).collect(),
    };
    (0..count).flat_map(one).collect()
}

/// Whether two values are the same number.
fn is_same(one: &Put, two: &Put) -> bool {
    match (one, two) {
        (Put::Float(one), Put::Float(two)) => one == two || one.is_nan() && two.is_nan(),
        _ => one == two,
    }
}

/// What is told of a number.
fn told(one: &Put) -> String {
    match one {
        Put::Int(number) => number.to_string(),
        Put::Float(number) => format!("{number:?}"),
        _ => panic!("{one:?} is no number"),
    }
}

/// Lists of numbers are looked at all at once: what is told of the first one
/// that is another is what each says by itself.
#[tag(drawn)]
#[test]
fn the_first_number_that_is_another_is_told() {
    let (same, others) = (Cell::new(0), Cell::new(0));
    drawn(300, 120, |c| {
        let name = c.pick(&NUMBERS);
        let size = usize::from(name.as_bytes()[1] - b'0');
        let both = Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: held, type: held, repeat: expr, repeat-expr: 2}}], \
             types: {{held: {{seq: [{{id: n, type: u1}}, \
             {{id: all, type: {name}, repeat: expr, repeat-expr: n}}]}}}}}}"
        ));
        let mut input = Vec::new();
        for _ in 0..2 {
            let count = c.below(9);
            input.push(count as u8);
            input.extend(drawn_bytes(c, size, count));
        }
        let parsed = plan::run(&both.lowered.plan, &input).unwrap().unwrap();
        let read = contents::contents(&both.lowered, &parsed, &input).unwrap();
        let data = Put::from(read.root());
        let made = both.writer().make(&data, None).unwrap();

        // One number in the place of another, or none.
        let mut given = data.clone();
        let mut wanted = None;
        let (list, nth) = (c.below(2), c.below(9));
        let by = match name.starts_with('f') {
            true => c.pick(&[Put::Float(0.0), Put::Float(-0.0), Put::Float(f64::NAN)].each_ref()),
            false => c.pick(&[&Put::Int(0), &Put::Int(1), &Put::Int(i128::MAX)]),
        };
        let mut at = 0;
        all(&mut given, &mut |one| {
            if let Put::List(numbers) = one
                && matches!(numbers.first(), None | Some(Put::Int(_) | Put::Float(_)))
            {
                if let Some(one) = (at == list).then(|| numbers.get_mut(nth)).flatten() {
                    let is = std::mem::replace(one, by.clone());
                    let path = format!("held[{list}].all[{nth}]");
                    wanted = (!is_same(&is, by)).then(|| (path, told(by), told(&is)));
                }
                at += 1;
            }
        });
        let other = made.same(&given, read.root());
        let other = other.err().map(|one| (one.path, one.given, one.is));
        let what = format!("{name}: {input:?}\n{given:?}");
        assert_eq!(other, wanted, "{what}");
        let count = if wanted.is_some() { &others } else { &same };
        count.set(count.get() + 1);
    });
    assert!(same.get() > 30 && others.get() > 100, "{same:?} {others:?}");
}
