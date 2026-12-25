//! Strings and bytes that a description makes, hands and chooses, as values
//! of a plan: descriptions lowered, and the plans run on bytes by the
//! reference engine.
//!
//! What an expression is is seen in the data as a field `same`, of no byte,
//! that is read only when a condition holds.

use trame_core::lower::{Lowered, MAX_PIECES, lower};
use trame_core::model::Repeat;
use trame_core::plan::{self, Op};
use trame_testing::lowering::{
    data_of, held, holds, library, lowered, numbered, places, reads, refused, refuses, same, slots,
    whether,
};
use trame_testing::tables::table;

/// How many times the rules of a plan write what makes bytes.
fn makes(source: &str) -> usize {
    let mut made = 0;
    for rule in &lowered(source).plan.rules {
        rule.body
            .each(&mut |op| made += usize::from(matches!(op, Op::Make { .. })));
    }
    made
}

/// How many bytes a field of this name has in some data, or the data when it
/// has no such field.
fn sized(name: &str, data: &str) -> String {
    match data.split_once(&format!("\"{name}\":\"")) {
        Some((_, rest)) => (rest.find('"').unwrap() / 2).to_string(),
        None => data.to_string(),
    }
}

/// A string, a number, a string of ASCII, two bytes, and a condition.
const ASKED: &str = "
meta: {id: t, endian: le, encoding: ASCII}
seq: [{id: s, type: strz, encoding: UTF-8}, {id: n, type: s1}, {id: d, type: strz}, {id: b, terminator: 0}, {id: same, size: 0, if: '$'}]
instances: {full: {value: s + d}, twice: {value: full + full}}
";

/// Holds whether conditions hold of `s, n, d`, where `b` is 0x41 and 0x42:
/// `condition => s, n, d => true`.
#[track_caller]
fn asked(lines: &str) {
    table(lines, |cells| {
        let [cond, values] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let values: Vec<&str> = values.split(',').map(str::trim).collect();
        let n: i8 = values[1].parse().unwrap();
        let input = [
            values[0].as_bytes(),
            &[0, n as u8],
            values[2].as_bytes(),
            b"\0AB\0",
        ];
        same(&lowered(&ASKED.replace('$', cond)), &input.concat())
    });
}

#[test]
fn what_is_made_is_measured_and_writes_a_number() {
    asked(
        r#"
        (s + d).length == 5 => abc, 0, 12 => true
        => abc, 0, 123 => false
        # In characters, not in bytes.
        => aéω, 0, 12 => true
        (s + d).length == 0 => , 0, => true
        (s + "--" + d).length == 6 => ab, 0, 12 => true
        s.reverse.length == 3 and s.substring(1, 3).length == 2 => aéω, 0, => true
        f"{s}={n}".length == 7 => abc, -12, => true
        # A number is written in decimal.
        n.to_s.reverse == "821-" and n.to_s.length == 4 => , -128, => true
        n.to_s.reverse == "0" and n.to_s.length == 1 => , 0, => true
        n.to_s.reverse == "721" => , 127, => true
        n.to_s.reverse == "01" => , 10, => true
        (n * 1000).to_s.to_i == n * 1000 => , -128, => true
        => , 0, => true
        => , 99, => true
        # A string that is made writes one, or has no answer.
        (d + "5").to_i == 1235 => , 0, 123 => true
        d.reverse.to_i == 321 => , 0, 123 => true
        => , 0, => no match
        d.substring(1, 3).to_i == 23 => , 0, 1234 => true
        (s + d).to_i(16) == 0xab12 => ab, 0, 12 => true
        ("-" + d).to_i == -12 => , 0, 12 => true
        (s + d).to_i == 0 => x, 0, 12 => no match
        s == "1" and (s + d).to_i == 112 => x, 0, 12 => false
        => 1, 0, 12 => true
        # A part is between places that are worked out, and is whole.
        s.substring(n, s.length).length == 3 - n => aéω, 1, => true
        => aéω, 3, => true
        => aéω, 4, => no match
        => aéω, -1, => no match
        s.substring(2, n).length == 0 => abcd, 1, => no match
        (s + d).substring(1, 4).reverse.substring(0, 2).length == 2 => ab, 0, 12 => true
        # A computed instance is asked as what it makes.
        full.length == 3 and twice.length == 6 and full.to_i(16) == 0xab1 => ab, 0, 1 => true
        full.reverse.to_i == 21 and full.to_b("UTF-8")[1] == 0x32 => 1, 0, 2 => true
        "#,
    );
    // A number of 64 bits is written as it is read. One that may be either,
    // of a sign or of none, is written as what it is.
    holds(
        "{meta: {id: t, endian: le}, seq: [{id: u, type: u8}, {id: i, type: s8}, {id: same, size: 0, if: $}]}",
        "
        u.to_s.length == 20 and i.to_s.length == 2 => ff*16 => true
        u.to_s.length == 19 and i.to_s.length == 20 => 00*7 80 00*7 80 => true
        '(i < 0 ? i : u).to_s.length == 2' => ff*16 => true
        '(i < 0 ? u : i).to_s.length == 20' => ff*16 => true
        '(i < 0 ? i : u).to_s.length == 1 and (i < 0 ? u : i).to_s.length == 1' => 05 00*7 05 00*7 => true
        ",
    );
}

#[test]
fn bytes_are_read_as_text_and_text_is_written_as_bytes() {
    asked(
        r#"
        b.to_s("ASCII").length == 2 and b.to_s("UTF-16LE").length == 1 => , 0, => true
        b.to_s("UTF-32LE").length == 1 => , 0, => no match
        s.to_b("UTF-8").length == 5 and s.to_b("UTF-16BE").length == 6 => aéω, 0, => true
        s.to_b("UTF-16BE")[n] == 0xe9 => aéω, 3, => true
        => aéω, 6, => no match
        s.to_b("UTF-16BE")[3] == 0xe9 and s.to_b("UTF-16LE").first == 0x61 => aéω, 0, => true
        s.to_b("UTF-16LE").last == 3 and s.to_b("UTF-16LE").max == 0xe9 => aéω, 0, => true
        s.to_b("UTF-16LE").min == 0 => aéω, 0, => true
        # What an encoding cannot write.
        s.to_b("ASCII").length == 3 => aéω, 0, => no match
        => abc, 0, => true
        # Numbers that are worked out, each of which is a byte.
        [65, n + 64].to_s("ASCII").length == 2 => , 2, => true
        => , 64, => no match
        => , -65, => no match
        "#,
    );
    // Of a string in UTF-16, the text is what is joined. Half of a pair is
    // no text.
    holds(
        &ASKED.replace("UTF-8", "UTF-16LE"),
        r#"
        (s + d).length == 4 and (s + d).to_b("UTF-8").length == 8 => 6100e900 3dd800de 0000 00 '1' 00 00 => true
        => 6100e900 3dd8 0000 00 '1' 00 00 => no match
        "#,
    );
}

