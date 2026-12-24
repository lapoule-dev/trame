//! Instances that cannot be read in a file: left out and told when nothing
//! asks for them, no match when the sequence needs them. The plans are run
//! on bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{LeftOut, Lowered, MAX_KEPT, Missing, Reading, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Parsed, Reason, Span};
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap())
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(&[source], &[&[]])).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(&[source], &[&[]])) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// What a plan finds in these bytes: the data, then each instance left
/// out as `path (type/instance): why`; `no match` when it does not match.
fn found(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// The same for a description, once nothing is left unread.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    found(&lowered, input)
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

/// One byte that says where, and an instance read there.
fn at_a(instance: &str) -> String {
    described(&format!(
        "seq:\n  - id: a\n    type: s1\ninstances:\n  far:\n    pos: a\n{instance}"
    ))
}

#[test]
fn an_instance_that_nothing_asks_for_is_left_out_where_it_cannot_be_read() {
    const OUTSIDE: &str = "; far (t/far): its position is not in its stream";
    const NO_MATCH: &str = "; far (t/far): the bytes at its position do not match";
    const UNPLACED: &str = "; far (t/far): its position cannot be worked out";
    let pair = "types:\n  pair:\n    seq:\n      - id: m\n        contents: z\n      - id: n\n        type: u1\n";
    let cases: [(String, &[u8], String); 16] = [
        // Read where it can be.
        (
            at_a("    type: u1\n"),
            &[2, 0, 7],
            r#"{"a":2,"far":7}"#.into(),
        ),
        // Its position is past the end of the stream, or before its start.
        (
            at_a("    type: u1\n"),
            &[4, 0, 7],
            format!(r#"{{"a":4}}{OUTSIDE}"#),
        ),
        (
            at_a("    type: u1\n"),
            &[0xff, 0, 7],
            format!(r#"{{"a":-1}}{OUTSIDE}"#),
        ),
        // At the end of the stream there is a place, and no byte in it.
        (
            at_a("    type: u1\n"),
            &[3, 0, 7],
            format!(r#"{{"a":3}}{NO_MATCH}"#),
        ),
        (
            at_a("    size: 0\n"),
            &[3, 0, 7],
            r#"{"a":3,"far":""}"#.into(),
        ),
        // The bytes there are not those it must be.
        (
            at_a("    contents: z\n"),
            &[1, b'z'],
            r#"{"a":1,"far":"7a"}"#.into(),
        ),
        (
            at_a("    contents: z\n"),
            &[1, b'y'],
            format!(r#"{{"a":1}}{NO_MATCH}"#),
        ),
        (
            at_a("    type: u1\n    valid:\n      max: 9\n"),
            &[1, 10],
            format!(r#"{{"a":1}}{NO_MATCH}"#),
        ),
        // It is longer than what is left.
        (
            at_a("    size: 3\n"),
            &[1, 5, 6],
            format!(r#"{{"a":1}}{NO_MATCH}"#),
        ),
        (
            at_a("    type: u2\n    repeat: expr\n    repeat-expr: 2\n"),
            &[1, 5, 6, 7],
            format!(r#"{{"a":1}}{NO_MATCH}"#),
        ),
        // A structure in it does not match.
        (
            at_a(&format!("    type: pair\n{pair}")),
            &[1, b'z', 4],
            r#"{"a":1,"far":{"m":"7a","n":4}}"#.into(),
        ),
        (
            at_a(&format!("    type: pair\n{pair}")),
            &[1, b'y', 4],
            format!(r#"{{"a":1}}{NO_MATCH}"#),
        ),
        // What says where it is cannot be worked out: a division by zero,
        // an element that is not there.
        (
            at_a("    type: u1\n").replace("pos: a", "pos: 4 / a"),
            &[0, 5, 6],
            format!(r#"{{"a":0}}{UNPLACED}"#),
        ),
        (
            at_a("    type: u1\n").replace("pos: a", "pos: 4 / a"),
            &[2, 5, 6],
            r#"{"a":2,"far":6}"#.into(),
        ),
        (
            at_a("    type: u1\n").replace("pos: a", "pos: 4 / a"),
            &[1, 5, 6],
            format!(r#"{{"a":1}}{OUTSIDE}"#),
        ),
        // In the stream of something else, the place is one of that stream.
        (
            described(
                "seq:\n  - id: a\n    type: u1\n  - id: body\n    size: 2\n    type: all\n\
                 instances:\n  far:\n    io: body._io\n    pos: a\n    type: u1\n\
                 types:\n  all:\n    seq:\n      - id: bytes\n        size-eos: true\n",
            ),
            &[2, 5, 6, 7],
            format!(r#"{{"a":2,"body":{{"bytes":"0506"}}}}{NO_MATCH}"#),
        ),
    ];
    for (source, input, expected) in &cases {
        assert_eq!(&read(source, input), expected, "{input:?}\n{source}");
    }
}

#[test]
fn an_instance_that_the_sequence_asks_for_must_be_there() {
    // Each field asks for the instance in its own way: where the instance
    // cannot be read, Kaitai fails when it reads the field.
    let far = "instances:\n  far:\n    pos: a\n    type: u1\n";
    let asked = [
        ("a size", "  - id: x\n    size: far\n".to_string()),
        ("a condition", "  - id: x\n    type: u1\n    if: far == 0\n".into()),
        (
            "a repetition",
            "  - id: x\n    type: u1\n    repeat: expr\n    repeat-expr: far\n".into(),
        ),
        (
            "what ends a repetition",
            "  - id: x\n    type: u1\n    repeat: until\n    repeat-until: _ == far\n".into(),
        ),
        (
            "a choice of type",
            "  - id: x\n    type:\n      switch-on: far\n      cases:\n        0: u1\n        _: u2\n"
                .into(),
        ),
        (
            "what a field must be",
            "  - id: x\n    type: u1\n    valid:\n      expr: _ >= far\n".into(),
        ),
        ("a computed instance", "  - id: x\n    size: twice\n".into()),
        ("the position of an instance asked for", "  - id: x\n    size: next\n".into()),
    ];
    let more = "  twice:\n    value: far * 2\n  next:\n    pos: far + 2\n    type: u1\n";
    for (what, field) in &asked {
        let source = described(&format!(
            "seq:\n  - id: a\n    type: u1\n{field}{far}{more}"
        ));
        let lowered = lowered(&source);
        assert_eq!(lowered.unread, Vec::<String>::new(), "{what}");
        // The byte at 2 is 0, and the one at 9 is not there.
        assert_ne!(found(&lowered, &[2, 0, 0, 0]), "no match", "{what}");
        assert_eq!(found(&lowered, &[9, 0, 0, 0]), "no match", "{what}");
    }
    // Asked for, it is in the data and nothing is told of it.
    let source = described(&format!(
        "seq:\n  - id: a\n    type: u1\n{}{far}",
        asked[0].1
    ));
    assert_eq!(read(&source, &[2, 0, 0, 0]), r#"{"a":2,"x":"","far":0}"#);
    // One that fails what it must be is no match, when it is asked for.
    let checked = format!("{source}    valid: 0\n");
    assert_eq!(read(&checked, &[2, 0, 0, 0]), r#"{"a":2,"x":"","far":0}"#);
    assert_eq!(read(&checked, &[2, 0, 1, 0]), "no match");
    assert_eq!(read(&checked, &[9, 0, 1, 0]), "no match");
}

#[test]
fn what_names_an_instance_left_out_is_not_there_either() {
    // A computed instance that names it is nothing: an instance placed by
    // it is left out, and a field of the sequence sized by it is no match.
    let source = described(
        "
seq:
  - id: a
    type: u1
instances:
  far:
    pos: a
    type: u1
  twice:
    value: far * 2
  by_far:
    pos: far
    type: u1
  by_twice:
    pos: twice
    type: u1
  sized:
    pos: 0
    size: twice
  near:
    pos: 0
    type: u1
",
    );
    assert_eq!(
        read(&source, &[2, 9, 1, 7]),
        r#"{"a":2,"far":1,"by_far":9,"by_twice":1,"sized":"0209","near":2}"#
    );
    assert_eq!(
        read(&source, &[5, 9, 1, 7]),
        concat!(
            r#"{"a":5,"near":5}"#,
            "; far (t/far): its position is not in its stream",
            "; by_far (t/by_far): its position cannot be worked out",
            "; by_twice (t/by_twice): its position cannot be worked out",
            // Its place is known and in the stream: what cannot be worked
            // out is how long it is, which is told as what is read there.
            "; sized (t/sized): the bytes at its position do not match",
        )
    );
    // Whatever the order they are written in: what another needs is read
    // before it.
    let turned = source.replace("  far:\n    pos: a\n    type: u1\n", "")
        + "  far:\n    pos: a\n    type: u1\n";
    assert!(read(&turned, &[5, 9, 1, 7]).starts_with(r#"{"a":5,"near":5}; "#));
    assert_eq!(
        lowered(&turned).left_out_names(&[5, 9, 1, 7]),
        ["t/far", "t/by_far", "t/by_twice", "t/sized"]
    );
    let asked = source.replace("instances:", "  - id: x\n    size: twice\ninstances:");
    assert_eq!(read(&asked, &[5, 9, 1, 7]), "no match");
    assert!(read(&asked, &[2, 9, 0, 7]).starts_with(r#"{"a":2,"x":"","far":0,"#));
}

/// The names of the instances left out of a file, in the order told.
trait Names {
    fn left_out_names(&self, input: &[u8]) -> Vec<String>;
}

impl Names for Lowered {
    fn left_out_names(&self, input: &[u8]) -> Vec<String> {
        let parsed = plan::run(&self.plan, input).unwrap().expect("no match");
        let left = self.left_out(&parsed);
        left.into_iter().map(|left| left.name).collect()
    }
}

/// Boxes that each say where a byte is, which must be at most 9.
const BOXES: &str = "
seq:
  - id: n
    type: u1
  - id: boxes
    type: box
    repeat: expr
    repeat-expr: n
instances:
  first:
    pos: 1
    type: box
types:
  box:
    seq:
      - id: ofs
        type: u1
    instances:
      far:
        pos: ofs
        type: u1
        valid:
          max: 9
";

#[test]
fn an_instance_left_out_is_told_by_its_path_in_the_data() {
    let lowered = lowered(&described(BOXES));
    assert_eq!(
        found(&lowered, &[3, 0, 3, 2]),
        concat!(
            r#"{"n":3,"boxes":[{"ofs":0,"far":3},{"ofs":3,"far":2},{"ofs":2,"far":3}],"#,
            r#""first":{"ofs":0,"far":3}}"#
        )
    );
    // The second box points past the end, and the third at a byte that is
    // too large: each is told with its number among the boxes.
    let parsed = plan::run(&lowered.plan, &[3, 0, 9, 4, 10])
        .unwrap()
        .unwrap();
    let expected = [
        LeftOut {
            path: "boxes/1/far".into(),
            name: "t::box/far".into(),
            why: Missing::Outside,
        },
        LeftOut {
            path: "boxes/2/far".into(),
            name: "t::box/far".into(),
            why: Missing::NoMatch,
        },
    ];
    assert_eq!(lowered.left_out(&parsed), expected);
    assert_eq!(
        json(&lowered, &parsed, &[3, 0, 9, 4, 10]).unwrap(),
        r#"{"n":3,"boxes":[{"ofs":0,"far":3},{"ofs":9},{"ofs":4}],"first":{"ofs":0,"far":3}}"#
    );
    // In an instance that is a structure, its path goes through it.
    assert_eq!(
        found(&lowered, &[1, 7, 0]),
        concat!(
            r#"{"n":1,"boxes":[{"ofs":7}],"first":{"ofs":7}}"#,
            "; boxes/0/far (t::box/far): its position is not in its stream",
            "; first/far (t::box/far): its position is not in its stream",
        )
    );
}

#[test]
fn an_instance_read_in_part_is_left_out_whole() {
    // The structure it reads has a field that needs an instance, and one
    // that nothing asks for.
    let source = described(
        "
seq:
  - id: a
    type: u1
instances:
  outer:
    pos: 1
    type: holder
types:
  holder:
    seq:
      - id: ofs
        type: u1
      - id: x
        size: inner
      - id: tail
        type: u1
    instances:
      inner:
        pos: ofs
        type: u1
      spare:
        pos: ofs + 1
        type: u1
",
    );
    assert_eq!(
        read(&source, &[7, 3, 5, 0, 6]),
        r#"{"a":7,"outer":{"ofs":3,"x":"","tail":5,"inner":0,"spare":6}}"#
    );
    // What nothing asks for is left out of the structure, which is there.
    assert_eq!(
        read(&source, &[7, 3, 5, 0]),
        concat!(
            r#"{"a":7,"outer":{"ofs":3,"x":"","tail":5,"inner":0}}"#,
            "; outer/spare (t::holder/spare): the bytes at its position do not match",
        )
    );
    // What its sequence asks for is not there: the structure does not
    // match, and nothing of it is in the data, the field read before too.
    assert_eq!(
        read(&source, &[7, 9, 5, 6]),
        r#"{"a":7}; outer (t/outer): the bytes at its position do not match"#
    );
    // Its sequence ends too soon, after two fields.
    assert_eq!(
        read(&source, &[0, 0]).replace(r#"{"a":0}"#, r#"{"a":7}"#),
        r#"{"a":7}; outer (t/outer): the bytes at its position do not match"#
    );
    // Every span left is one of the data: none of the part that was read.
    let lowered = lowered(&source);
    let parsed = plan::run(&lowered.plan, &[7, 9, 5, 6]).unwrap().unwrap();
    let names: Vec<_> = parsed
        .spans
        .iter()
        .map(|span| &lowered.plan.fields[span.field as usize])
        .collect();
    assert_eq!(names, ["t/a", "t/outer"]);
    assert_eq!(
        parsed.spans[1],
        Span {
            start: 1,
            end: 1,
            field: parsed.spans[1].field,
            inside: 0
        }
    );
}

#[test]
fn a_value_handed_down_or_given_back_is_there_for_who_uses_it() {
    // A value is handed down whether the structure uses it or not: it is
    // the one who uses it that is not there.
    let handed = |kid: &str| {
        described(&format!(
            "seq:\n  - id: a\n    type: u1\n  - id: child\n    type: kid\n\
             instances:\n  far:\n    pos: a\n    type: u1\n\
             types:\n  kid:\n    seq:\n      - id: b\n{kid}"
        ))
    };
    let instance = handed(
        "        type: u1\n    instances:\n      there:\n        pos: _parent.far\n        type: u1\n",
    );
    assert_eq!(
        read(&instance, &[2, 9, 1, 2]),
        r#"{"a":2,"child":{"b":9,"there":9},"far":1}"#
    );
    assert_eq!(
        read(&instance, &[5, 9, 1, 2]),
        concat!(
            r#"{"a":5,"child":{"b":9}}"#,
            "; far (t/far): its position is not in its stream",
            "; child/there (t::kid/there): its position cannot be worked out",
        )
    );
    let sequence = handed("        size: _parent.far\n");
    assert_eq!(
        read(&sequence, &[2, 9, 1, 2]),
        r#"{"a":2,"child":{"b":"09"},"far":1}"#
    );
    assert_eq!(read(&sequence, &[5, 9, 1, 2]), "no match");
    // The same for the instance of a structure that the one above names.
    let given = |user: &str| {
        described(&format!(
            "seq:\n  - id: child\n    type: kid\n{user}\
             types:\n  kid:\n    seq:\n      - id: a\n        type: u1\n\
             \x20   instances:\n      far:\n        pos: a\n        type: u1\n"
        ))
    };
    let sequence = given("  - id: x\n    size: child.far\n");
    assert_eq!(
        read(&sequence, &[2, 9, 1, 2]),
        r#"{"child":{"a":2,"far":1},"x":"09"}"#
    );
    assert_eq!(read(&sequence, &[5, 9, 1, 2]), "no match");
    let instance = given("instances:\n  x:\n    pos: child.far\n    type: u1\n");
    assert_eq!(
        read(&instance, &[2, 9, 1, 2]),
        r#"{"child":{"a":2,"far":1},"x":9}"#
    );
    assert_eq!(
        read(&instance, &[5, 9, 1, 2]),
        concat!(
            r#"{"child":{"a":5}}"#,
            "; child/far (t::kid/far): its position is not in its stream",
            "; x (t/x): its position cannot be worked out",
        )
    );
}

#[test]
fn a_condition_says_first_whether_an_instance_is_read() {
    let source = described(
        "
seq:
  - id: a
    type: u1
instances:
  far:
    pos: 9
    type: u1
    if: 4 / a == 2
",
    );
    // Not read, by what the description says: nothing was left out.
    assert_eq!(read(&source, &[1, 9]), r#"{"a":1}"#);
    // Read, and not there.
    assert_eq!(
        read(&source, &[2, 9]),
        r#"{"a":2}; far (t/far): its position is not in its stream"#
    );
    // Whether it is read cannot be worked out.
    assert_eq!(
        read(&source, &[0, 9]),
        r#"{"a":0}; far (t/far): its position cannot be worked out"#
    );
    let mut long = vec![2; 10];
    long[9] = 7;
    assert_eq!(read(&source, &long), r#"{"a":2,"far":7}"#);
}

#[test]
fn whether_an_instance_was_read_is_kept_only_where_something_asks() {
    // The slots of a rule are few: an instance that nothing names takes
    // none, however many there are.
    let many = |count: usize| {
        let mut source = described("seq:\n  - id: a\n    type: u1\ninstances:\n");
        for nth in 0..count {
            source += &format!("  i{nth}:\n    pos: a + {nth}\n    type: u1\n");
        }
        source
    };
    let slots = |source: &str| {
        let lowered = lowered(source);
        assert_eq!(lowered.unread, Vec::<String>::new());
        lowered
            .plan
            .rules
            .iter()
            .map(|rule| rule.slots)
            .max()
            .unwrap()
    };
    let count = 3 * MAX_KEPT + 2;
    assert_eq!(slots(&many(1)), slots(&many(count)));
    let lowered_many = lowered(&many(count));
    let mut input = vec![0; 40];
    input[0] = 1;
    // Those that stand past the last of the forty bytes are left out.
    assert_eq!(lowered_many.left_out_names(&input).len(), count - 39);
    // One that the sequence names keeps its value, and is there. One that
    // another instance names keeps whether it was read too.
    let asked = many(3).replace("instances:", "  - id: x\n    size: i1\ninstances:");
    assert_eq!(slots(&asked), slots(&many(3)) + 1);
    let named = many(3) + "  by:\n    pos: i1\n    type: u1\n";
    assert_eq!(slots(&named), slots(&many(3)) + 2);
    assert_eq!(
        read(&named, &[1, 0, 2]),
        r#"{"a":1,"i0":0,"i1":2,"by":2}; i2 (t/i2): the bytes at its position do not match"#
    );
    assert_eq!(
        read(&named, &[2, 0, 2]),
        concat!(
            r#"{"a":2,"i0":2}"#,
            "; i1 (t/i1): the bytes at its position do not match",
            "; i2 (t/i2): its position is not in its stream",
            "; by (t/by): its position cannot be worked out",
        )
    );
}

#[test]
fn a_repeated_instance_that_an_expression_names_is_left_out_as_any_other() {
    // Its elements are found again where they are named: whoever names
    // one asks whether the instance was read.
    let source = described(
        "
seq:
  - id: a
    type: u1
instances:
  some:
    pos: a
    type: u1
    repeat: expr
    repeat-expr: 2
  by:
    pos: some[1]
    type: u1
",
    );
    assert_eq!(read(&source, &[1, 0, 2]), r#"{"a":1,"some":[0,2],"by":2}"#);
    let left = "some (t/some): the bytes at its position do not match";
    let by = "by (t/by): its position cannot be worked out";
    assert_eq!(
        read(&source, &[2, 0, 2]),
        format!(r#"{{"a":2}}; {left}; {by}"#)
    );
    // One that the sequence names must be there.
    let asked = source.replace("instances:", "  - id: x\n    size: some[0]\ninstances:");
    assert_eq!(
        read(&asked, &[1, 0, 2]),
        r#"{"a":1,"x":"","some":[0,2],"by":2}"#
    );
    assert_eq!(read(&asked, &[2, 0, 2]), "no match");
    // The same with nothing that names it.
    let alone = source.replace("  by:\n    pos: some[1]\n    type: u1\n", "");
    assert_eq!(
        read(&alone, &[2, 0, 2]),
        r#"{"a":2}; some (t/some): the bytes at its position do not match"#
    );
}

#[test]
fn what_was_left_out_is_not_why_a_file_does_not_match() {
    // The instance of the first structure is tried, and fails further in
    // the file than where the file stops being what the description says.
    let source = |far: &str| {
        described(&format!(
            "seq:\n  - id: child\n    type: kid\n  - id: magic\n    contents: m\n\
             types:\n  kid:\n    seq:\n      - id: a\n        type: u1\n\
             \x20   instances:\n      far:\n{far}"
        ))
    };
    for far in [
        "        pos: 3\n        contents: z\n",
        "        pos: 200\n        type: u1\n",
        "        pos: 2\n        size: 9\n",
    ] {
        let lowered = lowered(&source(far));
        let input = [1, b'x', 0, b'y'];
        let (answer, stopped) = plan::run_explained(&lowered.plan, &input);
        assert_eq!(answer, Ok(None), "{far}");
        let stopped = stopped.expect("a place");
        assert_eq!(stopped.at, 1, "{far}");
        let whys: Vec<_> = stopped.tries.iter().map(|one| one.why.clone()).collect();
        assert_eq!(whys, [Reason::NotBytes(b"m".to_vec())], "{far}");
        let field = stopped.tries[0].fields.last().unwrap().field;
        assert_eq!(lowered.plan.fields[field as usize], "t/magic", "{far}");
        // With the magic there, the file matches without the instance.
        let lowered_left = found(&lowered, &[1, b'm', 0, b'y']);
        assert!(
            lowered_left.starts_with(r#"{"child":{"a":1},"magic":"6d"}; child/far"#),
            "{lowered_left}"
        );
    }
}

#[test]
fn bits_are_taken_the_same_whether_an_instance_is_read_or_left_out() {
    // The instance is read in the middle of the sequence, for a value
    // handed down: the bit fields after it start at the same byte and bit
    // on both ways.
    let source = described(
        "
seq:
  - id: a
    type: u1
  - id: high
    type: b4
  - id: low
    type: b4
  - id: child
    type: kid
  - id: three
    type: b3
  - id: five
    type: b5
instances:
  far:
    pos: a
    type: b3
types:
  kid:
    seq:
      - id: b
        type: u1
    instances:
      there:
        pos: _parent.far
        type: b6
",
    );
    assert_eq!(
        read(&source, &[2, 0xa5, 0xc0, 0x6f, 0, 0, 0xc3]),
        concat!(
            r#"{"a":2,"high":10,"low":5,"child":{"b":192,"there":48},"#,
            r#""three":3,"five":15,"far":6}"#
        )
    );
    assert_eq!(
        read(&source, &[9, 0xa5, 0xc0, 0x6f, 0, 0, 0xc3]),
        concat!(
            r#"{"a":9,"high":10,"low":5,"child":{"b":192},"three":3,"five":15}"#,
            "; far (t/far): its position is not in its stream",
            "; child/there (t::kid/there): its position cannot be worked out",
        )
    );
    // The same with a byte begun before the structure, which starts at
    // the next one: the bits after it are those of the same byte.
    let begun = source.replace("  - id: low\n    type: b4\n", "");
    assert_eq!(
        read(&begun, &[2, 0xa5, 0xc0, 0x6f, 0, 0, 0xc3]),
        r#"{"a":2,"high":10,"child":{"b":192,"there":48},"three":3,"five":15,"far":6}"#
    );
    assert_eq!(
        read(&begun, &[9, 0xa5, 0xc0, 0x6f, 0, 0, 0xc3]),
        concat!(
            r#"{"a":9,"high":10,"child":{"b":192},"three":3,"five":15}"#,
            "; far (t/far): its position is not in its stream",
            "; child/there (t::kid/there): its position cannot be worked out",
        )
    );
    // Asked for by a field that comes after a byte begun, it is refused
    // by name as it was: where the stream goes to it cannot be said.
    let asked = begun.replace("    type: kid\n", "    type: kid\n    if: far == 6\n");
    let found = refused(&asked);
    let expected = "t/child: bits/before an instance that an expression needs";
    assert!(found.contains(&expected.to_string()), "{found:?}");
}

#[test]
fn an_instance_that_reads_itself_is_read_once_and_a_list_to_its_end() {
    // The same type at the same place, with no end: it is the structure
    // that is being read, and is not one that is left out.
    let source = described(
        "
seq:
  - id: a
    type: u1
instances:
  again:
    pos: 0
    type: t
",
    );
    let itself = lowered(&source);
    assert_eq!(itself.unread, Vec::<String>::new());
    assert_eq!(found(&itself, &[1, 2]), r#"{"a":1,"again":{"path":""}}"#);
    // A list that ends is read, each node in the one before.
    let list = described(
        "
seq:
  - id: next
    type: u1
instances:
  then:
    pos: next
    type: t
    if: next != 0
",
    );
    let lowered = lowered(&list);
    assert_eq!(
        found(&lowered, &[2, 0, 1]),
        r#"{"next":2,"then":{"next":1,"then":{"next":0}}}"#
    );
    // One that leaves the file stops there, and is told.
    assert_eq!(
        found(&lowered, &[2, 0, 9]),
        concat!(
            r#"{"next":2,"then":{"next":9}}"#,
            "; then/then (t/then): its position is not in its stream",
        )
    );
    // A long one is read as far as before instances could be left out:
    // each node is no deeper than seven operations.
    let long: Vec<u8> = (1..=140).chain([0]).collect();
    let parsed = plan::run(&lowered.plan, &long).unwrap().expect("no match");
    assert_eq!(parsed.spans.len(), 2 * 140 + 1);
    assert!(lowered.left_out(&parsed).is_empty());
}

#[test]
fn marks_that_are_not_those_of_a_run_do_not_crash() {
    let lowered = lowered(&described(BOXES));
    // The field of this name that is read this way.
    let id = |name: &str, reading: Reading| {
        let is =
            |at: &usize| lowered.plan.fields[*at] == name && lowered.fields[*at].reading == reading;
        (0..lowered.fields.len()).find(is).expect("a field") as u32
    };
    let outside = id("t::box/far", Reading::LeftOut(Missing::Outside));
    let no_match = id("t::box/far", Reading::LeftOut(Missing::NoMatch));
    let boxes = id("t/boxes", Reading::Array);
    let span = |field, inside| Span {
        start: 0,
        end: 0,
        field,
        inside,
    };
    // Fields that no plan has, a count of fields inside that goes past the
    // end, a mark outside every structure.
    let spans = vec![
        span(9999, 7),
        span(outside, 0),
        span(boxes, u32::MAX),
        span(no_match, 0),
    ];
    let parsed = Parsed {
        end: 0,
        spans,
        streams: Vec::new(),
    };
    let left: Vec<_> = lowered
        .left_out(&parsed)
        .iter()
        .map(LeftOut::to_string)
        .collect();
    assert_eq!(
        left,
        [
            "far (t::box/far): its position is not in its stream",
            "boxes/0 (t::box/far): the bytes at its position do not match",
        ]
    );
    // A mark holds nothing: the data says so, and does not print it.
    let held = Parsed {
        end: 0,
        spans: vec![span(outside, 1), span(0, 0)],
        streams: Vec::new(),
    };
    let error = json(&lowered, &held, &[0]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "field 0: holds fields and is not a structure"
    );
    assert!(
        lowered
            .left_out(&Parsed {
                end: 0,
                spans: Vec::new(),
                streams: Vec::new(),
            })
            .is_empty()
    );
}

/// The end of a ZIP archive, written here for the test: the record that
/// ends the file, the one that comes before it in a ZIP64 archive, and
/// the first entry of the directory.
const ZIP: &str = "
meta:
  id: zip_end
  endian: le
instances:
  end:
    pos: _io.size - 22
    type: end_record
  locator:
    pos: _io.size - 42
    type: locator
  first:
    pos: end.directory_at
    type: entry
  after:
    pos: end.directory_at + end.directory_size + 22
    type: u1
types:
  end_record:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 5, 6]
      - id: disk
        type: u2
      - id: directory_disk
        type: u2
      - id: here
        type: u2
      - id: entries
        type: u2
      - id: directory_size
        type: u4
      - id: directory_at
        type: u4
      - id: comment_size
        type: u2
  locator:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 6, 7]
      - id: disk
        type: u4
      - id: at
        type: u8
      - id: disks
        type: u4
  entry:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 1, 2]
      - id: made_by
        type: u2
";

#[test]
fn a_real_archive_is_read_without_the_records_it_does_not_have() {
    let lowered = lowered(ZIP);
    assert_eq!(lowered.unread, Vec::<String>::new());
    let zip = include_bytes!("../../trame-core/tests/data/tiny.zip");
    // It is not a ZIP64 archive: the bytes where the locator would be are
    // the end of a name. Nothing comes after its last record.
    assert_eq!(&zip[228..232], b"r/ro");
    assert_eq!(
        found(&lowered, zip),
        concat!(
            r#"{"end":{"magic":"504b0506","disk":0,"directory_disk":0,"here":2,"entries":2,"#,
            r#""directory_size":123,"directory_at":125,"comment_size":0},"#,
            r#""first":{"magic":"504b0102","made_by":788}}"#,
            "; locator (zip_end/locator): the bytes at its position do not match",
            "; after (zip_end/after): the bytes at its position do not match",
        )
    );
    // A file of another kind has none of them: every instance is left
    // out, and with no sequence to read the description says nothing
    // against the file.
    let wav = include_bytes!("../../trame-core/tests/data/tiny.wav");
    assert_eq!(
        found(&lowered, wav),
        concat!(
            "{}",
            "; end (zip_end/end): the bytes at its position do not match",
            "; locator (zip_end/locator): the bytes at its position do not match",
            "; first (zip_end/first): its position cannot be worked out",
            "; after (zip_end/after): its position cannot be worked out",
        )
    );
    // Cut before its last record, the archive is no shorter than what the
    // locator would take.
    assert_eq!(found(&lowered, &zip[..30]).matches("; ").count(), 4);
    assert!(
        found(&lowered, &zip[..30])
            .contains("; locator (zip_end/locator): its position is not in its stream")
    );
}
