//! Lists of whole numbers beside lists of floats: they are lists of floats
//! then, as a whole number beside a float is a float. The values are those of
//! Kaitai's reader in Python.

use trame_testing::engines::read;

/// The value of an instance, and whether a condition of the plan on the same
/// expression holds: `a` is 3 and 5, `b` 1.5 and 2, `n` 2.
#[track_caller]
fn both(expr: &str, holds: &str) -> String {
    let read = read(
        &format!(
            "
meta: {{id: t, endian: le}}
seq:
  - {{id: n, type: u1}}
  - {{id: a, type: u2, repeat: expr, repeat-expr: 2}}
  - {{id: b, type: f4, repeat: expr, repeat-expr: 2}}
  - {{id: there, size: 0, if: '{expr} {holds}'}}
enums: {{e: {{2: two, 3: three}}}}
instances:
  v: {{value: '{expr}'}}
"
        ),
        b"\x02\x03\0\x05\0\0\0\xc0\x3f\0\0\0\x40",
    );
    assert!(read.contains(r#""there""#), "{expr} {holds}: {read}");
    let (_, value) = read.split_once(r#""v":"#).expect(&read);
    value.trim_end_matches('}').to_string()
}

#[test]
fn whole_numbers_beside_floats_are_divided_as_floats() {
    for (expr, value) in [
        ("(n == 2 ? a : b).first / 4", "0.75"),
        ("(n == 2 ? [n, 300] : b).first / 4", "0.5"),
        ("(n == 2 ? [n, 300] : [1.5]).first / 4", "0.5"),
        ("(n == 2 ? [2, 3] : [1.5]).first / 4", "0.5"),
        ("(n == 1 ? b : a).last / 4", "1.25"),
        ("[n, 1.5].first / 4", "0.5"),
    ] {
        assert_eq!(both(expr, &format!("== {value}")), value, "{expr}");
    }
}