#[test]
fn a_value_is_made_only_when_the_bytes_read_are_not_it() {
    let chain = |times| format!("(s{}).length == 1 => ", ".reverse".repeat(times));
    let lines = format!(
        "
        s.length + d.to_i + b.length == 1 => 0
        s == s or s < s + \"a\" => 0
        (s + d).length == 1 => 1
        # As many changes as are made at once.
        {}1
        {}2
        ",
        chain(16),
        chain(17)
    );
    table(&lines, |cells| {
        makes(&ASKED.replace('$', cells[0])).to_string()
    });
    // An instance is made once whatever it is asked: here the part of the
    // string, and the string that is made with it.
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: u1}, {id: s, type: strz}, {id: same, size: 0, if: '$'}]
instances: {v: {value: 's.substring(0, n) + \"y\"'}}
";
    for (cond, expected, made) in [
        ("v == s and v == v and v.length == 3", "true", 2),
        ("v != s or v.length == 2", "false", 2),
        (r#"v < s or v.substring(n, 3) == "y""#, "true", 3),
    ] {
        let source = source.replace('$', cond);
        assert_eq!(same(&lowered(&source), b"\x02aby\0"), expected, "{cond}");
        assert_eq!(makes(&source), made, "{cond}");
    }
    // So many pieces are joined, and no more.
    let joined = |pieces: usize| {
        let cond = format!("f\"{}\".length == {pieces}", "{n}".repeat(pieces));
        ASKED.replace('$', &cond)
    };
    assert_eq!(same(&lowered(&joined(MAX_PIECES)), b"\0\x05\0\0"), "true");
    let more = format!("t/same: expr/a string joined from more than {MAX_PIECES} pieces");
    assert_eq!(refused(&joined(MAX_PIECES + 1)), [more]);
}

#[test]
fn what_another_structure_makes_is_asked_of_it() {
    // By the structure that holds it, and by one that it holds.
    holds(
        "
meta: {id: t, encoding: UTF-8}
seq: [{id: h, type: head}, {id: same, size: 0, if: h.full.length == 3 and h.full.to_i(16) == 0xab1}]
types: {head: {seq: [{id: a, type: strz}, {id: b, type: strz}], instances: {full: {value: a + b}}}}
",
        "
        'ab' 00 '1' 00 => true
        'ab' 00 '2' 00 => false
        ",
    );
    holds(
        "
meta: {id: t, encoding: UTF-8}
seq: [{id: a, type: strz}, {id: b, type: strz}, {id: body, type: body}]
instances: {full: {value: a + b}}
types: {body: {seq: [{id: same, size: 0, if: _parent.full.length == 3 and _root.full.reverse.to_i == 21}]}}
",
        "
        '1' 00 '20' 00 => true
        '12' 00 '0' 00 => true
        '01' 00 '2' 00 => false
        '12' 00 00 => false
        ",
    );
}

#[test]
fn what_cannot_be_made_is_no_match_only_where_it_is_used() {
    // Made in the structure that asks for it, and in the one above, which
    // hands it whether it is used or not.
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: u1}, {id: s, type: strz}, {id: body, type: body}]
instances: {part: {value: 's.substring(0, 2)'}}
types: {body: {seq: [{id: same, size: 0, if: '$'}]}}
";
    holds(
        source,
        "
        _parent.n == 2 and _parent.s.substring(0, 2).length == 2 => 02 'ab' 00 => true
        => 02 'a' 00 => no match
        => 01 'a' 00 => false
        _parent.n == 2 and _parent.part.length == 2 => 02 'ab' 00 => true
        => 02 'a' 00 => no match
        => 01 'a' 00 => false
        _parent.part.reverse.to_i == 21 => 02 '123' 00 => true
        ",
    );
    // Where it starts and how many bytes it is are handed together.
    assert_eq!(
        makes(&source.replace('$', "_parent.part.reverse.to_i == 21")),
        2
    );
}

/// A number, a string, a condition and a part of the string.
const CHOOSING: &str = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: u1}, {id: s, type: strz}, {id: same, size: 0, if: '$'}]
instances: {part: {value: 's.substring(0, 2)'}, some: {value: s, if: n == 2}}
";

#[test]
fn a_value_is_made_only_where_its_condition_holds() {
    // Whether what is chosen is a number or a string.
    for cond in [
        "n == 2 ? part.length == 2 : s.reverse.length == 1",
        "(n == 2 ? part : s.reverse).reverse.length == n",
        "(s + (n == 2 ? part : s.reverse)).length == n + n",
        "(s + (n != 2 ? s.reverse : part)).length == n + n",
    ] {
        holds(
            &CHOOSING.replace('$', cond),
            "
            02 'ab' 00 => true
            02 'a' 00 => no match
            01 'a' 00 => true
            01 'ab' 00 => false
            ",
        );
    }
    // One that was made under a condition is made again outside it.
    let source = CHOOSING.replace('$', "(n == 2 and part.length == 1) or part.length == 2");
    holds(&source, "02 'ab' 00 => true\n01 'ab' 00 => true");
    assert_eq!(makes(&source), 2);
    // An instance whose `if` does not hold has no value, and nothing is
    // made of it.
    holds(
        &CHOOSING.replace("some: {value: s", "some: {value: part"),
        "
        n == 3 or some.reverse.length == 2 => 02 'ab' 00 => true
        => 01 'ab' 00 => no match
        => 03 'a' 00 => true
        ",
    );
}

#[test]
fn a_string_is_made_in_each_round_of_a_loop() {
    reads(
        "
meta: {id: t, encoding: UTF-8}
seq: [{id: x, type: item, repeat: eos}]
types: {item: {seq: [{id: s, type: strz}, {id: body, size: 'f\"{s}{s.reverse}\".length'}]}}
",
        r#"
        'ab' 00 'wxyz' 'a' 00 'vw' 00 'c' 00 '45'
            => {"x":[{"s":"ab","body":"7778797a"},{"s":"a","body":"7677"},{"s":"","body":""},{"s":"c","body":"3435"}]}
        "#,
    );
    // What all the rounds make is bounded as what a run decodes is.
    let doubled = |levels: usize| {
        let instances = numbered(1..=levels, "", ", p#: {value: p#- + p#-}");
        lowered(&format!(
            "{{meta: {{id: t, encoding: UTF-8}}, seq: [{{id: s, size-eos: true, type: str}}, {{id: same, size: 0, \
             if: p{levels}.length > 0}}], instances: {{p0: {{value: s + s}}{instances}}}}}"
        ))
    };
    let input = vec![b'a'; 1 << 16];
    assert_eq!(same(&doubled(3), &input), "true");
    let most = (4 << 20) + 16 * (1 << 16);
    let error = Err(plan::Error::TooMuchDecoded { most });
    assert_eq!(plan::run(&doubled(6).plan, &input), error);
}

