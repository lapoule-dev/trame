//! The computed instances that a plan works out itself: which they are, and
//! that each is what the evaluator says it is.

use std::cell::Cell;
use std::ops::Range;
use std::sync::Arc;

use trame_core::computed::Known;
use trame_core::json::with_computed;
use trame_core::lower::{MAX_TRY, lower_counted};
use trame_core::model::Library;
use trame_core::plan::{Functions, Op, Parsed, run};
use trame_ksy::coverage::lowering;
use trame_ksy::import::import;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::{
    computes, described, library, lowered, made, numbered, recorded, rule, written,
};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

/// Numbers of every width, and an instance `v` that is `$`.
const NUMBERS: &str = "
seq:
  - {id: a, type: u1}
  - {id: b, type: s2}
  - {id: long, type: u8}
  - {id: signed, type: s8}
  - {id: flag, type: b1}
  - {id: bits, type: b7}
  - {id: kind, type: u1, enum: kinds}
  - {id: list, type: u1, repeat: expr, repeat-expr: a}
  - {id: single, type: f4}
  - {id: double, type: f8}
  - {id: perhaps, type: u1, if: a > 2}
  - {id: raw, size: 2}
instances:
  v: {value: '$'}
  elsewhere: {pos: 0, type: u1}
enums: {kinds: {1: one, 2: two}}
";

/// `a` is 2, `b` -1, `long` 2^64 - 1, `signed` -2^63, the flag is set and the
/// bits 5, `kind` is `two`, the list 7 and 8, the floats 0.5 and 1.5.
const INPUT: &str = "02 ffff ffffffffffffffff 0000000000000080 85 02 0708 f4:0.5 f8:1.5 'ab'";

/// Holds which numbers are recorded, `-` when there is none, and that they
/// are those of the evaluator: `what v is => t/v 2`.
#[track_caller]
fn records(source: &str, input: &str, lines: &str) {
    let input = bytes(input);
    table(lines, |cells| {
        let library = library(&source.replace('$', cells[0]));
        let lowered = made(&library).unwrap();
        written(&library, &lowered, &Functions::default(), &input)
            .expect("not too much")
            .expect("a match");
        match recorded(&lowered, &input).as_str() {
            "" => "-".into(),
            worth => worth.into(),
        }
    });
}

#[test]
fn a_number_made_of_the_fields_of_its_structure_is_recorded() {
    let holds = |lines| records(&described(NUMBERS), INPUT, lines);
    holds(
        "
        a => t/v 2
        a * 3 - b => t/v 7
        signed => t/v -9223372036854775808
        signed / 2 => t/v -4611686018427387904
        a | bits << 8 => t/v 1282
        long & 255 => t/v 255
        a > 1 => t/v 1
        flag => t/v 1
        flag and a > 2 => t/v 0
        kind => t/v 2
        kind == kinds::two => t/v 1
        flag ? 5 : 6 => t/v 5
        list[1] => t/v 8
        list[a - 1] + list.size => t/v 10
        10 / a => t/v 5
        [4, 5, 6][a] => t/v 6
        # The 64 bits of 1.5, and of 3.0.
        double => t/v 4609434218613702656
        double * a => t/v 4613937818241073152
        double > 1 => t/v 1
        ",
    );
    // An element past the end, or a division by zero, is no number: the
    // evaluator says why.
    holds(
        "
        list[2] => -
        list[a - 3] => -
        10 / (a - 2) => -
        ",
    );
    // What 64 bits may not hold with a sign, a float of four bytes, a field
    // under a condition, an instance that is read elsewhere, a place, and
    // what is no number.
    holds(
        "
        long => -
        long + 1 => -
        signed - 1 => -
        signed * a => -
        single => -
        single * 2 => -
        perhaps => -
        elsewhere => -
        _io.pos => -
        raw => -
        [a, 1] => -
        list.last => -
        ",
    );
}

