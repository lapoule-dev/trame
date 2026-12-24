//! Floats lowered: what is asked of a float that is read, written out,
//! handed, or in an array, and where it stands for no integer. What an
//! expression of floats and integers is worth is drawn in `numbers`.

use trame_testing::lowering::{held, lowered, numbered, reads, refused, refuses, shown, unreads};

/// Holds how many bytes the field `x` takes.
#[track_caller]
fn counts(source: &str, lines: &str) {
    held(source, lines, shown);
}

#[test]
fn a_float_written_out_or_read_is_the_one_that_kaitai_says() {
    let sized = "meta: {id: t, endian: le}\nseq: [{id: n, type: s1}, {id: real, type: f8}, {id: x, size: '$'}]\ninstances: {written: {value: 13.9}, half: {value: 0.5}}\n";
    counts(
        sized,
        r#"
        # The numbers of Kaitai's own suite, cut toward zero, below it too.
        (1.234).to_i => 00 f8:0 => 1
        (0.999).to_i => 00 f8:0 => 0
        written.to_i => 00 f8:0 => 13
        (-2.7).to_i + 5 => 00 f8:0 => 3
        (0.0 - 2.7).to_i + 5 => 00 f8:0 => 3
        (-0.5).to_i + 5 => 00 f8:0 => 5
        # What it expects of its own file.
        real + 0.05 == 0.3 ? 1 : 2 => 00 f8:0.25 => 1
        real + 1 == 1.5 ? 1 : 2 => 00 f8:0.5 => 1
        (true ? -0.0 : -2.72) == -0.0 ? 1 : 2 => 00 f8:0 => 1
        (false ? -0.0 : -2.72) == -2.72 ? 1 : 2 => 00 f8:0 => 1
        # The sum of a tenth and two tenths is above three tenths.
        real + 0.2 == 0.3 ? 1 : 2 => 00 f8:0.1 => 2
        real + 0.2 == 0.30000000000000004 ? 1 : 2 => 00 f8:0.1 => 1
        # Two integers stay integers: 7 / 2 is 3, and only then a float.
        (7 / 2 + real).to_i => 00 f8:0.5 => 3
        (7 / 2.0 + real).to_i => 00 f8:0.5 => 4
        (n * half).to_i => 07 f8:0 => 3
        # The negative of zero is the negative zero, which no subtraction from
        # zero gives.
        1 / -real < -1.0e308 ? 1 : 2 => 00 f8:0 => 1
        1 / (0 - real) < -1.0e308 ? 1 : 2 => 00 f8:0 => 2
        1 / -0.0 < -1.0e308 ? 1 : 2 => 00 f8:0 => 1
        # The greatest float below 2^63, and the next one, that no integer
        # holds: no match. Written out, it is known when the plan is written.
        real.to_i == 9223372036854774784 ? 1 : 2 => 00 f8:9223372036854774784 => 1
        real.to_i == -9223372036854775807 - 1 ? 1 : 2 => 00 f8:-9223372036854775808 => 1
        real.to_i > 100 ? 1 : 2 => 00 f8:9223372036854775808 => no match
        => 00 f8:-9223372036854777856 => no match
        => 00 f8:NaN => no match
        => 00 f8:-inf => no match
        (1.0e300).to_i => 00 f8:0 => no match
        (0.0 / 0).to_i => 00 f8:0 => no match
        # A condition is a number too.
        (real < 0.75).to_i + 2 => 00 f8:0.5 => 3
        "#,
    );
    // Whatever its size and its order.
    reads(
        "meta: {id: t}\nseq: [{id: real, type: $}, {id: x, size: real.to_i}]\n",
        r#"
        f8le => f8:2.75 0102 => {"real":2.75,"x":"0102"}
        => f8:2.75 01 => no match
        f8be => f8be:2.75 0102 => {"real":2.75,"x":"0102"}
        f4le => f4:2.75 0102 => {"real":2.75,"x":"0102"}
        => f4:2.75 01 => no match
        f4be => f4be:2.75 0102 => {"real":2.75,"x":"0102"}
        "#,
    );
    // A tenth of four bytes is not the tenth of eight, but the float of eight
    // bytes that has its value. The smallest one is one that eight hold.
    counts(
        "meta: {id: t, endian: le}\nseq: [{id: real, type: f4}, {id: x, size: '$'}]\n",
        "
        real == 0.1 ? 1 : 2 => f4:0.1 => 2
        real == 0.100000001490116119384765625 ? 1 : 2 => f4:0.1 => 1
        (real * 1000000000).to_i - 100000000 => f4:0.1 => 1
        real * 2 > 6.0e38 ? 1 : 2 => f4:3.4028235e38 => 1
        real > 0 and real < 1.5e-45 ? 1 : 2 => f4:1e-45 => 1
        real > 1.0e308 ? 1 : 2 => f4:inf => 1
        1 / real < 0 ? 1 : 2 => f4:-0 => 1
        real != real ? 1 : 2 => f4:NaN => 1
        real == 1.2345 ? 1 : 2 => f4:1.2345 => 2
        real == 1.2345000505447388 ? 1 : 2 => f4:1.2345 => 1
        (real * 10000).to_i - 12340 => f4:1.2345 => 5
        ",
    );
    // An integer of 64 bits is the nearest float: 2^53 + 1 is 2^53, and so
    // equal to it, and to itself less one.
    counts(
        "meta: {id: t, endian: le}\nseq: [{id: wide, type: s8}, {id: x, size: '$'}]\n",
        "
        wide == 9007199254740992.0 ? 1 : 2 => s8:9007199254740991 => 2
        => s8:9007199254740993 => 1
        wide + 0.0 == wide - 1 ? 1 : 2 => s8:9007199254740993 => 1
        => s8:9007199254740992 => 2
        wide == 9223372036854775808.0 ? 1 : 2 => s8:9223372036854775807 => 1
        ",
    );
}

