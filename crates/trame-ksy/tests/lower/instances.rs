//! Instances read at a position: where, when, and what a name is that names
//! one. The plans are run on bytes by the reference engine.

use trame_core::lower::MAX_KEPT;
use trame_testing::lowering::{
    described, found, libraries, lowered, made, numbered, places, reads, refused, refuses, spans,
    unread, unreads,
};

#[test]
fn an_instance_is_read_at_its_position_after_the_sequence() {
    // Asked for by nothing, one that cannot be read is left out: Kaitai
    // fails only when it is asked. Asked for by the sequence, it is read
    // before the field that asks, and a file where it is not does not match.
    // Before the start of the stream, it is before that of the input.
    reads(
        &described(
            "seq: [{id: a, type: u1}, {id: x, size: $}]\ninstances: {far: {pos: a, type: u2}, near: {pos: 0, type: u1}}\n",
        ),
        r#"
        0 => 02090102 => {"a":2,"x":"","far":513,"near":2}
        => 03090102 => {"a":3,"x":"","near":3}; far (t/far): the bytes at its position do not match
        => 05090102 => {"a":5,"x":"","near":5}; far (t/far): its position is not in its stream
        far => 01000002 => {"a":1,"x":"","far":0,"near":1}
        => 03090102 => no match
        => 05090102 => no match
        "#,
    );
    // The plan goes on from where it stood. An instance that has the name of
    // a field is not the one named.
    places(
        &described(
            "seq: [{id: a, type: u1}, {id: b, type: inner}, {id: x, size: b.n}]\ninstances: {a: {pos: 2, type: u1}}\ntypes: {inner: {seq: [{id: n, type: u1}], instances: {n: {pos: 0, type: u1}}}}\n",
        ),
        "050109 => 3: t/a 0..1, t/b 1..2, t::inner/n 1..2, t::inner/n 0..1, t/x 2..3, t/a 2..3",
    );
}

#[test]
fn an_instance_that_an_expression_needs_is_read_before_it_and_once() {
    // `where` is needed by `len`, and `len` by `x`. `head` is read before
    // `y`, whether `y` is there or not. In the data they come after the
    // fields, as they are declared.
    let source = described(
        "
seq: [{id: a, type: u1}, {id: x, size: len}, {id: y, size: len + head.n, if: a == 3}]
instances: {last: {pos: 0, type: u1}, len: {pos: where, type: u1}, where: {pos: a, type: u1}, head: {pos: a + 1, type: head}}
types: {head: {seq: [{id: n, type: u1}]}}
",
    );
    places(
        &source,
        "0378 7a 0601 03 01 => 4: t/a 0..1, t/where 3..4, t/len 6..7, t/x 1..2, t/head 4..5, t::head/n 4..5, t/y 2..4, t/last 0..1",
    );
    reads(
        &source,
        r#"
        0378 7a 0601 03 01 => {"a":3,"x":"78","y":"7a06","last":3,"len":1,"where":6,"head":{"n":1}}
        0278 06 0101 03 01 => {"a":2,"x":"78","last":2,"len":1,"where":6,"head":{"n":1}}
        "#,
    );
    // Named from above, from below, and through a computed instance. `z` is
    // 1 + 1 long, then `x` is 1 + 0 + 1.
    let source = described(
        "
seq: [{id: one, type: one}, {id: x, size: one.far + one.pair.q + same.p}]
instances: {same: {value: one.pair}, tag: {pos: 2, type: str, size: 1}}
types:
  one: {seq: [{id: a, type: u1}, {id: inner, type: inner}], instances: {far: {pos: 1, type: u1}, pair: {pos: 3, type: pair}}}
  inner: {seq: [{id: z, size: '_parent.far + (_root.tag == \"T\" ? 1 : 0)'}]}
  pair: {seq: [{id: p, type: u1}, {id: q, type: u1}]}
",
    );
    reads(
        &source,
        r#"
        0701 'T' 0100 => {"one":{"a":7,"inner":{"z":"0154"},"far":1,"pair":{"p":1,"q":0}},"x":"0100","tag":"T"}
        0701 'U' 0100 => {"one":{"a":7,"inner":{"z":"01"},"far":1,"pair":{"p":1,"q":0}},"x":"5501","tag":"U"}
        "#,
    );
    // By a byte order.
    reads(
        "{meta: {id: t, endian: {switch-on: mark, cases: {1: le, 2: be}}}, seq: [{id: a, type: u2}], instances: {mark: {pos: 2, type: u1}, far: {pos: 0, type: u2}}}",
        r#"
        010201 => {"a":513,"mark":1,"far":513}
        010202 => {"a":258,"mark":2,"far":258}
        010203 => no match
        "#,
    );
    // A parameter hides the instance that has its name, and no other. The
    // instance is still read, where it says.
    reads(
        &described(
            "seq: [{id: a, type: u1}, {id: b, type: inner(a)}]\ntypes: {inner: {params: [{id: $}}}\n",
        ),
        r#"
        more, type: u1}], seq: [{id: x, size: len + more}], instances: {len: {pos: 0, type: u1} => 01070809 => {"a":1,"b":{"x":"0708","len":1}}
        len, type: u1}], seq: [{id: x, size: len}], instances: {len: {pos: 0, type: u1} => 02070809 => {"a":2,"b":{"x":"0708","len":2}}
        len, type: u1}], seq: [{id: x, size: len}], instances: {len: {pos: 3, type: u1} => 03070809 => {"a":3,"b":{"x":"070809","len":9}}
        "#,
    );
}