#[test]
fn a_made_value_that_is_not_there_is_like_no_other() {
    // As one that is read: only `!=` holds of it. Nothing is made of it, and
    // it is not before another, which is no match.
    let made = CHOOSING.replace("some: {value: s", "some: {value: s.reverse");
    holds(
        &made,
        r#"
        some == s and some <= s and s == some => 02 'aba' 00 => true
        some == s or s == some => 01 'aba' 00 => false
        some <= s => 01 'aba' 00 => no match
        some < s or some != s => 02 'aba' 00 => false
        some != s => 01 'aba' 00 => true
        some == "aba" and some > "ab" => 02 'aba' 00 => true
        some == "aba" => 01 'aba' 00 => false
        some > "ab" => 01 'aba' 00 => no match
        some + s == s + s => 02 'aba' 00 => true
        => 01 'aba' 00 => no match
        "#,
    );
    // So is one that names what is read, and one that names what is written.
    let named = r#"some == s and some == "aba" and some > "ab""#;
    holds(CHOOSING, &format!("{named} => 02 'aba' 00 => true"));
    let named = named
        .replace(r#" and some > "ab""#, "")
        .replace("and", "or");
    holds(CHOOSING, &format!("{named} => 01 'aba' 00 => false"));
    assert_eq!(makes(&CHOOSING.replace('$', &named)), 0);
    let written = CHOOSING.replace("some: {value: s", "some: {value: '\"aba\"'");
    holds(
        &written,
        "
        some == s => 02 'aba' 00 => true
        => 02 'abb' 00 => false
        => 01 'aba' 00 => false
        some < s => 02 'abb' 00 => true
        => 02 'aba' 00 => false
        => 01 'abb' 00 => no match
        ",
    );
    // One that is made of itself is refused.
    let itself = CHOOSING.replace("some: {value: s", "some: {value: (s + some).reverse");
    refuses(&itself, "some == s => t/same: instance/defined by itself");
}

/// A string, a number, bytes, and a field that is handed something.
const HANDING: &str = "
meta: {id: t, encoding: UTF-8}
seq: [{id: s, type: strz}, {id: n, type: u1}, {id: b, size: 2}, {id: x, type: 'one($)'}]
";

#[test]
fn a_parameter_is_handed_on_and_asked_from_outside() {
    // From one type to another.
    let on = HANDING.to_owned()
        + "
types:
  one: {params: [{id: p, type: str}], seq: [{id: y, type: two(p)}]}
  two: {params: [{id: q, type: str}], seq: [{id: same, size: 0, if: q.length == 2 and q == _root.b.to_s(\"ASCII\")}]}
";
    holds(
        &on,
        r#"
        s => 'ab' 00 01 'ab' => true
        => 'ab' 00 01 'ba' => false
        => 'aba' 00 01 'ab' => false
        s.reverse => 'ab' 00 01 'ba' => true
        => 'ab' 00 01 'ab' => false
        s + "" => 'ab' 00 01 'ab' => true
        => 'ab' 00 01 'ba' => false
        "#,
    );
    // Of a structure that was handed it, and of the one above.
    holds(
        "
meta: {id: t, encoding: UTF-8}
seq: [{id: s, type: strz}, {id: x, type: one(s.reverse)}, {id: same, size: 0, if: 'x.p.length == 2 and x.p == \"ab\" and x.q.length == 3'}]
types: {one: {params: [{id: p, type: str}], seq: [{id: c, type: u1}], instances: {q: {value: p + \"c\"}}}}
",
        "
        'ba' 00 00 => true
        'ab' 00 00 => false
        'baa' 00 00 => false
        ",
    );
    let above = "
types:
  one: {params: [{id: p, type: str}], seq: [{id: y, type: two}]}
  two: {seq: [{id: same, size: 0, if: _parent.p.length == 4 and _parent.p == \"abab\"}]}
";
    holds(
        &(HANDING.to_owned() + above),
        "s + s => 'ab' 00 01 '..' => true\n=> 'ba' 00 01 '..' => false",
    );
    // One that is itself, and one that is longer each time.
    let itself = HANDING.replace('$', "s")
        + "
types:
  one:
    params: [{id: p, type: str}]
    seq: [{id: more, type: u1}, {id: next, type: 'one($)', if: more != 0}, {id: same, size: 0, if: p.length == 2}]
";
    holds(
        &itself,
        "
        p => 'ab' 00 01 '..' 01 00 => true
        p + \"a\" => 00 01 '..' 01 01 00 => true
        => 'aaa' 00 01 '..' 01 01 00 => false
        ",
    );
}

#[test]
fn one_value_is_handed_for_two_parameters() {
    // Each is compared with constants of its own, and it is made once.
    let source = HANDING.replace('$', "s.reverse, s.reverse")
        + r#"
types:
  one:
    params: [{id: p, type: str}, {id: q, type: str}]
    seq: [{id: first, size: 0, if: 'p == "ab" or p == "x"'}, {id: last, size: 0, if: 'q == "ba" or q == "ab" or q.length == 3'}]
"#;
    assert_eq!(makes(&source), 1);
    reads(
        &source,
        r#"
        'ba' 00 01 '..' => {"s":"ba","n":1,"b":"2e2e","x":{"first":"","last":""}}
        'ab' 00 01 '..' => {"s":"ab","n":1,"b":"2e2e","x":{"last":""}}
        'x' 00 01 '..' => {"s":"x","n":1,"b":"2e2e","x":{"first":""}}
        'xyz' 00 01 '..' => {"s":"xyz","n":1,"b":"2e2e","x":{"last":""}}
        'xy' 00 01 '..' => {"s":"xy","n":1,"b":"2e2e","x":{}}
        "#,
    );
}

#[test]
fn what_is_handed_is_worked_out_past_the_bytes_that_it_is_handed_with() {
    // Where the stream is then: past the bytes that are found first, and
    // past what ends them.
    let source = |field: &str, ty: &str, arg: &str| {
        format!(
            "{{meta: {{id: t, encoding: UTF-8}}, seq: [{{id: n, type: u1}}, {{id: x, {field}type: 'one({arg})'}}], types: \
             {{one: {{params: [{{id: p, type: {ty}}}], seq: [{{id: same, size: 0, if: 'p == $'}}]}}}}}}"
        )
    };
    for (field, there) in [
        ("", 1),
        ("size: 2, ", 3),
        ("size: 2, process: xor(1), ", 3),
        ("terminator: 0, ", 4),
        ("terminator: 0, consume: false, ", 3),
    ] {
        for (ty, arg, before) in [
            ("str", "_io.pos.to_s", ""),
            ("str", "\"<\" + _io.pos.to_s", "<"),
            ("str", "n == 7 ? _io.pos.to_s : \"?\"", ""),
        ] {
            let lines = format!(
                "\"{before}{there}\" => 07 'ab' 00 'cd' => true\n\"{before}0\" => 07 'ab' 00 'cd' => false"
            );
            holds(&source(field, ty, arg), &lines);
        }
        let lines = format!(
            "[{}] => 07 'ab' 00 'cd' => true\n[48] => 07 'ab' 00 'cd' => false",
            48 + there
        );
        holds(
            &source(field, "bytes", "_io.pos.to_s.to_b(\"ASCII\")"),
            &lines,
        );
    }
}

#[test]
fn an_argument_that_cannot_be_made_is_no_match_where_it_is_used() {
    let source = HANDING.replace('$', "n == 0 ? s : s.substring(0, 2), n")
        + "types: {one: {params: [{id: p, type: str}, {id: n, type: u1}], seq: [{id: same, size: 0, if: $}]}}\n";
    holds(
        &source,
        "
        n == 2 and p.length == 2 => 'ab' 00 02 '..' => true
        => 'ab' 00 01 '..' => false
        => 'a' 00 02 '..' => no match
        # It is not used, and it is only said that it is not there.
        => 'a' 00 01 '..' => false
        n == 1 => 'a' 00 01 '..' => true
        ",
    );
    // Nothing is made of what the type does not ask.
    assert_eq!(makes(&source.replace('$', "n == 1")), 0);
    // Handed twice and made once, it is not there for either.
    let twice = HANDING.replace('$', "part, n, part")
        + "
instances: {part: {value: 's.substring(0, 2)'}}
types:
  one:
    params: [{id: p, type: str}, {id: n, type: u1}, {id: q, type: str}]
    seq: [{id: same, size: 0, if: n == 1 and p.length == 2 or n == 2 and q.length == 2}]
";
    holds(
        &twice,
        "
        'ab' 00 00 '..' => false
        'ab' 00 01 '..' => true
        'ab' 00 02 '..' => true
        'a' 00 00 '..' => false
        'a' 00 01 '..' => no match
        'a' 00 02 '..' => no match
        ",
    );
    assert_eq!(makes(&twice), 1);
}

#[test]
fn what_is_handed_that_is_no_text_is_refused_where_text_is_asked() {
    // One field hands bytes, and another a number, to a parameter that
    // does not say what it is: it is never taken for 0.
    refuses(
        "
meta: {id: t, encoding: UTF-8}
seq: [{id: s, type: strz}, {id: n, type: u1}, {id: b, size: 2}, {id: x, type: one(b)}, {id: z, type: one(n)}]
types: {one: {params: [{id: p}], seq: [{id: same, size: 0, if: '$'}]}}
",
        "
        p.length == 2 => t/z: expr/method: length
        p == [0x61, 0x62] => t/z: expr/a number compared with bytes
        ",
    );
    let string = "types: {one: {params: [{id: p, type: str}], seq: [{id: same, size: 0, if: 'p == [0x61, 0x62]'}]}}\n";
    refuses(
        &(HANDING.to_owned() + string),
        "s => t::one/same: expr/a string compared with bytes",
    );
}

#[test]
fn a_parameter_that_says_nothing_is_what_it_is_handed_through_so_many_types() {
    // The first type hands `b` on, and the last asks for its first byte.
    let through = |types: usize| {
        let on = (1..types).map(|at| {
            format!(
                "  t{at}: {{params: [{{id: p}}], seq: [{{id: y, type: 't{}(p)'}}]}}\n",
                at + 1
            )
        });
        let on: String = on.collect();
        let last = format!(
            "  t{types}: {{params: [{{id: p}}], seq: [{{id: same, size: 0, if: 'p[0] == 0x2e'}}]}}\n"
        );
        HANDING.replace("one($)", "t1(b)") + "types:\n" + &on + &last
    };
    for types in [1, 2, 60] {
        holds(&through(types), "00 01 '..' => true\n00 01 'a.' => false");
    }
    // Through more, it is no longer known to be bytes: an error, and no
    // wrong value.
    let expected = [
        "t::t64/y: expr/parameter that is not an integer",
        "t::t80/same: expr/element of a parameter",
    ];
    assert_eq!(refused(&through(80)), expected);
}

#[test]
fn a_type_is_handed_each_element_of_an_array() {
    reads(
        "
meta: {id: t, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: names, type: strz, repeat: expr, repeat-expr: n}
  - {id: x, type: 'one(names[_index], names[_index] + \"!\")', repeat: expr, repeat-expr: n}
types:
  one:
    params: [{id: p, type: str}, {id: q, type: str}]
    seq: [{id: is, size: 'p == \"ab\" and q > \"ab\" ? 1 : 0'}, {id: len, size: p.length + q.length}]
",
        r#"
        03 'a' 00 'ab' 00 00 '123' 07 '45067' '8'
            => {"n":3,"names":["a","ab",""],"x":[{"is":"","len":"313233"},{"is":"07","len":"3435303637"},{"is":"","len":"38"}]}
        "#,
    );
}

#[test]
fn while_an_array_is_read_its_elements_are_those_read_so_far() {
    // The one that was just read counts, and each of those before it.
    reads(
        "
meta: {id: t, encoding: UTF-8}
seq: [{id: a, type: strz, repeat: until, repeat-until: '$'}, {id: rest, size-eos: true}]
",
        r#"
        a.min == "a" => 'b' 00 'bb' 00 'a' 00 'aa' 00 '.' => {"a":["b","bb","a"],"rest":"6161002e"}
        => 'bb' 00 'b' 00 => no match
        a.max.length == 2 => 'b' 00 'bb' 00 'a' 00 => {"a":["b","bb"],"rest":"6100"}
        => 'bb' 00 'b' 00 => {"a":["bb"],"rest":"6200"}
        _ < a.first => 'b' 00 'bb' 00 'a' 00 'aa' 00 => {"a":["b","bb","a"],"rest":"616100"}
        => 'bb' 00 'aa' 00 'b' 00 => {"a":["bb","aa"],"rest":"6200"}
        _index > 0 and a[_index - 1].length == 1 => 'b' 00 'bb' 00 'a' 00 => {"a":["b","bb"],"rest":"6100"}
        => 'bb' 00 'aa' 00 'b' 00 'bb' 00 => {"a":["bb","aa","b","bb"],"rest":""}
        a[_index].length == 1 => 'bb' 00 'aa' 00 'b' 00 'c' => {"a":["bb","aa","b"],"rest":"63"}
        # The second is looked for once it is read, and not before.
        a[1] == "y" => 'x' 00 'y' 00 => no match
        _index > 0 and a[1] == "y" => 'x' 00 'y' 00 => {"a":["x","y"],"rest":""}
        "#,
    );
    // What says how one is read knows those before it. The first has none.
    reads(
        "{meta: {id: t}, seq: [{id: a, size: '$', repeat: expr, repeat-expr: 3}]}",
        r#"
        _index == 0 ? 1 : a[_index - 1].last + 0 => 02 0103 '456' => {"a":["02","0103","343536"]}
        _index == 0 ? 1 : a[_index - 1].length + 1 => 02 0103 '456' => {"a":["02","0103","343536"]}
        _index == 0 ? 1 : a.last.length + 1 => 02 0103 '456' => {"a":["02","0103","343536"]}
        _index == 0 ? 1 : a.max.first + 0 => 02 0103 '456' => {"a":["02","0103","3435"]}
        _index == 0 ? 1 : a.min.first + 0 => 02 0103 '456' => {"a":["02","0103","34"]}
        # Any other would be read again, and would have to be to say its own size: it is written down.
        _index == 0 ? 1 : a[0].length => 02 0103 '456' => {"a":["02","01","03"]}
        a[_index - 1].length => 010101 => no match
        a.last.length => 010101 => no match
        a.min.length => 010101 => no match
        "#,
    );
    // The least is 1 from the first on, or from the second: that says how
    // the others are read, and `a[n]` is asked for by its place.
    reads(
        "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: a, size: '_index > 0 and a.min == [1] ? 2 : 1', repeat: expr, repeat-expr: 3}
  - {id: same, size: 0, if: 'a[n].length == 1'}
",
        r#"
        00 01 0203 0405 => {"n":0,"a":["01","0203","0405"],"same":""}
        01 01 0203 0405 => {"n":1,"a":["01","0203","0405"]}
        02 01 0203 0405 => {"n":2,"a":["01","0203","0405"]}
        01 02 01 0304 => {"n":1,"a":["02","01","0304"],"same":""}
        02 02 01 0304 => {"n":2,"a":["02","01","0304"]}
        "#,
    );
}

#[test]
fn the_least_of_strings_is_kept_as_they_are_read() {
    let source = "
meta: {id: t, encoding: E}
seq: [{id: n, type: u1}, {id: a, type: str, size: 2, repeat: eos}, {id: same, size: 0, if: '$'}]
";
    let [narrow, wide] = ["UTF-8", "UTF-16LE"].map(|encoding| source.replace('E', encoding));
    // Two slots for it, and nothing made: the bytes say the order. It is
    // written again in UTF-8 where they do not.
    assert_eq!(makes(&narrow.replace('$', "a.min == \"ab\"")), 0);
    assert_eq!(makes(&wide.replace('$', "a.min == \"b\"")), 1);
    // One that is no text leaves the array with none, whatever follows,
    // and only for who asks for it.
    holds(
        &wide,
        r#"
        n == 0 or a.min == "b" => 01 6200 6300 => true
        => 01 6300 6200 => true
        => 01 6300 6100 6200 => false
        => 01 00d8 6200 6300 => no match
        => 01 6200 00d8 6300 => no match
        => 01 6300 6200 00d8 => no match
        => 01 => no match
        => 00 00d8 6200 6300 => true
        => 00 => true
        "#,
    );
    // Of as many as can be read, the one that fails would have moved it.
    let mut many = library(&narrow.replace('$', "a.min == \"ab\""));
    many.roots[0].seq[1].repeat = Some(Repeat::Many { min: 0 });
    let refused = lower(&many).expect_err("a refusal");
    assert_eq!(
        refused[0].to_string(),
        "t/same: expr/array: min of as many as read"
    );
}

#[test]
fn contents_that_are_repeated_are_found_as_what_is_read() {
    let source = "
meta: {id: t, encoding: ASCII}
seq: [{id: n, type: s1}, {id: a, contents: [1, 2], repeat: eos}, {id: same, size: 0, if: '$'}]
";
    whether(
        source,
        "ff 01020102 | 00 01020102 | 01 01020102 | 02 01020102 | 00",
        r#"
        a[n].length == 2 => - true true - -
        a[n][1] == 2 => - true true - -
        a[1][n] == 1 => - true false - -
        a[n] == [1, 2] => - true true - -
        a[n] > [1, 3] => - false false - -
        a.min == a.max => true true true true -
        a.min[n + 1] == 1 => true false - - -
        a.last.to_s("ASCII") == "\u0001\u0002" => true true true true -
        # An array of none has no least.
        a.size == 0 or a.min == [1, 3] => false false false false true
        "#,
    );
}

#[test]
fn an_element_of_an_array_that_is_read_later_is_found_in_the_end() {
    // The size of what the first structure reads at the start is asked of
    // an array that follows it.
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: child, type: child}, {id: a, type: strz, repeat: expr, repeat-expr: 3}, {id: n, type: u1}]
types: {child: {instances: {body: {pos: 0, size: '$'}}}}
";
    held(
        source,
        r#"
        _parent.a[_parent.n].length => 'bbb' 00 'a' 00 'cc' 00 00 => 3
        => 'bbb' 00 'a' 00 'cc' 00 01 => 1
        => 'bbb' 00 'a' 00 'cc' 00 02 => 2
        => 'bbb' 00 'a' 00 'cc' 00 03 => {"child":{},"a":["bbb","a","cc"],"n":3}
        _parent.a[_parent.n - 1].length => 'bbb' 00 'a' 00 'cc' 00 00 => {"child":{},"a":["bbb","a","cc"],"n":0}
        => 'bbb' 00 'a' 00 'cc' 00 01 => 3
        _parent.a.min.length => 'bbb' 00 'a' 00 'cc' 00 03 => 1
        _parent.a.max.length => 'bbb' 00 'a' 00 'cc' 00 03 => 2
        _parent.a[_parent.n] < "b" ? 4 : 5 => 'bbb' 00 'a' 00 'cc' 00 00 => 5
        => 'bbb' 00 'a' 00 'cc' 00 01 => 4
        _parent.a.last.length => 'bbb' 00 'a' 00 'cc' 00 03 => 2
        _parent.a.first.length => 'bbb' 00 'a' 00 'cc' 00 03 => 3
        "#,
        |lowered, input| {
            assert_eq!(lowered.unread, [""; 0]);
            sized("body", &data_of(lowered, input))
        },
    );
}

#[test]
fn an_element_is_a_value_whatever_the_array() {
    // An array that is not read has no element.
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: s1}, {id: a, type: strz, repeat: expr, repeat-expr: 2, if: n > 0}, {id: same, size: 0, if: '$'}]
";
    for cond in [
        r#"a[n - 1] == "x""#,
        r#"a.min == "x""#,
        "a[0].length == 1",
        r#"a.last <= "y""#,
    ] {
        let lines = format!(
            "{cond} => 01 'x' 00 'y' 00 => true\n=> 00 => no match\nn > 0 and {cond} => 00 => false"
        );
        holds(source, &lines);
    }
    // One of two arrays, in two encodings, gives an element of that one.
    let source = "
meta: {id: t, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: a, type: strz, repeat: expr, repeat-expr: 3}
  - {id: b, type: strz, encoding: UTF-16LE, repeat: expr, repeat-expr: 2}
  - {id: same, size: 0, if: '$'}
";
    whether(
        source,
        "00 'q' 00 'ab' 00 'z' 00 'a' 000000 'c' 00 'd' 000000 | 01 'q' 00 'ab' 00 'z' 00 'a' 000000 'c' 00 'd' 000000 | 02 'q' 00 'ab' 00 'z' 00 'a' 000000 'c' 00 'd' 000000",
        r#"
        (n < 2 ? a : b)[n] == "ab" => false true -
        (n > 1 ? a : b)[n] == "z" => false false true
        (n > 1 ? a : b)[1].length == 2 => true true true
        (n > 1 ? a : b).first > "b" => false false true
        (n > 1 ? a : b).last == "z" => false false true
        (n > 1 ? a : b).max == "cd" => true true false
        (n > 1 ? a : b).min == "a" => true true false
        "#,
    );
    // An array in an element, what says how an element is read being any
    // value of its structure.
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: u1}, {id: h, type: one}, {id: hs, type: one, repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: '$'}]
types:
  one:
    seq:
      - {id: w, type: strz}
      - {id: a, size: 'f\"0{w.substring(0, 1)}\".to_i', repeat: expr, repeat-expr: 'f\"0{w}\".length'}
      - {id: b, type: strz, repeat: expr, repeat-expr: 2}
";
    for cond in [
        "h.a[n].length == 2 and h.a[n] == [0x63, 0x64]",
        "h.a[n - 1] < h.a[n] and h.a[n].last == 0x64",
        r#"h.b[n] == "y" and h.b[0] == "x""#,
        "hs[n].a[n] == [0x76] and hs[0].a[1] == [0x64, 0x65, 0x66]",
        r#"hs[n].b[0] == "u" and hs[n].b[1] != "s""#,
        r#"hs[1].b[1] == "st" and hs[0].b[1] == "s""#,
        r#"hs[n].b.last == "st" and hs[n].b.first != "r""#,
        r#"hs.last.b.last.length == 2 and hs[n - 1].b.max == "s""#,
        r#"hs[n].b[n].substring(1, 2) == "t""#,
    ] {
        let input = b"\x012\0abcdx\0y\x003\0abcdefr\0s\x001\0qvu\0st\0";
        assert_eq!(
            same(&lowered(&source.replace('$', cond)), input),
            "true",
            "{cond}"
        );
    }
}

#[test]
fn an_element_that_is_read_again_does_not_change_what_the_last_is() {
    for (keys, key) in [("", 0), (", process: xor(3)", 3)] {
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: a, size: 2{keys}, repeat: expr, repeat-expr: 3}}, \
             {{id: same, size: 0, if: '$'}}]}}"
        );
        for (cond, expected) in [
            ("a[n].length == 2 and a.last == [0x65, 0x66]", "true"),
            ("a[n] > a[n - 1] and a.last == [0x61, 0x62]", "false"),
            ("a[n].first == 0x63 and a.last.first == 0x65", "true"),
        ] {
            let bytes = b"abcdef".iter().map(|byte| byte ^ key);
            let input: Vec<u8> = [1].into_iter().chain(bytes).collect();
            assert_eq!(
                same(&lowered(&source.replace('$', cond)), &input),
                expected,
                "{cond}{keys}"
            );
        }
    }
    // The rule is handed a byte of the last and whether there is one, and
    // not where the element is.
    let source = "
meta: {id: t}
seq: [{id: a, size: 2, repeat: expr, repeat-expr: 2}, {id: x, type: one}]
types: {one: {seq: [{id: same, size: 0, if: '$'}]}}
";
    for cond in ["_parent.a.last[1] == 0x64", "_root.a.last[0] == 0x63"] {
        let lowered = lowered(&source.replace('$', cond));
        assert_eq!(same(&lowered, b"abcd"), "true", "{cond}");
        let handed = lowered.plan.rules.iter().map(|rule| rule.params);
        assert_eq!(handed.max(), Some(2), "{cond}");
    }
}