#[test]
fn a_number_under_a_condition_is_recorded_where_it_holds() {
    let source = described(
        "
seq: [{id: a, type: u1}, {id: list, type: u1, repeat: expr, repeat-expr: a}]
instances:
  half: {value: a / 2, if: a > 1}
  after: {value: half + 1}
  third: {value: 'list[2]', if: a != 1}
  asked: {value: a, if: 'list[1] == 5'}
",
    );
    let lowered = lowered(&source);
    table(
        "
        00 =>
        01 09 =>
        02 0905 => t/half 1, t/asked 2
        03 090506 => t/half 1, t/third 6, t/asked 3
        03 090606 => t/half 1, t/third 6
        ",
        |cells| recorded(&lowered, &bytes(cells[0])),
    );
    computes(
        &source,
        &Functions::default(),
        r#"
        02 0905 => {"a":2,"list":[9,5],"half":1,"after":2,"asked":2}; third (t/third): it cannot be worked out: index 2 out of range for length 2
        "#,
    );
}

/// Where the numbers are and what follows is told apart: those of an array
/// of structures, of one inside another, and of a type that is read inside
/// itself.
#[test]
fn each_structure_records_its_own() {
    let source = described(
        "
seq: [{id: list, type: one, repeat: expr, repeat-expr: 2}, {id: last, type: one}]
instances: {none: {value: 7}}
types:
  one:
    seq: [{id: a, type: u1}, {id: next, type: one, if: a > 9}]
    instances: {less: {value: a - 1}, text: {value: '\"x\"'}}
",
    );
    let lowered = lowered(&source);
    let input = bytes("01 0a 02 03");
    assert_eq!(
        recorded(&lowered, &input),
        "t::one/less 0, t::one/less 1, t::one/less 9, t::one/less 2, t/none 7"
    );
    computes(
        &source,
        &Functions::default(),
        r#"
        01 0a 02 03 => {"list":[{"a":1,"less":0,"text":"x"},{"a":10,"next":{"a":2,"less":1,"text":"x"},"less":9,"text":"x"}],"last":{"a":3,"less":2,"text":"x"},"none":7}
        "#,
    );
}

/// What is worked out for a number is worked out once, whatever names it.
#[test]
fn a_number_that_others_name_is_kept() {
    let source = described(
        "
seq: [{id: a, type: u1}]
instances: {sum: {value: a * a + 1}, twice: {value: sum + sum}, thrice: {value: sum * 3}}
",
    );
    let lowered = lowered(&source);
    let mut products = 0;
    rule(&lowered, "t").body.each(&mut |op| {
        products += format!("{op:?}").matches("Mul, Slot(0), Slot(0)").count()
            * usize::from(matches!(op, Op::Let { .. } | Op::Worth { .. }));
    });
    assert_eq!(products, 1);
    assert_eq!(
        recorded(&lowered, &[3]),
        "t/sum 10, t/twice 20, t/thrice 30"
    );
}

#[test]
fn a_rule_that_would_keep_too_many_numbers_leaves_the_rest() {
    // Each is named by the next one: a slot each.
    let chain = |count: usize| {
        let more = numbered(1..count, "", "  v#: {value: v#- * 2 % 251 + a}\n");
        described(&format!(
            "\nseq: [{{id: a, type: u1}}]\ninstances:\n  v0: {{value: a}}\n{more}"
        ))
    };
    let of = |count: usize| {
        let lowered = lowered(&chain(count));
        let recorded = recorded(&lowered, &[7]);
        let written = written(
            &library(&chain(count)),
            &lowered,
            &Functions::default(),
            &[7],
        );
        assert!(written.unwrap().unwrap().json.contains("\"v3\":"));
        (recorded.split(", ").count(), rule(&lowered, "t").slots)
    };
    assert_eq!(of(20), (20, 19));
    let (recorded, slots) = of(60);
    assert!((30..60).contains(&recorded), "{recorded}");
    assert!(slots <= 32, "{slots}");
}