#[test]
fn a_computed_place_is_that_of_when_it_was_first_asked_for() {
    // The way descriptions keep where a type starts: a field that is never
    // there asks for it first. Asked for by nothing before the end, it is
    // where the stream stands once everything is read.
    let source = "
seq: [{id: skipped, size: 1}, {id: parts, type: part, repeat: expr, repeat-expr: 2}, {id: last, type: part}, {id: x, size: last.start - LESS}]
types:
  part:
    seq: [$ {id: a, type: u1}, {id: b, type: u1}]
    instances: {start: {value: _io.pos}, again: {pos: start, size: 1}, whole: {value: _io.size}, ending: {pos: whole - 1, type: u1}}
";
    let save = "{id: save, size: 0, if: start < 0},";
    reads(
        &described(&source.replace("LESS", "4").replace('$', save)),
        r#"09 0102 0304 0506 07 => {"skipped":"09","parts":[{"a":1,"b":2,"again":"01","ending":7},{"a":3,"b":4,"again":"03","ending":7}],"last":{"a":5,"b":6,"again":"05","ending":7},"x":"07"}"#,
    );
    reads(
        &described(&source.replace("LESS", "7").replace('$', "")),
        r#"09 0102 0304 0506 0708 => {"skipped":"09","parts":[{"a":1,"b":2,"again":"07","ending":8},{"a":3,"b":4,"again":"07","ending":8}],"last":{"a":5,"b":6,"again":"07","ending":8},"x":""}"#,
    );
    // The place is kept, and where the stream ends needs no keeping: it is
    // the same all along. The other number is where the stream starts.
    let part = &lowered(&described(&source.replace("LESS", "4").replace('$', save)))
        .plan
        .rules[2];
    assert_eq!(
        (part.name.as_str(), part.params, part.slots),
        ("t::part", 1, 2)
    );
    // The same of a sum with it, on either side.
    reads(
        &described("seq: [{id: skipped, size: 1}, {id: one, type: part}]\ntypes: {part: {seq: [$ {id: a, type: u1}, {id: b, type: u1}], instances: {next: {value: SUM}, again: {pos: next, type: u1}}}}\n".replace("SUM", "_io.pos + 1").as_str()),
        r#"
        {id: save, size: 0, if: next < 0}, => 090102030405 => {"skipped":"09","one":{"a":1,"b":2,"again":2}}
        {id: save, size: 0, if: 0 > next}, => 090102030405 => {"skipped":"09","one":{"a":1,"b":2,"again":2}}
        {id: none, size: 0}, => 090102030405 => {"skipped":"09","one":{"none":"","a":1,"b":2,"again":4}}
        "#,
    );
    // After the field for what checks it, after the first round for what
    // ends a repetition, where the structure ends for the one that holds it,
    // at its position for an instance. Before a repetition, it is the same
    // for all its rounds.
    let source = described(
        "
seq:
  - {id: a, type: u1, valid: {expr: _ == here}}
  - {id: many, type: u1, repeat: until, repeat-until: _ == there}
  - {id: part, type: part}
  - {id: x, size: part.end}
  - {id: twice, size: once - 5, repeat: expr, repeat-expr: 2}
instances: {here: {value: _io.pos}, there: {value: _io.pos}, once: {value: _io.pos}, far: {pos: 1, size: at_far}, at_far: {value: _io.pos}}
types: {part: {seq: [{id: b, type: u1}], instances: {end: {value: _io.pos - 4}}}}
",
    );
    reads(
        &source,
        r#"
        01 090902 00 07 0809 => {"a":1,"many":[9,9,2],"part":{"b":0},"x":"07","twice":["08","09"],"far":"09"}
        01 090904 00 07 0809 => no match
        00 090902 00 07 0809 => no match
        "#,
    );
}