#[test]
fn what_an_element_that_is_a_value_cannot_be_asked_is_refused_by_name() {
    refuses(
        "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: u1}, {id: s, type: strz}, {id: a, type: strz, encoding: EBCDIC, repeat: expr, repeat-expr: 3}, {id: same, size: 0, if: '$'}]
",
        r#"
        # The elements of a list are all bytes or all strings.
        [s, s.to_b("UTF-8")][n].length == 1
            => t/same: expr/element of a list at a place that is not a constant, asked for more than its number
        # An encoding that is not known, only where it is needed.
        n == 1 => lowered
        a[n].length == 1 => t/same: encoding/EBCDIC
        "#,
    );
}

#[test]
fn a_list_may_have_a_value_that_is_not_there() {
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: s1}, {id: s, type: strz}, {id: x, type: strz, if: n < 0}, {id: same, size: 0, if: '$'}]
";
    whether(
        source,
        "00 'ab' 00 | 01 'ab' 00 | 02 'ab' 00 | ff 'ab' 00 'c' 00",
        r#"
        # It is like no other, and nothing more can be asked of it.
        [x, s][n] == s => false true - -
        [x, s][n] != s => true false - -
        [x, s][n] == "ab" => false true - -
        [x, s][n].length == 2 => - true - -
        [x, s + s][n].length == 4 => - true - -
        [x, s].last == s => true true true true
        [x, s].first == s => false false false false
        # It has no place among the others. Which it is once it is there.
        [x, s].min == s => - - - true
        [s, x].max == s => - - - false
        [s, s + s].max == s + s => true true true true
        "#,
    );
}