#[test]
fn a_float_is_cut_only_where_kaitai_looks_for_it() {
    // A field and a computed instance that their condition leaves out.
    counts(
        "{meta: {id: t, endian: le}, seq: [{id: n, type: u1}, {id: real, type: f8}, {id: x, $\n",
        "
        size: real.to_i, if: n == 1}, {id: x, size: n + 1}]} => 00 f8:1e300 => 1
        => 01 f8:1e300 => no match
        => 01 f8:2.5 => 2,2
        size: 'n == 1 ? whole : 1'}], instances: {whole: {value: real.to_i, if: n == 1}}} => 00 f8:1e300 => 1
        => 01 f8:1e300 => no match
        => 01 f8:2.5 => 2
        # The value is a float, and is the one float that is let through: the
        # condition, which is looked at because the value divides, is not let
        # through after it.
        size: whole.to_i}], instances: {whole: {value: (7 / n) * real, if: n == 1}}} => 01 f8:2 => 14
        size: whole.to_i}], instances: {whole: {value: (7 / n) * real, if: real > 1}}} => 01 f8:2 => 14
        size: whole.to_i}], instances: {whole: {value: (7 / n) * real, if: real}}} => 01 f8:2 => refused: t/x: expr/a float where an integer is wanted
        ",
    );
}