/// What is read is read as if nothing were recorded: a rule that would keep
/// too many numbers records none, and is not refused.
#[test]
fn a_rule_that_would_keep_too_many_fields_records_none() {
    let of = |fields: usize, instances: &str| {
        let source = described(&format!(
            "
seq: [{{id: in, type: in}}, {{id: x, size: in.last.z}}]
types:
  in:
    seq:
{}      - {{id: last, type: last}}
    instances:
{instances}
  last: {{seq: [{{id: z, type: u1}}], instances: {{more: {{value: z + 1}}}}}}
",
            numbered(0..fields, "", "      - {id: f#, type: u1}\n")
        ));
        let (library, lowered) = (library(&source), lowered(&source));
        let input = vec![1; fields + 2];
        let written = written(&library, &lowered, &Functions::default(), &input);
        assert!(written.unwrap().is_some());
        (
            rule(&lowered, "t::in").slots,
            recorded(&lowered, &input).replace("t::", ""),
        )
    };
    let sum = |name: &str, fields: Range<usize>| {
        let sum = numbered(fields, " + ", "f#");
        format!("      {name}: {{value: {sum}}}\n")
    };
    // One slot is that of `last.z`, which `x` is read by.
    let more = "last/more 2";
    let whole = (32, format!("{more}, in/sum 31"));
    assert_eq!(of(31, &sum("sum", 0..31)), whole);
    assert_eq!(of(32, &sum("sum", 0..32)), (1, more.into()));
    let sums = sum("low", 0..20) + &sum("high", 20..40);
    assert_eq!(of(40, &sums), (1, more.into()));
}

/// Where writing the plan again takes more steps than a try may, the one
/// that was written without them is the one that reads.
#[tag(slow)]
#[test]
fn where_they_take_too_long_to_write_none_is_recorded() {
    // Each value names the next one four times and divides by it: it is
    // written out at each place, in the size of a field.
    let values = numbered(0..7, "", "  v#: {value: 'v#+ / v#+ + v#+ / v#+'}\n");
    let of = |sizes: &[usize]| {
        let read = numbered(sizes.iter().copied(), "", "  - {size: v#}\n");
        lower_counted(&library(&described(&format!(
            "\nseq:\n  - {{id: a, type: u1}}\n{read}instances:\n{}",
            values.replace("v7", "a")
        ))))
    };
    // As many fields as one try can write, the longest first.
    let (none, mut sizes) = (of(&[]).1, Vec::new());
    let mut left = MAX_TRY - none;
    for size in 0..7 {
        let takes = of(&[size]).1 - none;
        sizes.extend(vec![size; left / takes]);
        left %= takes;
    }
    let input = vec![4; 1 + 2 * sizes.len()];
    let lowered = of(&sizes).0.unwrap();
    assert!(run(&lowered.plan, &input).unwrap().is_some());
    assert_eq!(recorded(&lowered, &input), "");
    let all = "t/v6 2, t/v5 2, t/v4 2, t/v3 2, t/v2 2, t/v1 2, t/v0 2";
    assert_eq!(recorded(&of(&sizes[..1]).0.unwrap(), &input), all);
}

/// A type that nests in itself is read as deep as if it computed nothing. Its
/// numbers are recorded where it does not: here, as the first type.
#[test]
fn a_type_that_nests_goes_no_deeper_for_its_numbers() {
    let fields = numbered(0..20, "", "  - {id: f#, type: u1}\n");
    let of = |instances: &str| {
        // In itself, and in another type that it holds.
        let [alone, through] = ["t", "via"].map(|next| {
            let lowered = lowered(&described(&format!(
                "
seq:
  - {{id: a, type: u1}}
{fields}  - {{id: next, type: {next}, if: a > 1}}
{instances}types: {{via: {{seq: [{{id: t, type: t}}]}}}}
"
            )));
            let input = [[2; 21], [1; 21]].concat();
            let depth = rule(&lowered, "t@again").depth();
            (depth, recorded(&lowered, &input))
        });
        assert_eq!(alone, through);
        alone
    };
    let (depth, none) = of("");
    assert_eq!(none, "");
    let flat = "instances: {flat: {value: a + 1}}\n";
    assert_eq!(of(flat), (depth, "t/flat 2, t/flat 3".into()));
    // So many numbers kept are one level more.
    let sum = numbered(0..20, " + ", "f#");
    let sum = format!("instances: {{sum: {{value: {sum}}}}}\n");
    assert_eq!(of(&sum), (depth, "t/sum 40".into()));
}