#[test]
fn a_choice_has_cases_that_are_worked_out() {
    // In each element of an array, on what is handed, and seen again as
    // the type that was read, which the last may not be.
    reads(
        "
meta: {id: t, endian: le, encoding: UTF-8}
seq: [{id: a, type: strz}, {id: b, type: strz}, {id: x, type: 'one(both, b)', repeat: expr, repeat-expr: 3}, {id: last, size: 'x[2].y.as<two>.v'}]
instances: {both: {value: a + b}}
types:
  one:
    params: [{id: p, type: str}, {id: q, type: str}]
    seq: [{id: name, type: strz}, {id: y, type: {switch-on: name, cases: {p: two, _: u1, q: u2, '\"z\"': u4}}}]
  two: {seq: [{id: v, type: u1}]}
",
        r#"
        'a' 00 'b' 00 'b' 00 0102 'c' 00 03 'ab' 00 02 '!?'
            => {"a":"a","b":"b","x":[{"name":"b","y":513},{"name":"c","y":3},{"name":"ab","y":{"v":2}}],"last":"213f"}
        'a' 00 'b' 00 'b' 00 0102 'c' 00 03 'z' 00 02000000 '!?' => no match
        "#,
    );
    // A choice on what is not there is the default, and so is a case that
    // is not there.
    reads(
        "
meta: {id: t, endian: le, encoding: UTF-8}
seq: [{id: n, type: u1}, {id: s, type: strz}, {id: x, type: strz, if: n != 0}, {id: y, type: {$, _: u2}}}]
",
        r#"
        switch-on: x, cases: {s: u1 => 00 'a' 00 0102 => {"n":0,"s":"a","y":513}
        => 00 00 0102 => {"n":0,"s":"","y":513}
        => 01 'a' 00 'a' 00 01 => {"n":1,"s":"a","x":"a","y":1}
        => 01 'a' 00 'b' 00 0102 => {"n":1,"s":"a","x":"b","y":513}
        switch-on: s, cases: {x: u1 => 00 'a' 00 0102 => {"n":0,"s":"a","y":513}
        => 00 00 0102 => {"n":0,"s":"","y":513}
        => 01 'a' 00 'a' 00 01 => {"n":1,"s":"a","x":"a","y":1}
        "#,
    );
    // The order of bytes is chosen by a string that is read.
    reads(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: s, size: 2}, {id: x, type: one(s)}]
types: {one: {params: [{id: p, type: bytes}], meta: {endian: {switch-on: p, cases: {_root.s: be, _: le}}}, seq: [{id: v, type: u2}]}}
",
        r#"'MM' 0102 => {"s":"4d4d","x":{"v":258}}"#,
    );
}

