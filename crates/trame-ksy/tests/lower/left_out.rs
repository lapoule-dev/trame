//! Instances that cannot be read in a file: left out and told when nothing
//! asks for them, no match when the sequence needs them. Those that no plan
//! can read: left unread, each with what was refused of it. The plans are
//! run on bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{LeftOut, MAX_KEPT, Missing, Reading};
use trame_core::plan::{self, Parsed, Reason, Span};
use trame_testing::files::sample;
use trame_testing::lowering::{described, found, held, lowered, numbered, reads, refused, unreads};

/// Holds what is read, the reasons why an instance is not there being
/// written in one word.
#[track_caller]
fn leaves(source: &str, lines: &str) {
    held(source, lines, |lowered, input| {
        assert_eq!(lowered.unread, [""; 0]);
        let found = found(lowered, input);
        let found = found.replace("its position is not in its stream", "OUTSIDE");
        let found = found.replace("its position cannot be worked out", "UNPLACED");
        found.replace("the bytes at its position do not match", "OTHER")
    });
}

#[test]
fn an_instance_that_nothing_asks_for_is_left_out_where_it_cannot_be_read() {
    let source = "seq: [{id: a, type: s1}]\ninstances: {far: {$}}\ntypes: {pair: {seq: [{id: m, contents: z}, {id: n, type: u1}]}}\n";
    leaves(
        &described(source),
        r#"
        pos: a, type: u1 => 020007 => {"a":2,"far":7}
        => 040007 => {"a":4}; far (t/far): OUTSIDE
        => ff0007 => {"a":-1}; far (t/far): OUTSIDE
        # At the end of the stream there is a place, and no byte in it.
        => 030007 => {"a":3}; far (t/far): OTHER
        pos: a, size: 0 => 030007 => {"a":3,"far":""}
        # The bytes there are not those it must be, or there are not so many.
        pos: a, contents: z => 01 'z' => {"a":1,"far":"7a"}
        => 01 'y' => {"a":1}; far (t/far): OTHER
        pos: a, type: u1, valid: {max: 9} => 010a => {"a":1}; far (t/far): OTHER
        pos: a, size: 3 => 010506 => {"a":1}; far (t/far): OTHER
        pos: a, type: u2, repeat: expr, repeat-expr: 2 => 01050607 => {"a":1}; far (t/far): OTHER
        # A structure in it does not match.
        pos: a, type: pair => 01 'z' 04 => {"a":1,"far":{"m":"7a","n":4}}
        => 01 'y' 04 => {"a":1}; far (t/far): OTHER
        # What says where it is cannot be worked out.
        pos: 4 / a, type: u1 => 000506 => {"a":0}; far (t/far): UNPLACED
        => 020506 => {"a":2,"far":6}
        => 010506 => {"a":1}; far (t/far): OUTSIDE
        # A condition says first whether it is read: nothing is left out by
        # what the description says.
        pos: 9, type: u1, if: 4 / a == 2 => 0109 => {"a":1}
        => 0209 => {"a":2}; far (t/far): OUTSIDE
        => 0009 => {"a":0}; far (t/far): UNPLACED
        => 02*9 07 => {"a":2,"far":7}
        "#,
    );
    // In the stream of something else, the place is one of that stream.
    leaves(
        &described(
            "seq: [{id: a, type: u1}, {id: body, size: 2, type: all}]\ninstances: {far: {io: body._io, pos: a, type: u1}}\ntypes: {all: {seq: [{id: bytes, size-eos: true}]}}\n",
        ),
        r#"02050607 => {"a":2,"body":{"bytes":"0506"}}; far (t/far): OTHER"#,
    );
}