/// A number is that of the structure that it is recorded in, wherever it
/// stands there. The evaluator, when each value is asked of it, takes none.
#[test]
fn a_number_is_that_of_its_structure_and_the_evaluator_takes_none() {
    let library = library(&described(
        "
seq: [{id: a, type: u1}, {id: in, type: in}]
instances: {v: {value: a + 1}, w: {value: a + 2}}
types: {in: {seq: [{id: b, type: u1}], instances: {x: {value: b * 2}}}}
",
    ));
    let lowered = made(&library).unwrap();
    let input = [5, 7];
    let parsed = run(&lowered.plan, &input).unwrap().unwrap();
    let known = Known::of(&library, &lowered).unwrap();
    let data = |parsed: &Parsed, known: Known| {
        let data = with_computed((&library, &Arc::new(known)), &lowered, parsed, &input);
        data.unwrap().json
    };
    let read = r#"{"a":5,"in":{"b":7,"x":14},"v":6,"w":7}"#;
    assert_eq!(data(&parsed, known.clone()), read);
    // `v` before the structure that stands beside it.
    let mut moved = parsed.clone();
    let at = moved.spans.iter().position(|span| span.start == 6).unwrap();
    let v = moved.spans.remove(at);
    moved.spans.insert(1, v);
    assert_eq!(data(&moved, known.clone()), read);
    // Another number than the one that the file has.
    moved.spans[1].start = 60;
    assert_eq!(data(&moved, known.clone()), read.replace(":6", ":60"));
    assert_eq!(data(&moved, known.by_name_only()), read);
}

/// Where the elements of an array are written down, all is learnt again, and
/// each rule is held to what it was all the same.
#[test]
fn numbers_are_recorded_beside_an_array_that_is_written_down() {
    let sum = |from: usize| numbered(from..from + 20, " + ", "f#");
    let fields = numbered(0..40, ", ", "{id: f#, type: u1}");
    let lowered = lowered(&described(
        &"
seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 3}, {id: big, type: big, if: 'x[0].a == 0'}]
types:
  big: {seq: [FIELDS], instances: {low: {value: LOW}, high: {value: HIGH}}}
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i == 2 and _parent.x[0].a == 5'}]
    instances: {twice: {value: a * 2}}
"
        .replace("FIELDS", &fields)
        .replace("LOW", &sum(0))
        .replace("HIGH", &sum(20)),
    ));
    let plan = format!("{:?}", lowered.plan.rules);
    assert!(plan.contains("Make { make"), "{plan}");
    let twice = "t::p/twice 10, t::p/twice 12, t::p/twice 14";
    assert_eq!(recorded(&lowered, &[5, 6, 7, 8]), twice);
}

/// The library that is read is not always the one that was given: a value
/// that is made of what is read later is written where it is asked for.
#[test]
fn numbers_are_recorded_beside_a_value_that_is_written_elsewhere() {
    let lowered = lowered(&described(
        "
seq: [{id: x, type: p}, {id: l, type: u1}, {id: z, size: x.v}]
types: {p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.l}, w: {value: a + 1}}}}
",
    ));
    assert_eq!(recorded(&lowered, &[4, 1, 0]), "t::p/w 5");
}

/// A report counts the fields that a file has.
#[test]
fn a_number_is_not_counted_as_one_more_field() {
    let row = |instances: &str| {
        let source = format!("\nseq: [{{id: a, type: u1}}]\ninstances: {{{instances}}}\n");
        lowering(
            &[("t.ksy".into(), Ok(Ok(lowered(&described(&source)))))],
            &[],
        )
    };
    assert_eq!(row("v: {value: a + 1}"), row("v: {value: '\"v\"'}"));
}