#[test]
fn a_choice_has_as_many_cases_as_it_has() {
    let source = |cases: usize, on: &str| {
        let cases = numbered(0..cases, "", "'s + \"#\"': one(#), ");
        format!(
            "{{meta: {{id: t, encoding: UTF-8}}, seq: [{{id: s, type: strz}}, {{id: x, type: strz}}, {{id: y, type: \
             {{switch-on: {on}, cases: {{{cases}}}}}}}], types: {{one: {{params: [{{id: p, type: u1}}], seq: [{{id: v, \
             size: p}}]}}}}}}"
        )
    };
    // The slots of one case are free for the next. A value that is made is
    // made once, whatever the cases are.
    assert_eq!(slots(&source(60, "x")), slots(&source(2, "x")));
    assert_eq!(
        ["x", "x + s", "x.reverse"].map(|on| makes(&source(3, on))),
        [0, 1, 1]
    );
    reads(
        &source(60, "x"),
        r#"
        'ab' 00 'ab0' 00 => {"s":"ab","x":"ab0","y":{"v":""}}
        'ab' 00 'ab7' 00 '1234567' => {"s":"ab","x":"ab7","y":{"v":"31323334353637"}}
        'ab' 00 'ab59' 00 '1'*58 => no match
        'ab' 00 'ab60' 00 => {"s":"ab","x":"ab60"}
        "#,
    );
}