#[test]
fn a_position_counts_from_the_start_of_the_stream_of_the_type() {
    // The first part is read in the stream of the file, the second in the
    // three bytes it is given: it ends with them too, and there is nothing
    // before its start. At the end of the stream and past it no byte is left
    // to read, and no byte is all that is left.
    let source = described(
        "
seq: [{id: skipped, size: 1}, {id: whole, type: part}, {id: boxed, type: part, size: 3}, {id: rest, size: $}]
types: {part: {seq: [{id: at, type: s1}], instances: {far: {pos: at, type: u1}, left: {pos: at, size-eos: true}}}}
",
    );
    let (whole, far) = (r#"{"skipped":"09","whole":{"at":4,"far":"#, "(t::part/far)");
    let (left, outside) = ("(t::part/left)", "its position is not in its stream");
    reads(
        &source,
        &format!(
            r#"
            1 => 0904 01141e 28 => {whole}30,"left":"1e28"}},"boxed":{{"at":1,"far":20,"left":"141e"}},"rest":"28"}}
            => 0904 03141e 28 => {whole}30,"left":"1e28"}},"boxed":{{"at":3,"left":""}},"rest":"28"}}; boxed/far {far}: the bytes at its position do not match
            => 0904 04141e 28 => {whole}30,"left":"1e28"}},"boxed":{{"at":4,"left":""}},"rest":"28"}}; boxed/far {far}: {outside}
            => 0904 ff141e 28 => {whole}30,"left":"1e28"}},"boxed":{{"at":-1}},"rest":"28"}}; boxed/far {far}: {outside}; boxed/left {left}: {outside}
            # Asked for, they must be there.
            boxed.far => 0904 01011e 28 => {whole}30,"left":"1e28"}},"boxed":{{"at":1,"far":1,"left":"011e"}},"rest":"28"}}
            => 0904 03011e 28 => no match
            => 0904 04011e 28 => no match
            => 0904 ff011e 28 => no match
            "#
        ),
    );
    // An imported type reads in its own stream too, and is the first there.
    let first = "{meta: {id: t, imports: [other]}, seq: [{id: a, type: u1}, {id: part, type: other, size: 2}]}";
    let other = "{meta: {id: other}, seq: [{id: b, type: u1}], instances: {far: {pos: 1, type: u1}, up: {pos: _root.b, type: u1}}}";
    let both = made(&libraries(&[first, other], &[&[1], &[]])).unwrap();
    assert_eq!(
        spans(&both.plan, &[9, 1, 7]),
        "3: t/a 0..1, t/part 1..3, other/b 1..2, other/far 2..3, other/up 2..3"
    );
}

