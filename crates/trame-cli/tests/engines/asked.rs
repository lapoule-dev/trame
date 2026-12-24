//! What is asked of a string and of bytes, wherever they come from: read,
//! made, worked out, handed, in an array or in another structure. A plan
//! finds that a condition holds when the data says so, and does not take a
//! file of which the data cannot say it.

use std::cell::Cell;

use trame_cli::{Engine, Parser};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::parser;
use trame_testing::lowering::library;
use trame_testing::tag;

/// Values of every sort. `OUTSIDE` and `INSIDE` stand for what is asked in
/// the first structure and in the one that is handed some of them.
const TREE: &str = r#"meta: {id: t, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: s, type: strz}
  - {id: b, size: 2}
  - {id: strs, type: strz, repeat: expr, repeat-expr: 2}
  - {id: raws, size: 2, repeat: expr, repeat-expr: 2}
  - {id: rec, type: rec}
  - {id: recs, type: rec, repeat: expr, repeat-expr: 2}
  - {id: wide, type: strz, encoding: UTF-16LE, repeat: expr, repeat-expr: 2}
  - {id: page, type: strz, size: 4, encoding: IBM437, repeat: expr, repeat-expr: 2}
  - {id: hid, size: 2, process: xor(0x21), repeat: expr, repeat-expr: 2}
OUTSIDE FIELDS
  - {id: inner, type: 'inner(s + "1", rec.vi, b, recs[1].bi, rec)'}
instances:
  vi: {value: 's + "y"'}
  bi: {value: 's.to_b("UTF-8")'}
OUTSIDE VALUES
types:
  rec:
    seq: [{id: s, type: strz}, {id: b, size: 2}]
    instances: {vi: {value: 's + "y"'}, bi: {value: 's.to_b("UTF-8")'}}
  inner:
    params: [{id: p, type: str}, {id: u, type: any}, {id: q, type: bytes}, {id: w}, {id: r, type: rec}]
    seq:
      - {id: none, size: 0}
INSIDE FIELDS
    instances:
      nothing: {value: 0}
INSIDE VALUES
"#;

const TEXTS: &[&str] = &[
    "12", "", "ab", "1", "é", "x", "1b", "ff", "zz", "3", "-1", "+1", " 1", "-",
];
const PAIRS: &[&[u8; 2]] = &[b"12", b"ab", b"\0\0", b"zz", b"2b", b"a\xff", b"\x80\0"];

/// A file of [`TREE`].
fn file(choices: &mut Choices) -> Vec<u8> {
    let mut input = vec![choices.below(3) as u8];
    let text = |choices: &mut Choices| [choices.pick(TEXTS), "\0"].concat().into_bytes();
    let both = |choices: &mut Choices| [text(choices), choices.pick(PAIRS).to_vec()].concat();
    input.extend(both(choices));
    input.extend([text(choices), text(choices)].concat());
    (0..2).for_each(|_| input.extend(choices.pick(PAIRS)));
    (0..3).for_each(|_| input.extend(both(choices)));
    for _ in 0..2 {
        let units = choices.pick(TEXTS).encode_utf16().chain([0]);
        input.extend(units.flat_map(u16::to_le_bytes));
    }
    for _ in 0..2 {
        let text = choices.pick(TEXTS).chars();
        let page = text.map(|one| if one == 'é' { 0x82 } else { one as u8 });
        input.extend(page.chain([0; 4]).take(4));
    }
    for _ in 0..2 {
        input.extend(choices.pick(PAIRS).map(|byte| byte ^ 0x21));
    }
    input
}

/// The strings and the bytes that are named in the first structure, and in
/// the one that is handed some.
const VALUES: [[&[&str]; 2]; 2] = [
    [
        &[
            "s",
            "(s + n.to_s)",
            "vi",
            "strs[n]",
            "strs.last",
            "strs.min",
            "(n == 1 ? s : strs[0])",
            r#"[s, "12", rec.s][n]"#,
            r#"[s, "12", rec.s].max"#,
            "rec.s",
            "rec.vi",
            "recs[n].s",
            "recs[1].vi",
            "recs.last.s",
            "s.as<str>",
            "recs[n].vi.as<str>",
            r#""12""#,
            "wide[1]",
            "wide[n - 1]",
            "wide.max",
            "page.first",
            "page[n]",
            "page.min",
            "s.reverse",
            "s.substring(0, n)",
            r#"b.to_s("ISO-8859-1")"#,
            r#"f"{s}-{n}""#,
        ],
        &[
            "b",
            r#"s.to_b("UTF-16LE")"#,
            "bi",
            "raws[n]",
            "raws.first",
            "raws.max",
            "(n == 1 ? b : raws[1])",
            "[b, [0x31, 0x32]][n]",
            "rec.b",
            "rec.bi",
            "recs[n].b",
            "recs[1].bi",
            "recs.first.b",
            "bi.as<bytes>",
            "recs[n].bi.as<bytes>",
            "[0x31, 0x32]",
            "hid[n]",
            "hid.last",
            "hid.min",
            r#"n.to_s.to_b("UTF-32LE")"#,
        ],
    ],
    [
        &[
            "p",
            "u.as<str>",
            "r.s",
            "r.vi",
            "_parent.s",
            "_parent.vi",
            "_parent.strs[1]",
            "_parent.strs[_parent.n]",
            "_parent.strs.max",
            "_parent.wide[_parent.n]",
            "_parent.page.last",
            "_root.rec.vi",
            "_parent.recs[1].s",
            "_parent.recs[_parent.n].vi",
        ],
        &[
            "q",
            "w",
            "w.as<bytes>",
            "r.b",
            "r.bi",
            "_parent.b",
            "_parent.bi",
            "_parent.raws[0]",
            "_parent.raws[_parent.n]",
            "_parent.raws.min",
            "_parent.hid[_parent.n]",
            "_root.rec.bi",
            "_parent.recs[1].b",
            "_parent.recs[_parent.n].bi",
        ],
    ],
];