#[test]
fn a_cast_to_what_a_value_is_changes_nothing() {
    let source = |ty: &str, cond: &str| {
        format!(
            "{{meta: {{id: t, encoding: UTF-8}}, seq: [{{id: s, type: strz}}, {{id: b, size: 2}}, {{id: x, type: 'one(s, \
             b, s + \"!\")'}}], types: {{one: {{params: [{{id: p, type: '{ty}'}}, {{id: q}}, {{id: r, type: str}}], seq: \
             [{{id: same, size: 0, if: '{cond}'}}]}}}}}}"
        )
    };
    let plan = |ty: &str, cond: &str| lowered(&source(ty, cond)).plan;
    let plain = |text: &str| text.replace(".as<str>", "").replace(".as<bytes>", "");
    for cond in [
        "p.as<str> == \"ab\"",
        "(p + r).as<str>.length == 5",
        "q.as<bytes>.length == 2",
        "q.as<bytes>.to_s(\"ASCII\").as<str> == r",
        "(p.length == 1 ? p : r).as<str>.reverse == p",
    ] {
        assert_eq!(plan("str", cond), plan("str", &plain(cond)), "{cond}");
        // Any other is refused.
        let other = cond
            .replace("as<str>", "as<bytes!>")
            .replace("as<bytes>", "as<str>");
        let other = refused(&source("str", &other.replace('!', "")));
        assert!(other[0].contains("expr/cast to "), "{cond}: {other:?}");
    }
    // A parameter that may be anything is asked nothing but by a cast to
    // what it is handed, through as many types as it is handed on.
    let any = plan("any", "p.as<str> == \"ab\" and p.as<str>.length == 2");
    assert_eq!(any, plan("str", "p == \"ab\" and p.length == 2"));
    let on = "
meta: {id: t, encoding: UTF-8}
seq: [{id: s, type: strz}, {id: b, size: 2}, {id: x, type: 'one(s, b)'}]
types:
  one: {params: [{id: p, type: any}, {id: q, type: any!}], seq: [{id: y, type: 'two(p.as<str>, q.as<bytes>)'}]}
  two: {params: [{id: p, type: any}, {id: q, type: any!}], seq: [{id: same, size: 0, if: 'p.as<str> == \"ab\" and q.as<bytes>[0] == 1'}]}
";
    let said = plain(on).replace("any!", "bytes").replace("any", "str");
    assert_eq!(
        lowered(&on.replace("any!", "any")).plan,
        lowered(&said).plan
    );
    // A field sees what it reads as what it is.
    let field =
        |field: &str| lowered(&format!("{{meta: {{id: t, encoding: UTF-8}}, {field}}}")).plan;
    for one in [
        "seq: [{id: x, size: 1, type: str, repeat: until, repeat-until: '_.as<str> == \"c\"'}]",
        "seq: [{id: x, size: 1, type: str, repeat: until, repeat-until: '(_.as<str> + \"!\").length == 2'}]",
        "seq: [{id: x, size: 1, repeat: until, repeat-until: '_.as<bytes> == [99]'}]",
        "seq: [{id: x, size: 1, type: str, valid: {expr: '_.as<str> != \"c\"'}}]",
        "seq: [{id: x, size: 1, valid: {expr: 'not (_.as<bytes>[0] == 99)'}}]",
        "instances: {x: {pos: 1, size: 1, type: str, repeat: until, repeat-until: '_.as<str> == \"c\"'}}",
    ] {
        assert_eq!(field(one), field(&plain(one)), "{one}");
    }
    let other = "{meta: {id: t}, seq: [{id: x, size: 1, repeat: until, repeat-until: '_.as<str> == \"c\"'}]}";
    assert_eq!(refused(other), ["t/x: expr/cast to a string"]);
}

#[test]
fn any_bytes_are_asked_where_a_byte_is() {
    // Asked here, and by a type that is handed them.
    let source = "
meta: {id: t, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: s, type: strz}
  - {id: b, size: 3}
  - {id: run, size: 2, repeat: expr, repeat-expr: 2}
  - {id: x, type: 'one($)'}
  - {id: here, size: '($).index_of(98) + 1'}
instances: {v: {value: 's.substring(1, n).to_b(\"ASCII\")'}, w: {value: b, if: n < 9}}
types: {one: {params: [{id: p, type: bytes}], seq: [{id: there, size: 'p.index_of(98) + 1'}]}}
";
    held(
        source,
        r#"
        s.to_b("ASCII") => 00 'xab' 00 'cdbabbb' '......' => 3 3
        s.reverse.to_b("UTF-8") => 00 'xab' 00 'cdbabbb' '......' => 1 1
        v => 03 'xab' 00 'cdbabbb' '......' => 2 2
        => 02 'xab' 00 'cdbabbb' '......' => 0 0
        => 04 'xab' 00 'cdbabbb' '......' => no match no match
        w => 03 'xab' 00 'cdbabbb' '......' => 3 3
        => 09 'xab' 00 'cdbabbb' '......' => no match no match
        n == 1 ? b : v => 01 'xab' 00 'cdbabbb' '......' => 3 3
        => 03 'xab' 00 'cdbabbb' '......' => 2 2
        run[n] => 00 'xab' 00 'cdbabbb' '......' => 2 2
        => 01 'xab' 00 'cdbabbb' '......' => 1 1
        => 02 'xab' 00 'cdbabbb' '......' => no match no match
        run.last => 00 'xab' 00 'cdbabbb' '......' => 1 1
        [b, s.to_b("ASCII")][n] => 00 'xab' 00 'cdbabbb' '......' => 3 3
        "#,
        |lowered, input| {
            let data = data_of(lowered, input);
            [sized("there", &data), sized("here", &data)].join(" ")
        },
    );
}

#[test]
fn a_function_is_handed_what_a_plan_makes() {
    for (field, group) in [
        ("size: 2, process: 'mine($)'", "process"),
        ("type: 'other($)'", "type"),
    ] {
        let source = format!(
            "{{meta: {{id: t, encoding: UTF-8, ks-opaque-types: true}}, seq: [{{id: n, type: u1}}, {{id: s, type: strz}}, \
             {{id: x, {field}}}]}}"
        );
        for (arg, held) in [
            ("s", 1),
            ("s + \"a\"", 1),
            ("n.to_s", 1),
            ("s.to_b(\"ASCII\")", 1),
            ("n == 1 ? \"a\" : s.reverse", 1),
            ("n == 1 ? \"a\" : \"b\"", 0),
        ] {
            let plan = lowered(&source.replace('$', arg)).plan;
            let of_it = format!("{:?}", plan.rules).matches("Held {").count();
            // The word is in the name of the form and in what it holds.
            assert_eq!(of_it, 2 * held, "{arg}");
        }
        let either = format!(
            "n == 1 ? s : s.to_b(\"ASCII\") => t/x: {group}/argument that is bytes or a string"
        );
        refuses(&source, &either);
    }
}