/// Which copy of a type a file has read is asked by an instance that the
/// lowering adds: the description has none of that name.
#[test]
fn what_asks_which_copy_of_a_type_was_read_is_not_recorded() {
    let source = r#"
seq:
  - {id: n, type: u1}
  - {id: x, type: {switch-on: n, cases: {1: taker(5), 2: 'taker("a")'}}}
  - {id: z, size: x.as<taker>.len}
instances:
  v: {value: '$'}
types:
  taker: {params: [{id: p, type: any}], seq: [{id: len, type: u1}]}
"#;
    records(&described(source), "02 01 07", "n + 1 => t/v 3");
}

/// Fields of several widths, at the bounds of 64 bits more often than not,
/// and instances made of them and of one another.
fn drawn_numbers(c: &mut Choices) -> (String, Vec<u8>) {
    let mut named: Vec<String> = Vec::new();
    let (mut seq, mut input) = (String::new(), Vec::new());
    for at in 0..1 + c.below(4) {
        let ty = c.pick(&["u1", "s1", "u4", "s4", "u8", "s8", "f8"]);
        let count = c.pick(&[0, 0, 1, 3]);
        let repeated = format!(", repeat: expr, repeat-expr: {count}");
        seq += &format!(
            "  - {{id: f{at}, type: {ty}{}}}\n",
            if count > 0 { &repeated } else { "" }
        );
        for _ in 0..count.max(1) {
            let float = c.pick(&[0.0f64, -0.0, 1.5, -2.0, 1e300, f64::INFINITY, f64::NAN]);
            let word = match ty {
                "f8" => float.to_bits(),
                _ => c.pick(&[0, 1, 2, 63, u64::MAX, 1 << 63, (1 << 63) - 1, 0x8000_0000]),
            };
            let width = ty[1..].parse::<usize>().unwrap();
            input.extend_from_slice(&word.to_le_bytes()[..width]);
        }
        match count {
            0 => named.push(format!("f{at}")),
            _ => {
                named.push(format!("f{at}[{}]", c.below(count + 1)));
                named.push(format!("f{at}.size"));
            }
        }
    }
    let mut instances = String::new();
    for at in 0..1 + c.below(5) {
        let mut value = named[c.below(named.len())].clone();
        for _ in 0..c.below(4) {
            let other = match c.one_in(3) {
                true => c
                    .pick(&["0", "1", "3", "255", "63", "9223372036854775807"])
                    .into(),
                false => named[c.below(named.len())].clone(),
            };
            let op = c.pick(&[
                "+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "<", "==", "?",
            ]);
            value = match op {
                "?" => format!("({value} > {other} ? {value} : {other})"),
                _ => format!("({value} {op} {other})"),
            };
        }
        let cond = match c.one_in(4) {
            true => format!(", if: '{} > 1'", named[c.below(named.len())]),
            false => String::new(),
        };
        instances += &format!("  v{at}: {{value: '{value}'{cond}}}\n");
        named.push(format!("v{at}"));
    }
    (
        described(&format!("\nseq:\n{seq}instances:\n{instances}")),
        input,
    )
}

/// Whatever is recorded, the evaluator says the same: `written` compares
/// the two.
#[tag(drawn)]
#[test]
fn what_is_recorded_is_what_the_evaluator_gives() {
    let (read, some) = (Cell::new(0), Cell::new(0));
    drawn(600, 400, |c| {
        let (source, input) = drawn_numbers(c);
        // An operation may mean nothing between these: a mask of a float.
        let Some(library) = import(&source).ok().map(Library::alone) else {
            return;
        };
        let lowered = made(&library).unwrap_or_else(|why| panic!("{why:?}\n{source}"));
        let data = written(&library, &lowered, &Functions::default(), &input);
        assert!(matches!(data, Ok(Some(_))), "{source}");
        read.set(read.get() + 1);
        some.set(some.get() + usize::from(!recorded(&lowered, &input).is_empty()));
    });
    assert!(read.get() > 100, "{read:?}");
    assert!(some.get() * 2 > read.get(), "{some:?} of {read:?}");
}