#[test]
fn an_instance_is_read_as_any_field_is() {
    // Its condition is what says whether it is read; what it must be is
    // checked.
    let source = described(
        "
seq: [{id: n, type: u1}]
instances:
  absent: {pos: 200, type: u1, if: n == 1}
  some: {pos: 1, type: u1, repeat: expr, repeat-expr: n}
  until: {pos: 1, type: pair, repeat: until, repeat-until: _.b == 0 or _index == 4}
  all: {pos: 3, type: u2, repeat: eos}
  high: {pos: 1, type: b4}
  low: {pos: 1, type: b3le}
  kind: {pos: n, type: {switch-on: n, cases: {2: pair, _: u1}}}
  checked: {pos: 0, type: u1, valid: {expr: _ < 4 and _ == n}}
  word: {pos: 1, type: strz}
types: {pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}}
",
    );
    let until = r#""until":[{"a":33,"b":67},{"a":101,"b":0}],"all":[101,1],"high":2,"low":1"#;
    reads(
        &source,
        &format!(
            r#"
            02 2143 6500 0100 => {{"n":2,"some":[33,67],{until},"kind":{{"a":67,"b":101}},"checked":2,"word":"!Ce"}}
            01 2143 6500 0100 => {{"n":1,"some":[33],{until},"kind":33,"checked":1,"word":"!Ce"}}; absent (t/absent): its position is not in its stream
            04 2143 6500 0100 => {{"n":4,"some":[33,67,101,0],{until},"kind":0,"word":"!Ce"}}; checked (t/checked): the bytes at its position do not match
            "#
        ),
    );
    // A division by zero in a position is an error in Kaitai, but for one
    // that a condition leaves out.
    reads(
        &described(
            "seq: [{id: a, type: s1}, {id: x, size: far}]\ninstances: {far: {pos: 6 / (a - 2), type: u1$}}\n",
        ),
        r#"
        , if: a > 2 => 02 => no match
        => 01 => no match
        => 0801 => {"a":8,"x":"01","far":1}
        # Or that nothing does.
        , valid: {min: 0} => 0801 => {"a":8,"x":"01","far":1}
        => 0200 => no match
        "#,
    );
}

#[test]
fn an_instance_is_refused_where_it_cannot_be_named() {
    refuses(
        &described(
            "
seq: [{id: n, type: u1}, {id: x, $}, {id: later, type: u1}]
instances:
  many: {pos: 0, type: pair, repeat: expr, repeat-expr: 1}
  raw: {pos: 0, size: 1}
  after: {pos: later, type: u1}
  itself: {pos: itself, type: u1}
  checks: {pos: 0, type: u1, valid: {expr: _ == x}}
  loop_a: {pos: loop_b, type: u1}
  loop_b: {value: loop_a + 1}
  valid: {pos: 0, type: u1, valid: 1}
  either: {pos: 0, type: {switch-on: n, cases: {1: pair, 2: u1}}}
  pair: {pos: 0, type: pair}
types: {pair: {seq: [{id: p, type: u1}]}}
",
        ),
        "
        size: many => t/x: expr/an array as a value
        size: many.p => t/x: expr/array: p
        size: raw => t/x: expr/bytes as a value
        size: raw.to_i => t/x: expr/bytes: to_i
        size: pair => t/x: expr/a structure as a value
        size: either.p => t/x: expr/field of a choice of types
        size: valid.foo => t/x: expr/method: foo
        size: 'valid == \"a\" ? 1 : 0' => t/x: expr/a number compared with a string
        size: 'many == \"a\" ? 1 : 0' => t/x: expr/an array compared with a string
        size: after => t/after: expr/field that is not read yet
        size: itself => t/itself: instance/defined by itself
        size: loop_b => t/loop_a: instance/defined by itself
        # The field being read is not read yet for an instance it needs,
        # whatever that instance checks of itself.
        type: u1, if: checks == 1 => t/checks: expr/field that is not read yet
        type: u1, valid: {expr: _ == valid} => lowered
        ",
    );
    // One that its own keys ask for is defined by itself, whoever asks.
    unreads(
        &described("seq: [{id: lead, type: u1}]\ninstances: {$}\n"),
        "
        a: {pos: a, type: u1} => t/a <- t/a: instance/defined by itself
        b: {pos: c, type: u1}, c: {value: b + 1} => t/b <- t/b: instance/defined by itself
        d: {pos: 0, size: e}, e: {pos: 0, type: u1, if: 'd == [9]'} => t/d <- t/d: instance/defined by itself; t/e: instance/defined by itself, t/e <- t/d: instance/defined by itself; t/e: instance/defined by itself
        f: {value: g}, g: {value: f}, h: {pos: f, type: u1} => t/h <- t/h: instance/defined by itself
        ",
    );
    let asked = described(
        "seq: [{id: kid, type: kid}]\ninstances: {a: {pos: a, type: u1}}\ntypes: {kid: {seq: [{id: v, size: _parent.a}]}}\n",
    );
    assert_eq!(refused(&asked), ["t/a: instance/defined by itself"]);
}

