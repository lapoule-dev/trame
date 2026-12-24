//! Shifts by any count: what a number is once it is shifted by 64 and more,
//! and a count below zero, which has no value.
//!
//! What is expected is what the reader that Kaitai writes in Python gives.

use trame_testing::lowering::{data_of, lowered};

/// A description of a few numbers, and a field that is there when a
/// condition on them holds.
fn asking(cond: &str) -> String {
    format!(
        "meta: {{id: t, endian: le}}
seq:
  - {{id: a, type: s8}}
  - {{id: u, type: u8}}
  - {{id: n, type: u1}}
  - {{id: s, type: s1}}
  - {{id: there, size: 0, if: '{cond}'}}
"
    )
}

/// Whether the condition holds of `a`, which is `u` as well, and of `n`,
/// which is `s` as well: nothing when there is no match.
fn holds(cond: &str, a: i64, n: u8) -> Option<bool> {
    let input = [&a.to_le_bytes()[..], &a.to_le_bytes(), &[n, n]].concat();
    match data_of(&lowered(&asking(cond)), &input).as_str() {
        "no match" => None,
        data => Some(data.contains("there")),
    }
}

#[test]
fn a_number_is_shifted_by_as_much_as_is_said() {
    let least = i64::MIN;
    for (cond, a, n) in [
        ("a >> n == 0", 5, 64),
        ("a >> n == 0", i64::MAX, 63),
        ("a >> n == 0", i64::MAX, 255),
        ("a >> n == -1", least, 63),
        ("a >> n == -1", least, 64),
        ("a >> n == -1", -5, 200),
        ("a >> 64 == -1", -5, 0),
        ("a >> 1000 == 0", 5, 0),
        ("a >> s == 2", 5, 1),
        ("a >> u == 0", 63, 0),
        ("a >> u == 0", 64, 0),
        // Not one of eight bytes that has no sign, nor what 64 bits do not
        // hold.
        ("u >> n == 1", -5, 63),
        ("u >> n == 0", -5, 64),
        ("u >> n == 0", -5, 255),
        ("(u * 256) >> n == u", -5, 8),
        ("(u * 256) >> n == u >> 56", -5, 64),
        ("(u * 256) >> n == 1", -5, 71),
        ("(u * 256) >> n == 0", -5, 72),
        ("(u * 256) >> n == 0", -5, 192),
        ("(0 - u) >> n == -1", -5, 64),
        ("(0 - u) >> n == -1", -5, 130),
        ("(0 - u * 256) >> n == 0 - u", -5, 8),
        // To the left, in full.
        ("u << n > u", 5, 70),
        ("(u << n) >> n == u", 5, 70),
        ("(u << n) >> 64 == u", 5, 64),
        ("(u << n) >> 100 == u >> 37", i64::MAX, 63),
        ("u << n == 0", 0, 200),
        ("(u - 6) << n < u - 6", 5, 80),
    ] {
        assert_eq!(holds(cond, a, n), Some(true), "{cond} {a} {n}");
        let not = format!("not ({cond})");
        assert_eq!(holds(&not, a, n), Some(false), "{cond} {a} {n}");
    }
}

/// 64 bits keep of a number shifted to the left what they keep of a product:
/// its low bits.
#[test]
fn what_is_shifted_out_to_the_left_is_not_kept() {
    let size = |n: u8| {
        let sized = "meta: {id: t}\nseq: [{id: n, type: u1}, {id: x, size: 1 + (3 << n)}]\n";
        data_of(&lowered(sized), &[&[n][..], &[0; 9]].concat())
    };
    assert_eq!(size(1), r#"{"n":1,"x":"00000000000000"}"#);
    for n in [64, 65, 127, 128, 255] {
        assert_eq!(size(n), format!(r#"{{"n":{n},"x":"00"}}"#));
    }
}

#[test]
fn a_shift_by_less_than_nothing_is_no_match_where_it_is_looked_for() {
    for op in ["<<", ">>"] {
        for of in ["a", "u", "(u * 256)", "5"] {
            for by in ["s", "(n - 256)", "(0 - u)", "-1"] {
                let cond = format!("({of} {op} {by}) == 0");
                assert_eq!(holds(&cond, 1, 0xff), None, "{cond}");
                assert_eq!(
                    holds(&format!("n == 0 and {cond}"), 1, 0xff),
                    Some(false),
                    "{cond}"
                );
            }
        }
    }
}

/// Past 128 bits there is no match: the data has no such number either.
#[test]
fn what_128_bits_do_not_hold_is_no_match() {
    assert_eq!(holds("u << n > 0", 5, 125), None);
    assert_eq!(holds("u << n > 0", -5, 64), None);
    assert_eq!(holds("u << n > 0", 1, 192), None);
}

/// A count that is from 0 to 63 by what it is worked out from is asked
/// nothing: what a plan does with it is one operation.
#[test]
fn a_count_that_can_only_be_one_of_a_plan_is_written_as_it_is() {
    let plan = |cond: &str| format!("{:?}", lowered(&asking(cond)).plan);
    for (op, with) in [("<<", "Shl"), (">>", "Shr")] {
        for by in ["0", "3", "63", "(n & 63)", "(n % 64)", "(n > 5 ? 1 : 2)"] {
            let [shifted, other] = [op, "^"].map(|op| plan(&format!("(a {op} {by}) & 1 == 1")));
            assert!(shifted.contains(with), "{op} {by}");
            assert_eq!(shifted.replace(with, "Xor"), other, "{op} {by}");
        }
    }
}