#[test]
fn a_float_is_handed_to_a_structure_and_given_back() {
    counts(
        "{meta: {id: t, endian: le}, seq: [{id: n, type: u1}, {id: real, type: f8}, {id: sub, type: $\n",
        r#"
        # One that is worked out, one written out, an integer for a float. A
        # float handed for one of four bytes is not rounded.
        'sub(real * 3)'}], types: {sub: {params: [{id: p, type: f8}], seq: [{id: x, size: p.to_i}]}}} => 00 f8:2.5 => 7
        'sub(2.9)'}], types: {sub: {params: [{id: p, type: f8}], seq: [{id: x, size: p.to_i}]}}} => 00 f8:0 => 2
        'sub(n)'}], types: {sub: {params: [{id: p, type: f8}], seq: [{id: x, size: (p / 2 * 2).to_i}]}}} => 07 f8:0 => 7
        'sub(n + 1)'}], types: {sub: {params: [{id: p, type: f4}], seq: [{id: x, size: 'p / 3 > 2.5 ? 1 : 2'}]}}} => 07 f8:0 => 1
        'sub(real)'}], types: {sub: {params: [{id: p, type: f4}], seq: [{id: x, size: 'p == 0.1 ? 1 : 2'}]}}} => 00 f8:0.1 => 1
        # Handed on to a third.
        'mid(real)'}], types: {mid: {params: [{id: p, type: f8}], seq: [{id: leaf, type: 'leaf(p + 0.5, p)'}]},
            leaf: {params: [{id: q, type: f8}, {id: r, type: f8}], seq: [{id: x, size: (q + r).to_i}]}}} => 00 f8:2.25 => 5
        # Given back: a field, what is worked out from it, and an integer or a
        # condition that is.
        sub}, {id: x, size: '(sub.real + sub.twice).to_i'}], types: {sub: {seq: [{id: real, type: f4}], instances: {twice: {value: real * 2}}}}} => 00 f8:0 f4:2.5 => 7
        sub}, {id: x, size: 'sub.above ? sub.whole + 1 : 9'}], types: {sub: {seq: [{id: real, type: f4}], instances: {whole: {value: real.to_i}, above: {value: real > 2.25}}}}}
          => 00 f8:0 f4:2.5 => 3
        => 00 f8:0 f4:2 => 9
        # Asked of the structure above, of the one above it, and of the first.
        sub}], instances: {twice: {value: real * 2}}, types: {sub: {seq: [{id: more, type: f8}, {id: leaf, type: leaf}]}, leaf: {seq: [{id: x, size: (_parent.more + _parent._parent.real + _root.twice).to_i}]}}}
          => 00 f8:2.5 f8:3.75 => 11
        "#,
    );
    // A float is no integer, and is not handed for one.
    refuses(
        "meta: {id: t}\nseq: [{id: real, type: f8le}, {id: sub, type: sub(real)}]\ntypes: {sub: {params: [{id: p, type: $}], seq: [{id: x, size: p}]}}\n",
        "
        u1 => t/sub: expr/a float where an integer is wanted
        s8 => t/sub: expr/a float where an integer is wanted
        b3 => t/sub: expr/a float where an integer is wanted
        bool => t/sub: expr/a float where an integer is wanted
        f8 => t::sub/x: expr/a float where an integer is wanted
        ",
    );
}

#[test]
fn a_value_handed_under_two_names_is_a_float_under_both_or_is_refused() {
    // A structure that holds a float and one that holds an integer under the
    // same name, and a third that is handed one of them whole.
    let handed = "
meta: {id: t, endian: le}
seq: [{id: sub, type: real}, {id: other, type: whole}, {id: taker, type: taker(ARG)}]
types:
  real: {seq: [{id: v, type: f8}]}
  whole: {seq: [{id: v, type: u8}]}
  taker: {params: [{id: p, type: TYPE}], seq: [$]}
";
    let of = |arg: &str, ty: &str, lines: &str| {
        let lines = lines.replace("=> _", "=> f8:2 u8:3").replace(
            "WANTED",
            "refused: t/taker: expr/a float where an integer is wanted",
        );
        counts(&handed.replace("ARG", arg).replace("TYPE", ty), &lines);
    };
    // The float of the structure above, by the name the structure has there
    // and by the parameter: it is worked out once, and is a float for both,
    // whichever asks first.
    of(
        "sub",
        "real",
        "
        {id: x, size: _parent.sub.v.to_i}, {id: x, size: (p.v * 2).to_i} => _ => 2,4
        {id: x, size: (p.v * 2).to_i}, {id: x, size: _parent.sub.v.to_i} => _ => 4,2
        ",
    );
    // Of a structure whose type is not said, nothing is known to be a float:
    // its whole part is asked for as one number, which is an integer. The
    // float itself is taken for an integer there. It is not handed for one,
    // even when it was worked out as a float for another name.
    of(
        "sub",
        "struct",
        "
        {id: x, size: _parent.sub.v.to_i}, {id: x, size: p.v.to_i} => _ => 2,2
        {id: x, size: _parent.sub.v.to_i}, {id: x, size: p.v} => _ => WANTED
        {id: x, size: p.v}, {id: x, size: _parent.sub.v.to_i} => _ => WANTED
        {id: x, size: _parent.sub.v.to_i}, {id: x, size: 'p.v > 1 ? 1 : 2'} => _ => WANTED
        {id: x, size: 'p.v > 1 ? 1 : 2'}, {id: x, size: _parent.sub.v.to_i} => _ => WANTED
        ",
    );
    // Nor is an integer handed for a float: the structure that is handed is
    // not of the type that the parameter says.
    let line = "=> _ => refused: t/taker: expr/an integer handed where a float is taken";
    of(
        "other",
        "real",
        &format!(
            "{{id: x, size: p.v.to_i}} {line}\n{{id: x, size: _parent.other.v}}, {{id: x, size: p.v.to_i}} {line}"
        ),
    );
    of(
        "other",
        "whole",
        "{id: x, size: _parent.other.v}, {id: x, size: p.v - 1} => _ => 3,2",
    );
}