/// What is asked of a string, and what is asked of bytes, that `V` stands
/// for: `W` is another one, and `N` a number that is read.
const ASKED: [&[&str]; 2] = [
    &[
        r#"V == "12""#,
        "V == W",
        "V < W",
        "V >= W",
        "V != V.reverse",
        "V.length == 2",
        "V.to_i == 12",
        "V.to_i(16) > 200",
        r#"V.substring(0, 1) == "1""#,
        "V.substring(N, 2).length == 1",
        "V + W == W + V",
        "(V + W).length > 3",
        r#"f"{V}{N}" == "121""#,
        r#"V.to_b("UTF-8") == [0x31, 0x32]"#,
        r#"V.to_b("UTF-16BE")[1] == 0x31"#,
        "[V, W][N] == \"12\"",
        r#"["m", V, W].min == "12""#,
        "(N == 0 ? V : W) >= \"ab\"",
        r#"V < "é""#,
    ],
    &[
        "V == [0x31, 0x32]",
        "V == W",
        "V < W",
        "V >= W",
        "V <= [0x61]",
        "V.length == 2",
        "V.first == 0x31",
        "V.last > 0x40",
        "V.min < 0x32",
        "V.max == 0x62",
        "V[N] == 0x31",
        r#"V.to_s("ASCII").length == 2"#,
        r#"V.to_s("ISO-8859-1") + "x" == "12x""#,
        r#"V.to_s("ASCII").to_i == 12"#,
        "[V, W][N] == [0x31, 0x32]",
        "[W, V].max > [0x40]",
        "(N == 0 ? V : W) != [1]",
        "[V, W][N].first == 0x61",
    ],
];

fn read(parser: &Parser, input: &[u8]) -> Option<String> {
    parser.data(input).unwrap().map(|data| data.json)
}

#[tag(drawn, slow)]
#[test]
fn a_plan_answers_what_is_asked_of_a_value_as_the_data_does() {
    let answers = [(); 3].map(|()| Cell::new(0));
    drawn(300, 100, |choices| {
        let inputs = [(); 4].map(|()| file(choices));
        let inside = choices.below(2);
        let conds = [(); 2].map(|()| {
            let sort = choices.below(2);
            let values = VALUES[inside][sort];
            let (value, other) = (choices.pick(values), choices.pick(values));
            let number = ["n", "_parent.n"][inside];
            let asked = choices.pick(ASKED[sort]).replace('N', number);
            // Letter by letter: a value has none of these.
            asked.replace('V', value).replace('W', other)
        });
        let (mut fields, mut values) = (String::new(), String::new());
        for (at, cond) in conds.iter().enumerate() {
            let indent = ["", "    "][inside];
            fields += &format!("{indent}  - {{id: there{at}, size: 0, if: '{cond}'}}\n");
            values += &format!("{indent}  said{at}: {{value: '{cond}'}}\n");
        }
        let mut source = TREE.to_string();
        for (at, place) in ["OUTSIDE", "INSIDE"].iter().enumerate() {
            for (what, of) in [("FIELDS", &fields), ("VALUES", &values)] {
                let of = if at == inside { of } else { "" };
                source = source.replace(&format!("{place} {what}\n"), of);
            }
        }
        // The same without the fields that a plan decides on. One engine is
        // enough for each: that they agree is held in `drawn`.
        let said = parser(&source.replace(&fields, ""), Engine::Reference);
        // A few keep more values than a type may.
        let parser = match Parser::new(&library(&source), Engine::Compiled) {
            Ok(parser) => parser,
            Err(why) => {
                assert!(why.to_string().contains("values kept"), "{why}\n{source}");
                return;
            }
        };
        for input in inputs {
            let data = read(&said, &input).expect("a file of the description");
            let each = [0, 1].map(|at| {
                let said = |value| data.contains(&format!("\"said{at}\":{value}"));
                said("true")
                    .then_some(true)
                    .or(said("false").then_some(false))
            });
            let found = read(&parser, &input)
                .map(|data| [0, 1].map(|at| Some(data.contains(&format!("\"there{at}\":")))));
            let about = || format!("{conds:?} of {input:?}\n{data}\n{source}");
            match each.contains(&None) {
                true => assert_eq!(found, None, "{}", about()),
                false => assert_eq!(found, Some(each), "{}", about()),
            }
            for one in each {
                let count = &answers[one.map_or(2, usize::from)];
                count.set(count.get() + 1);
            }
        }
    });
    let answers = answers.map(Cell::into_inner);
    assert!(answers.iter().all(|count| *count > 40), "{answers:?}");
}