#[test]
fn an_instance_asked_for_by_what_is_read_in_it_is_read_once_it_is_whole() {
    // `name` is an instance of the header, which is read by `hdr`: the
    // stream it names is at a position that the header says. Kaitai reads
    // `name` when it is asked for, once the header is whole; the header is
    // handed what `name` needs once it is read to its end. The same through a
    // computed instance that stands for the header.
    let source = "
seq: [{id: lead, type: u1}]
instances: {hdr: {pos: 1, type: hdr}, names: {pos: FROM.at, size: 2, type: raw}, it: {value: hdr}}
types:
  raw: {seq: [{id: data, size-eos: true}]}
  hdr: {seq: [{id: at, type: u1}$], instances: {name: {io: _parent.names._io, pos: 0, size: 1}}}
";
    let source = |from: &str| described(&source.replace("FROM", from));
    for from in ["hdr", "it"] {
        reads(
            &source(from).replace('$', ""),
            r#"09020c0d => {"lead":9,"hdr":{"at":2,"name":"0c"},"names":{"data":"0c0d"}}"#,
        );
    }
    // When the sequence of the header asks for `name`, Kaitai cannot read it
    // either: the header is not read at all.
    let inside = "t/names: instance/asked for by what is read in it";
    let eager = source("hdr").replace('$', ", {id: x, size: 'name == [1] ? 1 : 0'}");
    assert_eq!(
        unread(&lowered(&eager)),
        [format!("t/hdr <- {inside}"), format!("t/names <- {inside}")]
    );
    // One that stands for the header is asked for first, and then again by
    // what the header reads.
    reads(
        &described(
            "
seq: [{id: lead, type: u1}, {id: x, size: it.at}]
instances: {hdr: {pos: 1, type: hdr}, it: {value: hdr}}
types: {hdr: {seq: [{id: at, type: u1}], instances: {name: {pos: _parent.it.at, type: u1}}}}
",
        ),
        r#"09020c0d => {"lead":9,"x":"020c","hdr":{"at":2,"name":12}}"#,
    );
    // `map` is an instance of the first type: inside what it reads,
    // `_root.map.names` is the `names` of the map being read.
    let map = described(
        "
seq: [{id: lead, type: u1}]
instances: {map: {pos: 1, type: map}$}
types:
  raw: {seq: [{id: data, size-eos: true}]}
  map: {seq: [{id: n, type: u1}, {id: list, type: list}], instances: {names: {pos: 5, size: 3, type: raw}}}
  list:
    seq: [{id: at, type: u1}]
    instances: {name: {io: _root.map.names._io, pos: at, size: _root.map.n}, again: {io: _parent.names._io, pos: 0, size: _parent.n}}
",
    );
    reads(
        &map.replace('$', ""),
        r#"0902010c0d0e0f10 => {"lead":9,"map":{"n":2,"list":{"at":1,"name":"0f10","again":"0e0f"},"names":{"data":"0e0f10"}}}"#,
    );
    // Two instances read the type: what the first type gives is asked for
    // once both are read.
    reads(
        &map.replace('$', ", other: {pos: 1, type: map}"),
        r#"0902010c0d0e0f10 => {"lead":9,"map":{"n":2,"list":{"at":1,"name":"0f10","again":"0e0f"},"names":{"data":"0e0f10"}},"other":{"n":2,"list":{"at":1,"name":"0f10","again":"0e0f"},"names":{"data":"0e0f10"}}}"#,
    );
}

#[test]
fn a_size_that_the_description_says_makes_nothing_wait() {
    // What `at` names of the instance that is placed by it is a number.
    let source = described(
        "
seq: [{id: lead, type: u1}]
instances: {foot: {pos: at, type: foot}, at: {value: _io.size - $ - 3}}
types:
  foot: {seq: [{id: op, type: u1}, {id: list, type: list}]}
  list: {seq: [{id: h, type: u1}], instances: {name: {pos: _root.at - 1, type: u1}}}
",
    );
    let [named, written] = ["foot.op._sizeof", "1"].map(|size| {
        let plan = lowered(&source.replace('$', size)).plan;
        format!("{plan:?}")
    });
    assert_eq!(named, written);
}