#[test]
fn a_float_that_may_be_something_else_is_not_known_to_be_one() {
    // The leaf is read by the first type, where `real` is a float, and by
    // another, where it is an integer. Its whole part is asked for as one
    // number: each structure above works it out from what it has. The float
    // itself is taken for an integer, and not handed for one.
    counts(
        "
meta: {id: t, endian: le}
seq: [{id: real, type: f8}, {id: mid, type: mid}, {id: leaf, type: leaf}]
types:
  mid: {seq: [{id: real, type: u1}, {id: leaf, type: leaf}]}
  leaf: {seq: [{id: x, size: '$'}]}
",
        "
        _parent.real.to_i => f8:2.5 03 => 3,2
        _parent.real => f8:2.5 03 => refused: t/leaf: expr/a float where an integer is wanted
        _parent.real + 1 => f8:2.5 03 => refused: t/leaf: expr/a float where an integer is wanted
        _parent.real > 1 ? 1 : 0 => f8:2.5 03 => refused: t/leaf: expr/a float where an integer is wanted
        ",
    );
    // Of a structure chosen among several, it is one once the type is said,
    // and is not there when it is another. While the type is not said, it is
    // no value at all.
    counts(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: either, type: {switch-on: n, cases: {0: wide, 1: small}}}, {id: leaf, type: leaf}]
types:
  wide: {seq: [{id: v, type: f8}]}
  small: {seq: [{id: v, type: u1}]}
  leaf: {seq: [{id: x, size: '$'}]}
",
        "
        _parent.either.as<wide>.v.to_i => 00 f8:2.5 => 2
        => 0107 => no match
        (_root.either.as<wide>.v * 2).to_i => 00 f8:2.5 => 5
        _parent.either.as<wide>.v > 2.25 ? 1 : 2 => 00 f8:2.5 => 1
        => 0107 => no match
        _parent.either.as<small>.v => 0107 => 7
        _parent.either.as<wide>.v => 0107 => refused: t::leaf/x: expr/a float where an integer is wanted
        _parent.either.v.to_i => 0107 => refused: t/leaf: expr/field of a choice of types
        ",
    );
}

#[test]
fn a_float_is_asked_for_once_everything_is_read() {
    // An instance that nothing names is read once everything is: what it
    // asks of the structure above may be a float that comes later. A float is
    // no size there either.
    let after = "meta: {id: t, endian: le}\nseq: [{id: sub, type: sub}, {id: real, type: f8}]\ntypes: {sub: {instances: {tail: {pos: 0, size: '$'}}}}\n";
    reads(
        after,
        r#"
        _parent.real.to_i => f8:2.5 => {"sub":{"tail":"0000"},"real":2.5}
        (_parent.real * 2).to_i => f8:2.5 => {"sub":{"tail":"0000000000"},"real":2.5}
        _parent.real > 2 ? 3 : 4 => f8:2.5 => {"sub":{"tail":"000000"},"real":2.5}
        "#,
    );
    unreads(
        after,
        "_parent.real => t::sub/tail <- t::sub/tail: expr/a float where an integer is wanted",
    );
    // An element asks of the array it is in: where its sequence is read, the
    // float of the element before it, and in an instance, the float of the
    // last one once the array is read. It is the same name.
    reads(
        "
meta: {id: t, endian: le}
seq: [{id: subs, type: sub, repeat: expr, repeat-expr: 2}]
types: {sub: {seq: [{id: real, type: f8}, {id: pad, size: $}}}
",
        r#"
        0}], instances: {tail: {pos: 0, size: (_parent.subs.last.real + real).to_i}
          => f8:2 f8:3.5 => {"subs":[{"real":2,"pad":"","tail":"0000000000"},{"real":3.5,"pad":"","tail":"00000000000000"}]}
        '_parent.subs.size > 0 ? _parent.subs.last.real.to_i : 0'}], instances: {tail: {pos: 0, size: _parent.subs.last.real.to_i}
          => f8:2 f8:3.5 bbbb => {"subs":[{"real":2,"pad":"","tail":"000000"},{"real":3.5,"pad":"bbbb","tail":"000000"}]}
        "#,
    );
}