#[test]
fn an_instance_that_the_sequence_asks_for_must_be_there() {
    // Each field asks for the instance in its own way: where the instance
    // cannot be read, Kaitai fails when it reads the field. The byte at 2 is
    // 0, and the one at 9 is not there.
    let source = described(
        "seq: [{id: a, type: u1}, {id: x, $}]\ninstances: {far: {pos: a, type: u1}, twice: {value: far * 2}, next: {pos: far + 2, type: u1}}\n",
    );
    for keys in [
        "size: far",
        "type: u1, if: far == 0",
        "type: u1, repeat: expr, repeat-expr: far",
        "type: u1, repeat: until, repeat-until: _ == far",
        "type: {switch-on: far, cases: {0: u1, _: u2}}",
        "type: u1, valid: {expr: _ >= far}",
        "size: twice",
        "size: next",
    ] {
        let lowered = lowered(&source.replace('$', keys));
        assert_eq!(lowered.unread, [""; 0], "{keys}");
        let there = found(&lowered, &[2, 0, 0, 0]);
        assert!(
            there.contains(r#""far":0"#) && !there.contains(';'),
            "{keys}: {there}"
        );
        assert_eq!(found(&lowered, &[9, 0, 0, 0]), "no match", "{keys}");
    }
    // One that fails what it must be is no match, when it is asked for.
    leaves(
        &described(
            "seq: [{id: a, type: u1}, {id: x, size: far}]\ninstances: {far: {pos: a, type: u1, valid: 0}}\n",
        ),
        r#"
        02000000 => {"a":2,"x":"","far":0}
        02000100 => no match
        09000100 => no match
        "#,
    );
}

#[test]
fn what_names_an_instance_left_out_is_not_there_either() {
    // A computed instance that names it is nothing: an instance placed by it
    // is left out, and a field of the sequence sized by it is no match. The
    // place of `sized` is known and in the stream: what cannot be worked out
    // is how long it is, which is told as what is read there.
    let source = "
seq: [{id: a, type: u1}, {id: x, size: $}]
instances: {FIRST, twice: {value: far * 2}, by_far: {pos: far, type: u1}, by_twice: {pos: twice, type: u1}, sized: {pos: 0, size: twice}, near: {pos: 0, type: u1}LAST}
";
    let far = "far: {pos: a, type: u1}";
    leaves(
        &described(&source.replace("FIRST", far).replace("LAST", "")),
        r#"
        0 => 02090107 => {"a":2,"x":"","far":1,"by_far":9,"by_twice":1,"sized":"0209","near":2}
        => 05090107 => {"a":5,"x":"","near":5}; far (t/far): OUTSIDE; by_far (t/by_far): UNPLACED; by_twice (t/by_twice): UNPLACED; sized (t/sized): OTHER
        twice => 05090107 => no match
        => 02090007 => {"a":2,"x":"","far":0,"by_far":2,"by_twice":2,"sized":"","near":2}
        "#,
    );
    // Whatever the order they are written in: what another needs is read
    // before it.
    leaves(
        &described(
            &source
                .replace("FIRST, ", "")
                .replace("LAST", &format!(", {far}")),
        ),
        r#"0 => 05090107 => {"a":5,"x":"","near":5}; far (t/far): OUTSIDE; by_far (t/by_far): UNPLACED; by_twice (t/by_twice): UNPLACED; sized (t/sized): OTHER"#,
    );
    // The elements of one that is repeated are found again where they are
    // named: whoever names one asks whether the instance was read.
    leaves(
        &described(
            "seq: [{id: a, type: u1}, {id: x, size: '$'}]\ninstances: {some: {pos: a, type: u1, repeat: expr, repeat-expr: 2}, by: {pos: 'some[1]', type: u1}}\n",
        ),
        r#"
        0 => 010002 => {"a":1,"x":"","some":[0,2],"by":2}
        => 020002 => {"a":2,"x":""}; some (t/some): OTHER; by (t/by): UNPLACED
        some[0] => 010002 => {"a":1,"x":"","some":[0,2],"by":2}
        => 020002 => no match
        "#,
    );
}

#[test]
fn a_value_handed_down_or_given_back_is_there_for_who_uses_it() {
    // A value is handed down whether the structure uses it or not: it is the
    // one who uses it that is not there. The same for the instance of a
    // structure that the one above names.
    leaves(
        "{meta: {id: t}, $}",
        r#"
        seq: [{id: a, type: u1}, {id: kid, type: kid}], instances: {far: {pos: a, type: u1}}, types: {kid: {seq: [{id: b, type: u1}], instances: {there: {pos: _parent.far, type: u1}}}}
          => 02090102 => {"a":2,"kid":{"b":9,"there":9},"far":1}
        => 05090102 => {"a":5,"kid":{"b":9}}; far (t/far): OUTSIDE; kid/there (t::kid/there): UNPLACED
        seq: [{id: a, type: u1}, {id: kid, type: kid}], instances: {far: {pos: a, type: u1}}, types: {kid: {seq: [{id: b, size: _parent.far}]}}
          => 02090102 => {"a":2,"kid":{"b":"09"},"far":1}
        => 05090102 => no match
        seq: [{id: kid, type: kid}, {id: x, size: kid.far}], types: {kid: {seq: [{id: a, type: u1}], instances: {far: {pos: a, type: u1}}}}
          => 02090102 => {"kid":{"a":2,"far":1},"x":"09"}
        => 05090102 => no match
        seq: [{id: kid, type: kid}], instances: {x: {pos: kid.far, type: u1}}, types: {kid: {seq: [{id: a, type: u1}], instances: {far: {pos: a, type: u1}}}}
          => 02090102 => {"kid":{"a":2,"far":1},"x":9}
        => 05090102 => {"kid":{"a":5}}; kid/far (t::kid/far): OUTSIDE; x (t/x): UNPLACED
        "#,
    );
}

/// Boxes that each say where a byte is, which must be at most 9.
const BOXES: &str = "
seq: [{id: n, type: u1}, {id: boxes, type: box, repeat: expr, repeat-expr: n}]
instances: {first: {pos: 1, type: box}}
types: {box: {seq: [{id: ofs, type: u1}], instances: {far: {pos: ofs, type: u1, valid: {max: 9}}}}}
";

#[test]
fn an_instance_left_out_is_told_by_its_path_in_the_data() {
    // The second box points past the end, and the third at a byte that is too
    // large: each is told with its number among the boxes. In an instance
    // that is a structure, its path goes through it.
    leaves(
        &described(BOXES),
        r#"
        03000302 => {"n":3,"boxes":[{"ofs":0,"far":3},{"ofs":3,"far":2},{"ofs":2,"far":3}],"first":{"ofs":0,"far":3}}
        030009040a => {"n":3,"boxes":[{"ofs":0,"far":3},{"ofs":9},{"ofs":4}],"first":{"ofs":0,"far":3}}; boxes/1/far (t::box/far): OUTSIDE; boxes/2/far (t::box/far): OTHER
        010700 => {"n":1,"boxes":[{"ofs":7}],"first":{"ofs":7}}; boxes/0/far (t::box/far): OUTSIDE; first/far (t::box/far): OUTSIDE
        "#,
    );
    // The structure it reads has a field that needs an instance, and one that
    // nothing asks for. This one is left out of the structure, which is
    // there. When the other is not there, or when the sequence ends too soon,
    // the structure does not match, and nothing of it is in the data.
    let source = described(
        "
seq: [{id: a, type: u1}]
instances: {outer: {pos: 1, type: holder}}
types: {holder: {seq: [{id: ofs, type: u1}, {id: x, size: inner}, {id: tail, type: u1}], instances: {inner: {pos: ofs, type: u1}, spare: {pos: ofs + 1, type: u1}}}}
",
    );
    leaves(
        &source,
        r#"
        0703050006 => {"a":7,"outer":{"ofs":3,"x":"","tail":5,"inner":0,"spare":6}}
        07030500 => {"a":7,"outer":{"ofs":3,"x":"","tail":5,"inner":0}}; outer/spare (t::holder/spare): OTHER
        07090506 => {"a":7}; outer (t/outer): OTHER
        0000 => {"a":0}; outer (t/outer): OTHER
        "#,
    );
    // None of the part that was read is left.
    let left = plan::run(&lowered(&source).plan, &[7, 9, 5, 6])
        .unwrap()
        .unwrap()
        .spans;
    assert_eq!(
        (left.len(), left[1].start, left[1].end, left[1].inside),
        (2, 1, 1, 0)
    );
}

#[test]
fn whether_an_instance_was_read_is_kept_only_where_something_asks() {
    // The slots of a rule are few: an instance that nothing names takes none,
    // however many there are. One that the sequence names keeps its value,
    // and is there. One that another instance names keeps whether it was read
    // too.
    let many = |count: usize, field: &str, more: &str| {
        let instances = numbered(0..count, "", "  i#: {pos: a + #, type: u1}\n");
        described(&format!(
            "seq: [{{id: a, type: u1}}{field}]\ninstances:\n{instances}{more}"
        ))
    };
    let slots = |source: &str| {
        let lowered = lowered(source);
        assert_eq!(lowered.unread, [""; 0]);
        lowered
            .plan
            .rules
            .iter()
            .map(|rule| rule.slots)
            .max()
            .unwrap()
    };
    let count = 3 * MAX_KEPT + 2;
    let (few, named) = (
        slots(&many(3, "", "")),
        many(3, "", "  by: {pos: i1, type: u1}\n"),
    );
    assert_eq!(slots(&many(count, "", "")), few);
    assert_eq!(slots(&many(3, ", {id: x, size: i1}", "")), few + 1);
    assert_eq!(slots(&named), few + 2);
    // Those that stand past the last of the forty bytes are left out.
    let input = [&[1][..], &[0; 39]].concat();
    assert_eq!(
        found(&lowered(&many(count, "", "")), &input)
            .matches("; ")
            .count(),
        count - 39
    );
    leaves(
        &named,
        r#"
        010002 => {"a":1,"i0":0,"i1":2,"by":2}; i2 (t/i2): OTHER
        020002 => {"a":2,"i0":2}; i1 (t/i1): OTHER; i2 (t/i2): OUTSIDE; by (t/by): UNPLACED
        "#,
    );
}

#[test]
fn what_was_left_out_is_not_why_a_file_does_not_match() {
    // The instance of the first structure is tried, and fails further in the
    // file than where the file stops being what the description says. With
    // the magic there, the file matches without the instance.
    let source = described(
        "seq: [{id: kid, type: kid}, {id: magic, contents: m}]\ntypes: {kid: {seq: [{id: a, type: u1}], instances: {far: {$}}}}\n",
    );
    for far in [
        "pos: 3, contents: z",
        "pos: 200, type: u1",
        "pos: 2, size: 9",
    ] {
        let lowered = lowered(&source.replace('$', far));
        let (answer, stopped) = plan::run_explained(&lowered.plan, &[1, b'x', 0, b'y']);
        let stopped = stopped.expect("a place");
        assert_eq!(
            (answer, stopped.at, stopped.tries.len()),
            (Ok(None), 1, 1),
            "{far}"
        );
        assert_eq!(
            stopped.tries[0].why,
            Reason::NotBytes(b"m".to_vec()),
            "{far}"
        );
        let field = stopped.tries[0].fields.last().unwrap().field;
        assert_eq!(lowered.plan.fields[field as usize], "t/magic", "{far}");
        let there = found(&lowered, &[1, b'm', 0, b'y']);
        assert!(
            there.starts_with(r#"{"kid":{"a":1},"magic":"6d"}; kid/far"#),
            "{there}"
        );
    }
}

#[test]
fn bits_are_taken_the_same_whether_an_instance_is_read_or_left_out() {
    // The instance is read in the middle of the sequence, for a value handed
    // down: the bit fields after it start at the same byte and bit on both
    // ways. The same with a byte begun before the structure, which starts at
    // the next one.
    let source = described(
        "
seq: [{id: a, type: u1}, {id: high, type: b4}, $, {id: three, type: b3}, {id: five, type: b5}]
instances: {far: {pos: a, type: b3}}
types: {kid: {seq: [{id: b, type: u1}], instances: {there: {pos: _parent.far, type: b6}}}}
",
    );
    leaves(
        &source,
        r#"
        {id: low, type: b4}, {id: kid, type: kid} => 02a5c06f0000c3 => {"a":2,"high":10,"low":5,"kid":{"b":192,"there":48},"three":3,"five":15,"far":6}
        => 09a5c06f0000c3 => {"a":9,"high":10,"low":5,"kid":{"b":192},"three":3,"five":15}; far (t/far): OUTSIDE; kid/there (t::kid/there): UNPLACED
        {id: kid, type: kid} => 02a5c06f0000c3 => {"a":2,"high":10,"kid":{"b":192,"there":48},"three":3,"five":15,"far":6}
        => 09a5c06f0000c3 => {"a":9,"high":10,"kid":{"b":192},"three":3,"five":15}; far (t/far): OUTSIDE; kid/there (t::kid/there): UNPLACED
        "#,
    );
    // Asked for by a field that comes after a byte begun, it is refused by
    // name: where the stream goes to it cannot be said.
    let found = refused(&source.replace('$', "{id: kid, type: kid, if: far == 6}"));
    let expected = "t/kid: bits/before an instance that an expression needs";
    assert!(found.iter().any(|one| one == expected), "{found:?}");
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
    let parsed = |spans: &[(u32, u32)]| {
        let span = |&(field, inside): &(u32, u32)| Span {
            start: 0,
            end: 0,
            field,
            inside,
        };
        Parsed {
            end: 0,
            spans: spans.iter().map(span).collect(),
            streams: Vec::new(),
        }
    };
    // Fields that no plan has, a count of fields inside that goes past the
    // end, a mark outside every structure.
    let left = lowered.left_out(&parsed(&[
        (9999, 7),
        (outside, 0),
        (boxes, u32::MAX),
        (no_match, 0),
    ]));
    let expected = [("far", Missing::Outside), ("boxes/0", Missing::NoMatch)];
    let expected = expected.map(|(path, why)| LeftOut {
        path: path.into(),
        name: "t::box/far".into(),
        why,
    });
    assert_eq!(left, expected);
    assert!(lowered.left_out(&parsed(&[])).is_empty());
    // A mark holds nothing: the data says so, and does not print it.
    let error = json(&lowered, &parsed(&[(outside, 1), (0, 0)]), &[0]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "field 0: holds fields and is not a structure"
    );
}

#[test]
fn a_real_archive_is_read_without_the_records_it_does_not_have() {
    // The end of a ZIP archive: the record that ends the file, the one that
    // comes before it in a ZIP64 archive, and the first entry of the
    // directory.
    let lowered = lowered(
        "
meta: {id: zip, endian: le}
instances:
  end: {pos: _io.size - 22, type: end_record}
  locator: {pos: _io.size - 42, type: locator}
  first: {pos: end.directory_at, type: entry}
  after: {pos: end.directory_at + end.directory_size + 22, type: u1}
types:
  end_record: {seq: [{id: magic, contents: [0x50, 0x4b, 5, 6]}, {id: disks, size: 6}, {id: entries, type: u2}, {id: directory_size, type: u4}, {id: directory_at, type: u4}]}
  locator: {seq: [{id: magic, contents: [0x50, 0x4b, 6, 7]}, {id: rest, size: 16}]}
  entry: {seq: [{id: magic, contents: [0x50, 0x4b, 1, 2]}, {id: made_by, type: u2}]}
",
    );
    // It is not a ZIP64 archive: the bytes where the locator would be are the
    // end of a name. Nothing comes after its last record. A file of another
    // kind has none of them: with no sequence to read, the description says
    // nothing against the file.
    let other = "the bytes at its position do not match";
    let zip = sample("tiny.zip");
    assert_eq!(
        found(&lowered, &zip),
        format!(
            r#"{{"end":{{"magic":"504b0506","disks":"000000000200","entries":2,"directory_size":123,"directory_at":125}},"first":{{"magic":"504b0102","made_by":788}}}}; locator (zip/locator): {other}; after (zip/after): {other}"#
        )
    );
    let unplaced = "its position cannot be worked out";
    assert_eq!(
        found(&lowered, &sample("tiny.wav")),
        format!(
            "{{}}; end (zip/end): {other}; locator (zip/locator): {other}; first (zip/first): {unplaced}; after (zip/after): {unplaced}"
        )
    );
    // Cut before its last record, the archive is shorter than what the
    // locator would take.
    let cut = found(&lowered, &zip[..30]);
    assert_eq!(cut.matches("; ").count(), 4);
    assert!(
        cut.contains("; locator (zip/locator): its position is not in its stream"),
        "{cut}"
    );
}

// Those that no plan can read.

#[test]
fn an_unread_instance_keeps_the_construct_that_refused_it_and_its_place() {
    let source = described(
        "
seq: [{id: a, type: u1}]
instances: {$, near: {pos: 1, type: u1}}
types: {holder: {seq: [{id: b, type: u1}], instances: {inside: {pos: 0, type: spoiled}}}, spoiled: {seq: [{id: b, size: 1, process: 'mine([])'}]}}
",
    );
    let empty = "process/argument that is an empty list";
    unreads(
        &source,
        &format!(
            "
            far: {{pos: 0, type: u1}} => all read
            far: {{size: 0, repeat: eos}} => t/far <- t/far: instance/with no position, repeated to the end of its stream
            far: {{io: a, pos: 0, type: u1}} => t/far <- t/far: instance/io that is not the stream of a structure
            far: {{pos: 0, size: 1, process: 'mine([])'}} => t/far <- t/far: {empty}
            far: {{pos: nope, type: u1}} => t/far <- t/far: expr/name not found
            # Two constructs in the way of one instance: both, sorted.
            far: {{pos: nope, size: 1, process: 'mine([])'}} => t/far <- t/far: expr/name not found; t/far: {empty}
            # In a type that the instance reads: the refusal is found there.
            far: {{pos: 0, type: spoiled}} => t/far <- t::spoiled/b: {empty}
            far: {{pos: 0, type: holder}} => t::holder/inside <- t::spoiled/b: {empty}
            # In what it needs, found there too.
            c: {{pos: b, type: u1}}, b: {{pos: d, type: u1}}, d: {{value: a1 * 2}}, a1: {{io: a, pos: 0, type: u1}} \
              => t/a1 <- t/a1: instance/io that is not the stream of a structure, \
                 t/b <- t/a1: instance/io that is not the stream of a structure, \
                 t/c <- t/a1: instance/io that is not the stream of a structure
            # Declared against the order of their names.
            zed: {{size: 0, repeat: eos}}, alpha: {{pos: nope, type: u1}} => t/alpha <- t/alpha: expr/name not found, \
                 t/zed <- t/zed: instance/with no position, repeated to the end of its stream
            "
        ),
    );
    // The instance beside it is read, and the one left unread is not in the
    // data.
    reads(
        &source,
        r#"
        far: {pos: nope, type: u1} => 0307 => {"a":3,"near":7}; unread t/far <- t/far: expr/name not found
        far: {pos: 0, type: holder} => 0307 => {"a":3,"far":{"b":3},"near":7}; unread t::holder/inside <- t::spoiled/b: process/argument that is an empty list
        "#,
    );
    // One that an expression needs is what stands in the way.
    let needing = |far: &str, size: &str| {
        refused(&source.replace('$', far).replace(
            "{id: a, type: u1}",
            &format!("{{id: a, type: u1}}, {{id: x, size: {size}}}"),
        ))
    };
    assert_eq!(needing("far: {pos: 0, type: holder}", "far.b"), ["lowered"]);
    assert_eq!(
        needing("far: {size: 0, repeat: eos}", "far.size"),
        ["t/far: instance/with no position, repeated to the end of its stream"]
    );
    let inside = [
        "t::spoiled: expr/bytes as a value".into(),
        format!("t::spoiled/b: {empty}"),
    ];
    assert_eq!(
        needing("far: {pos: 0, type: holder}", "far.inside.b"),
        inside
    );
}

#[test]
fn bytes_and_strings_read_after_they_are_asked_are_compared_with_what_is_said() {
    // A structure that is read first asks the one above it for a value of a
    // structure that is read after: the rule above reads itself ahead to hand
    // the answer, and is told which constants the value is compared with. `x`
    // and `y` have three bytes where the condition holds, two where it does
    // not: Kaitai reads them once everything is read.
    let source = "
meta: {id: t}
seq: [{id: kid, type: kid}, {id: holder, type: holder}, {id: other, size: 1, if: holder.word == \"b\"}]
types:
  kid:
    seq: [{id: v, type: u1}]
    instances: {x: {pos: 0, size: '_parent.$ ? 3 : 2'}, y: {pos: 0, size: '_parent.holder.name == [2] ? 3 : 2'}}
  holder:
    seq: [{id: n, type: u1}, {id: name, size: 1}, {id: word, type: str, size: 1, encoding: ASCII}]
    instances: {plus: {value: n + 1}, seen: {value: n.as<u1>}, same: {value: name}, said: {value: word}}
";
    // The number is 1 in each, and `y` holds of the second.
    trame_testing::lowering::each(
        source,
        "090101 'a.' | 090102 'b.' | 090103 'b.'",
        r#"
        holder.name == [1] => true false false
        holder.name == [3] => false false true
        holder.name != [1] => false true true
        holder.name == [4] => false false false
        holder.word == "a" => true false false
        holder.word == "b" => false true true
        holder.word != "b" => true false false
        # A computed instance that names them is compared as they are.
        holder.same == [3] => false false true
        holder.said == "b" => false true true
        # With one constant or another.
        holder.name == [1] or _parent.holder.name == [3] => true false true
        holder.word == "a" and _parent.holder.name == [1] => true false false
        # A number, and what it gives.
        holder.n == 1 => true true true
        holder.n == 2 => false false false
        holder.plus == 2 => true true true
        holder.seen != 1 => false false false
        "#,
        |lowered, input| {
            assert_eq!(lowered.unread, [""; 0]);
            let data = found(lowered, input);
            let long = |id: &str| data.contains(&format!(r#""{id}":"0901{:02x}""#, input[2]));
            assert_eq!(
                (long("y"), data.contains("other")),
                (input[2] == 2, input[2] != 1),
                "{data}"
            );
            long("x").to_string()
        },
    );
    // With a constant of another sort, the instance that asks is left unread,
    // and the lowering does not stop.
    unreads(
        &source.replace(r#", {id: other, size: 1, if: holder.word == "b"}"#, ""),
        r#"
        holder.n == [1] => t::kid/x <- t::holder: expr/a number compared with bytes
        holder.seen == [1] => t::kid/x <- t::holder: expr/a number compared with bytes
        holder.plus == [1] => t::kid/x <- t::holder: expr/a computed value compared with bytes
        holder.n == "a" => t::kid/x <- t::holder: expr/a number compared with a string
        holder.plus != "a" => t::kid/x <- t::holder: expr/a computed value compared with a string
        holder.name == "a" => t::kid/x <- t::holder: expr/bytes compared with a string
        holder.word == [1] => t::kid/x <- t::holder: expr/a string compared with bytes
        "#,
    );
}