/// Kaitai reads an instance when it is asked for: a string that is made of
/// one needs it only where the string is reached.
#[test]
fn what_is_made_of_an_instance_needs_it_only_where_it_is_reached() {
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: s, type: str, size: 2}, {id: x, $}]
instances: {far: {pos: 12, type: str, size: 2}, made: {value: 'far.reverse + \"\"', if: s == \"ba\"}}
types: {one: {params: [{id: p, type: str}], seq: [{id: a, size: 'p.length'}]}}
";
    for field in [
        // By a condition, a choice or an instance that has an `if`.
        "size: 1, if: 's == \"ba\" and far + \"!\" == \"ab!\"'",
        "size: 1, if: 's == \"cd\" or (far + \"!\").length == 3'",
        "size: 's == \"ba\" ? far.reverse.length : 1'",
        "size: '(s == \"ba\" ? far + \"!\" : s).length'",
        "size: 1, if: 'made == \"ba\"'",
        "size: 1, if: 'made == s'",
        // In what a field asks only where it is read.
        "size: 'far.reverse.length', if: 's == \"ba\"'",
        "size: 2, process: 'xor(s == \"ba\" ? far.reverse.to_b(\"ASCII\") : [1])'",
        "type: 'one(s == \"ba\" ? far.reverse : s)'",
        // In what is compared after another.
        "type: str, size: 2, valid: {any-of: ['\"cd\"', far.reverse]}",
        "type: {switch-on: s, cases: {'\"cd\"': u1, 'far.reverse': s1, _: strz}}",
    ] {
        let lowered = lowered(&source.replace('$', field));
        let found = |input: &[u8]| data_of(&lowered, input) != "no match";
        assert!(found(b"cdcd.."), "{field}");
        assert!(!found(b"baba.."), "{field}");
        assert!(found(b"baba........ab"), "{field}");
    }
}

/// An instance that depends on where the stream is keeps the value it had
/// where something first asked for it, whatever asks and wherever.
#[test]
fn an_instance_keeps_what_it_was_where_it_was_first_asked() {
    // What the last field has as many bytes of is the value of `k`.
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: u1}, $, {id: rest, size: 2}, {id: last, size: k.to_i}]
instances: {k: {K}, far: {pos: 5, size: k.length}, other: {value: k + \"!\"}, m: {value: '(_io.pos.to_s + \"\").length'}}
types: {one: {params: [{id: p, type: str}], seq: [{id: a, size: 'p.length'}]}, under: {seq: [{id: a, size: '_parent.k.length'}]}}
";
    let last = |lowered: &Lowered, input: &[u8]| sized("last", &data_of(lowered, input));
    for k in [
        "value: _io.pos.to_s",
        "value: _io.pos.to_s, if: n > 0",
        "value: '_io.pos < 9 ? _io.pos.to_s : \"?\"'",
    ] {
        held(
            &source.replace('K', k),
            r#"
            {id: x, size: 0} => 01 'abcdefghijklmnop' => 3
            {id: x, size: k.length} => 01 'abcdefghijklmnop' => 1
            {id: x, size: k.length}, {id: y, size: k.length + 1} => 01 'abcdefghijklmnop' => 1
            {id: x, size: 2, valid: {expr: 'k.length > 0'}} => 01 'abcdefghijklmnop' => 3
            {id: x, size: 1, repeat: until, repeat-until: 'k == "2"'} => 01 'abcdefghijklmnop' => 2
            {id: x, size: k.length, repeat: expr, repeat-expr: 3} => 01 'abcdefghijklmnop' => 1
            # Only where it is reached.
            {id: x, size: 1, if: 'n == 1 and k == "1"'} => 01 'abcdefghijklmnop' => 1
            {id: x, size: 1, if: 'n == 2 and k == "1"'} => 01 'abcdefghijklmnop' => 3
            {id: x, size: 'n == 1 ? 3 : k.length'} => 01 'abcdefghijklmnop' => 6
            {id: x, size: 'n == 1 ? k.length : 3'} => 01 'abcdefghijklmnop' => 1
            # Past the bytes that are found first, but for how many they are.
            {id: x, size: 2, type: one(k)} => 01 'abcdefghijklmnop' => 3
            {id: x, size: k.length, type: one(k)} => 01 'abcdefghijklmnop' => 1
            {id: x, type: one(k)} => 01 'abcdefghijklmnop' => 1
            {id: x, size: 3, type: under} => 01 'abcdefghijklmnop' => 4
            {id: x, size: 2, process: 'xor(k.to_b("ASCII"))'} => 01 'abcdefghijklmnop' => 3
            # Where what is read elsewhere is, and through another one.
            {id: x, size: far.length} => 01 'abcdefghijklmnop' => 5
            {id: x, size: other.length} => 01 'abcdefghijklmnop' => 1
            "#,
            last,
        );
    }
    // It has no value yet where its `if` does not hold: it is asked again.
    // And it keeps the one it had where its `if` held.
    let asked = "{id: x, size: 1, if: 'k == \"1\" or n == 1'}, {id: y, size: k.length} => 01 'abcdefg' => 2";
    held(
        &source.replace('K', "value: _io.pos.to_s, if: _io.pos > 1"),
        asked,
        last,
    );
    let asked = "{id: x, size: k.length} => 01 'abcdefg' => 1";
    held(
        &source.replace('K', "value: 'n.to_s + \"\"', if: _io.pos == 1"),
        asked,
        last,
    );
    // The key of two fields, one of two others: past the first of them.
    reads(
        "
meta: {id: t}
seq: [{id: a, size: 1}, {id: b, size: 1}, {id: x, size: 1, process: xor(k)}, {id: y, size: 1, process: xor(k)}]
instances: {k: {value: '_io.pos == 3 ? a : b'}}
",
        r#"01 02 10 20 => {"a":"01","b":"02","x":"11","y":"21"}"#,
    );
    // A number that asks something of such a value is kept in the same way.
    // `k` itself is asked for by nothing before its turn, once all is read.
    reads(
        &source
            .replace(", {id: rest, size: 2}, {id: last, size: k.to_i}", "")
            .replace('K', "value: _io.pos.to_s"),
        r#"{id: x, size: m}, {id: y, size: 8}, {id: z, size: m} => 01 'abcdefghijkl' => {"n":1,"x":"61","y":"6263646566676869","z":"6a","far":"6566"}"#,
    );
}

#[test]
fn an_instance_that_is_read_asks_for_one_that_moves_where_it_is_read() {
    // Only where `far` is reached, or by the end, is what it needs read: the
    // run says where `k` is asked first.
    let source = "
meta: {id: t, encoding: UTF-8}
seq: [{id: n, type: u1}, {id: x, size: 1, if: 'n == 1 and far == [101]'}, {id: same, size: 0$}]
instances: {k: {value: _io.pos.to_s}, far: {pos: 5, size: k.length}}
";
    places(
        source,
        r#"
        , if: 'k == "1"' => 01 'abcdefg' => 2: t/n 0..1, t/far 5..6, t/x 1..2
        , if: 'k == "1"' => 02 'abcdefg' => 1: t/n 0..1, t/same 1..1, t/far 5..6
        "#,
    );
    places(
        source,
        "=> 01 'abcdefg' => 2: t/n 0..1, t/far 5..6, t/x 1..2, t/same 2..2\n=> 02 'abcdefg' => 1: t/n 0..1, t/same 1..1, t/far 5..6",
    );
}

/// What a plan keeps is a number, or where a value is: not a list, nor
/// which of two arrays or structures an instance is.
#[test]
fn a_list_or_a_choice_that_moves_is_kept_from_where_it_is_first_asked_for() {
    // `x` starts 13 bytes in. What is after the bar is what `k` is there.
    let source = "
meta: {id: t, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: these, type: str, size: 1, repeat: expr, repeat-expr: 2}
  - {id: those, type: str, size: 2, repeat: expr, repeat-expr: 2}
  - {id: some, type: u1, repeat: expr, repeat-expr: 2}
  - {id: more, type: u1, repeat: expr, repeat-expr: 2}
  - {id: one, type: held}
  - {id: two, type: held}
  - {id: x, size: '$'}
instances: {k: {value: 'K'}}
types: {held: {seq: [{id: a, type: u1}]}}
";
    let input = b"\x01aabbbb\x02\x03\x05\x04\x06\x07ABCDEFGHIJKLMNOPQRSTUVW";
    table(
        r#"
        [(_io.pos - 12).to_s, "a"] => k[0].length => 1
        => k.min.length => 1
        => k.first == "a" ? 1 : 2 => 2
        [_io.pos - 12, 5] => k[0] => 1
        => k.max => 5
        _io.pos == 13 ? these : those => k[1].length => 1
        _io.pos == 13 ? some : more => k[1] => 3
        => k.size => 2
        _io.pos == 13 ? one : two => k.a => 6
        _io.pos == 14 ? one : two => k.a => 7
        "#,
        |cells| {
            let data = data_of(
                &lowered(&source.replace('K', cells[0]).replace('$', cells[1])),
                input,
            );
            sized("x", &data)
        },
    );
}