#[test]
fn an_element_of_an_array_of_floats_is_a_float() {
    for ty in ["f8", "f4"] {
        let source = format!(
            "meta: {{id: t, endian: le}}\nseq: [{{id: n, type: u1}}, {{id: reals, type: {ty}, repeat: expr, repeat-expr: 3}}, {{id: x, size: '$'}}]\n"
        );
        let lines = "
        reals[2].to_i => 00 _ => 4
        reals.first.to_i => 00 _ => 1
        reals.last.to_i => 00 _ => 4
        # At a place that is worked out.
        reals[n].to_i => 01 _ => 2
        => 03 _ => no match
        # In any operation of floats.
        (reals[0] + reals[2] * n).to_i => 02 _ => 11
        reals[1] == 2.5 ? 1 : 2 => 00 _ => 1
        reals.last > reals[n] ? 1 : 2 => 01 _ => 1
        => 02 _ => 2
        # It is no integer, nor is it written as text from one.
        reals[0] => 00 _ => refused: t/x: expr/a float where an integer is wanted
        reals.last => 00 _ => refused: t/x: expr/a float where an integer is wanted
        reals[0].to_s.length => 00 _ => refused: t/x: expr/element that is a float
        reals.last.to_s.length => 00 _ => refused: t/x: expr/element that is a float
        reals => 00 _ => refused: t/x: expr/an array as a value
        ";
        counts(
            &source,
            &lines.replace(" _ ", &format!(" {ty}:1.5 {ty}:2.5 {ty}:4.75 ")),
        );
        // Until one says so.
        let until = format!(
            "meta: {{id: t, endian: le}}\nseq: [{{id: reals, type: {ty}, repeat: until, repeat-until: $}}, {{id: last, type: u1}}]\n"
        );
        let lines = r#"
        _ > 1.0 => f8:0.5 f8:1 f8:1.5 07 => {"reals":[0.5,1,1.5],"last":7}
        => f8:0.5 f8:1 07 => no match
        _ >= 1.0 => f8:0.5 f8:1 07 => {"reals":[0.5,1],"last":7}
        _.to_i == 2 => f8:0.5 f8:2.75 07 => {"reals":[0.5,2.75],"last":7}
        _ * 2 == _index => f8:9 f8:9 f8:1 07 => {"reals":[9,9,1],"last":7}
        "#;
        reads(&until, &lines.replace("f8:", &format!("{ty}:")));
        refuses(
            &until,
            "_ => t/reals: expr/a float where an integer is wanted",
        );
    }
    // A field without a name keeps its float as well.
    reads(
        "meta: {id: t, endian: le}\nseq: [{type: f8, repeat: until, repeat-until: _ > 1.0}]\n",
        r#"
        f8:0.5 f8:1 f8:1.5 => {"_unnamed0":[0.5,1,1.5]}
        f8:0.5 f8:1 => no match
        "#,
    );
    // An element that is a structure.
    counts(
        "meta: {id: t, endian: le}\nseq: [{id: n, type: u1}, {id: subs, type: sub, repeat: expr, repeat-expr: 2}, {id: x, size: '$'}]\ntypes: {sub: {seq: [{id: real, type: f4}], instances: {twice: {value: real * 2}}}}\n",
        "
        subs[0].real.to_i => 01 f4:1.5 f4:2.5 => 1
        subs[n].real.to_i => 01 f4:1.5 f4:2.5 => 2
        subs.last.real.to_i => 01 f4:1.5 f4:2.5 => 2
        (subs.first.real + subs[1].twice).to_i => 01 f4:1.5 f4:2.5 => 6
        subs[0].real => 01 f4:1.5 f4:2.5 => refused: t/x: expr/a float where an integer is wanted
        ",
    );
}