#[test]
fn an_instance_that_reads_itself_is_read_once_and_a_list_to_its_end() {
    // The same type at the same place, with no end: it is the structure that
    // is being read, and is not one that is left out.
    reads(
        &described("seq: [{id: a, type: u1}]\ninstances: {again: {pos: 0, type: t}}\n"),
        r#"0102 => {"a":1,"again":{"path":""}}"#,
    );
    // A list that ends is read, each node in the one before. One that leaves
    // the file stops there, and is told.
    let list = described(
        "seq: [{id: next, type: u1}]\ninstances: {then: {pos: next, type: t, if: next != 0}}\n",
    );
    reads(
        &list,
        r#"
        020001 => {"next":2,"then":{"next":1,"then":{"next":0}}}
        020009 => {"next":2,"then":{"next":9}}; then/then (t/then): its position is not in its stream
        "#,
    );
    // A long one: each node is no deeper than seven operations.
    let long: Vec<u8> = (1..=140).chain([0]).collect();
    let found = found(&lowered(&list), &long);
    assert!(
        found.ends_with(&format!(r#""next":0{}"#, "}".repeat(141))),
        "{found}"
    );
}

#[test]
fn what_is_too_much_is_left_out_or_refused_and_does_not_crash() {
    // Instances each read where the next one says, deeper than an expression
    // may be.
    let chain = |length: usize| {
        let all = numbered(0..length, "", "i#: {pos: i#+, type: u1}, ");
        described(&format!(
            "seq: [{{id: x, size: i0}}]\ninstances: {{{all}i{length}: {{pos: 0, type: u1}}}}\n"
        ))
    };
    assert!(spans(&lowered(&chain(12)).plan, &[0]).starts_with("0: t/i12 0..1, t/i11 0..1, "));
    for length in [100, 1000] {
        let refused = refused(&chain(length));
        assert!(
            refused
                .iter()
                .any(|one| one.ends_with("expr/nested more than 64 deep")),
            "{refused:?}"
        );
    }
    // More numbers than a rule keeps, of which one is taken by the start of
    // the stream: the instance that would need one more is left out, or
    // stands in the way when it is needed. The refusal is that of the rule,
    // written with the instances read so far.
    let kept = |last: &str, instances: std::ops::Range<usize>| {
        let fields = numbered(0..MAX_KEPT, "", "  - {id: f#, type: u1}\n");
        let instances = numbered(instances, "", "  i#: {pos: f#, type: u1}\n");
        described(&format!("seq:\n{fields}{last}instances:\n{instances}"))
    };
    let most = lowered(&kept("", 0..MAX_KEPT));
    assert_eq!(
        (unread(&most), most.plan.rules[1].slots),
        (
            vec!["t/i31 <- t: type/more than 32 values kept".into()],
            MAX_KEPT
        )
    );
    assert_eq!(unread(&lowered(&kept("", MAX_KEPT - 1..MAX_KEPT))), [""; 0]);
    // Every field, added four by four so that the sum itself is not deep.
    let mut sum: Vec<String> = (0..MAX_KEPT).map(|at| format!("f{at}")).collect();
    while sum.len() > 1 {
        sum = sum
            .chunks(4)
            .map(|part| format!("({})", part.join(" + ")))
            .collect();
    }
    let last = format!("  - {{id: x, size: '{} + i0'}}\n", sum[0]);
    assert_eq!(
        refused(&kept(&last, 0..MAX_KEPT)),
        ["t: type/more than 32 values kept"]
    );
    // Many that cannot be read are each tried once, and each keeps its own
    // refusal, in the order of their names: `i10` comes before `i2`.
    let one = |at: usize| {
        format!(
            "  i{at}: {{pos: 0, size: 1{}}}\n",
            if at.is_multiple_of(3) {
                ""
            } else {
                ", process: 'mine([])'"
            }
        )
    };
    let found = lowered(&described(&format!(
        "instances:\n{}",
        (0..100).map(one).collect::<String>()
    )));
    let mut expected: Vec<String> = (0..100)
        .filter(|at: &usize| !at.is_multiple_of(3))
        .map(|at| format!("t/i{at}"))
        .collect();
    expected.sort();
    assert_eq!(found.unread, expected);
    let why = |name: &String| format!("{name} <- {name}: process/argument that is an empty list");
    assert_eq!(unread(&found), expected.iter().map(why).collect::<Vec<_>>());
    // Each of the others, and the two fields that say it was left out.
    assert_eq!(found.plan.fields.len(), 3 * 34);
}