#[test]
fn what_a_float_must_be_may_be_an_expression() {
    counts(
        "meta: {id: t, endian: le}\nseq: [{id: real, type: $}, {id: x, size: real.to_i}]\n",
        "
        f8, valid: {expr: _ > 0.5 and _ < 2.5} => f8:0.75 => 0
        => f8:2.25 => 2
        => f8:0.5 => no match
        => f8:2.5 => no match
        => f8:NaN => no match
        f8, valid: {expr: _.to_i == 3} => f8:3.5 => 3
        => f8:4 => no match
        f4, valid: {expr: _ * 10 > 1} => f4:0.1 => 0
        => f4:0.0999 => no match
        # What is said with numbers written out still holds for a float that
        # an expression names: of four bytes, it is compared as it was read.
        f4, valid: {min: 0.1, max: 2.5} => f4:0.1 => 0
        => f4:2.5 => 2
        => f4:0.09999999 => no match
        => f4:2.5000002 => no match
        f4, valid: {any-of: [0.5, 1.5]} => f4:0.5 => 0
        => f4:1.5 => 1
        => f4:1.25 => no match
        # A tenth of eight bytes is no float of four: none is equal to it.
        f4, valid: {eq: 0.1} => f4:0.1 => no match
        f8, valid: {eq: 2.5} => f8:2.5 => 2
        => f8:2.25 => no match
        ",
    );
    // Each element of an array is checked as it is read.
    reads(
        "meta: {id: t, endian: le}\nseq: [{id: reals, type: f4, repeat: expr, repeat-expr: 2, valid: {expr: _ > 0.5}}]\n",
        r#"
        f4:0.75 f4:0.85 => {"reals":[0.75,0.85]}
        f4:0.75 f4:0.25 => no match
        f4:0.25 f4:0.75 => no match
        "#,
    );
}

#[test]
fn a_float_is_looked_for_wherever_a_description_may_have_one() {
    // The only float is a parameter, an instance read at a position, one
    // written out, in an instance or where a field is sized.
    counts(
        "{meta: {id: t, endian: le}, seq: [{id: n, type: u1}, $}\n",
        "
        {id: sub, type: sub(n)}], types: {sub: {params: [{id: p, type: f8}], seq: [{id: x, size: (p / 2 * 2).to_i}]}} => 07 => 7
        {id: x, size: (real * 2).to_i}], instances: {real: {pos: 1, type: f8}} => 07 f8:2.5 => 5
        {id: x, size: (n * half).to_i}], instances: {half: {value: 0.5}} => 07 => 3
        {id: x, size: (n * 1.5).to_i}] => 07 => 10
        {id: x, size: 'n > 6.5 ? 2 : 3'}] => 07 => 2
        # Where an instance is.
        {id: x, size: far}], instances: {real: {pos: 1, type: f8}, far: {pos: real.to_i, type: u1}} => 07 f8:0 => 7
        ",
    );
}

#[test]
fn a_float_is_refused_by_name_where_an_integer_is_wanted() {
    let wanted = "t/x: expr/a float where an integer is wanted";
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: s1}, {id: real, type: f8}, {id: ns, type: u1, repeat: expr, repeat-expr: 2}, {id: subs, type: sub, repeat: expr, repeat-expr: 2}, {id: x, $}]
types: {sub: {seq: [{id: more, type: f8}]}}
";
    for size in [
        "real",
        "1.5",
        "real + 1",
        "n + 0.5",
        "n * real",
        "-real",
        "n == 1 ? real : 2",
        "n == 1 ? 2 : 1.5",
        "real.to_i + 1.5",
        "real ? 1 : 0",
        "n == 1 ? (real ? 1 : 0) : 2",
        "ns[real]",
        "ns[real * 0]",
        "subs[real].more.to_i",
        "real.as<f4>",
        "n.as<f8>",
        "[1.5, 2.5][n]",
    ] {
        assert_eq!(
            refused(&source.replace('$', &format!("size: '{size}'"))),
            [wanted],
            "{size}"
        );
    }
    for keys in [
        "size: 1, if: real",
        "type: u1, repeat: expr, repeat-expr: real * 2",
        "type: u1, repeat: until, repeat-until: real",
        "type: u1, valid: {expr: real}",
    ] {
        assert_eq!(refused(&source.replace('$', keys)), [wanted], "{keys}");
    }
    // Where an instance is, the instance is left unread, and a field that
    // names it is refused. One that is made of itself is no float either.
    let placed = "meta: {id: t, endian: le}\nseq: [{id: real, type: f8}, {id: x, size: SIZE}]\ninstances: {tail: {$}, b: {value: a * 2}}\n";
    let lines = "pos: real, type: u1 => LEFT\npos: real * 1, type: u1 => LEFT\npos: -real, type: u1 => LEFT";
    unreads(
        &placed.replace("SIZE", "0"),
        &lines.replace(
            "LEFT",
            "t/tail <- t/tail: expr/a float where an integer is wanted",
        ),
    );
    refuses(
        &placed.replace("SIZE", "tail"),
        &lines.replace("LEFT", "t/tail: expr/a float where an integer is wanted"),
    );
    refuses(
        &placed.replace("SIZE", "a.to_i"),
        "value: 1}, a: {value: b + 0.5 => t/x: expr/a float where an integer is wanted",
    );
    // What is not done with a float.
    refuses(
        "meta: {id: t, endian: le}\nseq: [{id: n, type: s1}, {id: real, type: f8}, {id: x, size: '$'}]\n",
        "
        real & 1 => t/x: expr/bits or logic on a float
        n | real => t/x: expr/bits or logic on a float
        real ^ real => t/x: expr/bits or logic on a float
        real << 1 => t/x: expr/bits or logic on a float
        n >> real => t/x: expr/bits or logic on a float
        (real and n == 1) ? 1 : 0 => t/x: expr/bits or logic on a float
        (n == 1 or real) ? 1 : 0 => t/x: expr/bits or logic on a float
        (not real) ? 1 : 0 => t/x: expr/bits or logic on a float
        ~real => t/x: expr/bits or logic on a float
        real.as<str>.length => t/x: expr/cast to a string
        real.floor => t/x: expr/method: floor
        real.to_s.length => t/x: expr/method: to_s
        real == \"a\" ? 1 : 0 => t/x: expr/a float compared with a string
        ",
    );
    // A choice between a float and what is no number is no value.
    let source = "meta: {id: t, endian: le}\nseq: [{id: n, type: u1}, {id: v, type: {switch-on: n, cases: {0: f4, 1: leaf}}}, {id: x, size: 'v > 1 ? 1 : 0'}]\ntypes: {leaf: {seq: [{id: y, type: u1}]}}\n";
    assert_eq!(refused(source), ["t/x: expr/a structure as a value"]);
}

#[test]
fn what_is_too_much_for_a_plan_is_refused_when_it_is_floats() {
    // Instances each worked out from the one before it: 1.5 and one for
    // each. A longer chain is nested too deep for an expression, however
    // long: nothing overflows while it is looked through.
    let chained = |count: usize| {
        let more = numbered(1..=count, "", ", x#: {value: x#- + 1}");
        format!(
            "meta: {{id: t}}\nseq: [{{id: x, size: x{count}.to_i}}]\ninstances: {{x0: {{value: 1.5}}{more}}}\n"
        )
    };
    assert_eq!(shown(&lowered(&chained(20)), &[]), "21");
    for count in [70, 3000] {
        assert_eq!(
            refused(&chained(count)),
            ["t/x: expr/nested more than 64 deep"],
            "{count}"
        );
    }
}

#[test]
fn a_float_that_nothing_names_is_read_and_kept_nowhere() {
    let single = |keys: &str| {
        let source = format!(
            "meta: {{id: t, endian: be}}\nseq: [{{id: real, type: f4, valid: {{min: 0.5}}}}{keys}]\n"
        );
        format!("{:?}", lowered(&source).plan)
            .matches("FromSingle")
            .count()
    };
    assert_eq!(single(""), 0);
    // Named, it is made one of eight bytes, once, where it is read.
    assert_eq!(single(", {id: x, size: (real + real).to_i}"), 1);
}
