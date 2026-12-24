//! Values that one structure needs from another, or from itself at
//! another time: a division that is handed down or given back, a size
//! asked of what another structure reads, a field that is read after the
//! structure that asks for it, and an element of the array that the
//! structure that asks for it is in. The plans are run on bytes by the
//! reference engine.

use trame_testing::files::sample;
use trame_testing::lowering::{
    found, held, lowered, numbered, read, reads, refused, refuses, unread,
};

/// Whether the first type of a description reads itself ahead for what it
/// hands.
fn ahead(source: &str) -> bool {
    let plan = lowered(source).plan;
    let first = plan.rules.iter().find(|rule| rule.params > 0).unwrap();
    format!("{:?}", first.body).contains("Ahead(Call")
}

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
fn a_quotient_given_back_by_zero_is_no_match_where_it_is_used() {
    let given = |share: &str| {
        format!(
            "meta: {{id: t}}\nseq: [{{id: part, type: part}}, {{id: x, size: '$'}}]\ntypes: {{part: {{seq: [{{id: n, type: u1}}], instances: {{share: {{value: '{share}'}}, guarded: {{value: 8 / n, if: n != 0}}}}}}}}\n"
        )
    };
    reads(
        &given("8 / n"),
        r#"
        part.share => 02 'abcd' => {"part":{"n":2},"x":"61626364"}
        # Rounded down.
        => 03 'ab' => {"part":{"n":3},"x":"6162"}
        => 09 => {"part":{"n":9},"x":""}
        # Kaitai stops on a division by zero.
        => 00 'abcdefgh' => no match
        # It works the value out only when it is asked for: a side of `?:`
        # that is not taken does not ask, nor does the right side of `and` and
        # of `or` that the left decides.
        part.n == 0 ? 1 : part.share => 00 'a' => {"part":{"n":0},"x":"61"}
        => 04 'ab' => {"part":{"n":4},"x":"6162"}
        (part.n != 0 and part.share == 4).to_i => 00 => {"part":{"n":0},"x":""}
        => 02 'a' => {"part":{"n":2},"x":"61"}
        (part.n == 0 or part.share == 4).to_i => 00 'a' => {"part":{"n":0},"x":"61"}
        => 03 => {"part":{"n":3},"x":""}
        1 => 00 'a' => {"part":{"n":0},"x":"61"}
        # Where the `if` of a computed instance does not hold, Kaitai does not
        # divide: nothing fails. The instance is a number all the same, as
        # everywhere in a plan: here 8 by 1.
        part.guarded => 00 'abcdefgh' => {"part":{"n":0},"x":"6162636465666768"}
        => 04 'ab' => {"part":{"n":4},"x":"6162"}
        "#,
    );
    // The remainder too, and a divisor that divides: 4 / 8 is 0, and 8 is
    // divided by it.
    reads(
        &given("7 % n"),
        "part.share => 04 'abc' => {\"part\":{\"n\":4},\"x\":\"616263\"}\n=> 00 'abcdefgh' => no match",
    );
    reads(
        &given("8 / (4 / n)"),
        "part.share => 02 'abcd' => {\"part\":{\"n\":2},\"x\":\"61626364\"}\n=> 08 'abcdefgh' => no match\n=> 00 'abcdefgh' => no match",
    );
}

#[test]
fn a_quotient_handed_down_by_zero_is_no_match_where_it_is_used() {
    // `per` is 8 divided by the first byte, and the part reads that many
    // bytes when its own first byte is not zero.
    let handed = "
meta: {id: t}
seq: [{id: d, type: u1}, {id: part, type: $}]
instances: {per: {value: 8 / d}, far: {pos: per, type: u1}}
types:
  part: {seq: [{id: flag, type: u1}, {id: n, size: ASKED, if: flag != 0}]}
  middle: {seq: [{id: part, type: part}]}
";
    leaves(
        &handed
            .replace(", far: {pos: per, type: u1}", "")
            .replace("ASKED", "_parent.per"),
        r#"
        part => 0401 'ab' => {"d":4,"part":{"flag":1,"n":"6162"}}
        => 0001 'abcdefgh' => no match
        # The part does not come to use it.
        => 0000 => {"d":0,"part":{"flag":0}}
        "#,
    );
    // Through a structure in between, which only hands it on, and asked of
    // the first structure by its name. What is read at a place that divides
    // is handed like the quotient.
    for asked in ["_parent._parent.per", "_root.per"] {
        leaves(
            &handed.replace("ASKED", asked),
            r#"
            middle => 0401 'ab' 0000000003 => {"d":4,"part":{"part":{"flag":1,"n":"6162"}},"far":97}
            => 0001 'abcdefgh' => no match
            => 0000 => {"d":0,"part":{"part":{"flag":0}}}; far (t/far): UNPLACED
            "#,
        );
    }
    leaves(
        &handed.replace("ASKED", "_root.far"),
        r#"
        part => 040102 'ab' => {"d":4,"part":{"flag":1,"n":"0261"},"far":2}
        => 000102 'ab' => no match
        => 000002 'ab' => {"d":0,"part":{"flag":0}}; far (t/far): UNPLACED
        "#,
    );
    // Nothing asks for an instance where the sequence is read: a file in
    // which its place cannot be worked out is without it.
    leaves(
        "meta: {id: t}\nseq: [{id: d, type: u1}, {id: part, type: part}]\ninstances: {per: {value: 8 / d}}\ntypes: {part: {seq: [{id: flag, type: u1}], instances: {far: {pos: _parent.per, size: 1}}}}\n",
        r#"
        0401 'abc' => {"d":4,"part":{"flag":1,"far":"61"}}
        0001 'abc' => {"d":0,"part":{"flag":1}}; part/far (t::part/far): UNPLACED
        "#,
    );
    // An element whose place divides is not there by zero, as one past the
    // end of the array. It is given back whether it is used or not.
    leaves(
        "meta: {id: t}\nseq: [{id: header, type: header, size: 4}, {id: x, size: '$'}]\ntypes: {header: {seq: [{id: n, type: u1}, {id: a, type: u1, repeat: eos}], instances: {third: {value: 'a[6 / n]'}}}}\n",
        r#"
        header.third => 03070802 'ab' => {"header":{"n":3,"a":[7,8,2]},"x":"6162"}
        => 00070802 'ab' => no match
        => 01070802 'ab' => no match
        header.n == 0 ? 1 : header.third => 00070802 'a' => {"header":{"n":0,"a":[7,8,2]},"x":"61"}
        "#,
    );
}

/// A sound file, as a description that divides in the structure of its
/// format: how many bytes a frame has is how many a second has divided
/// by the frames of a second.
const WAV: &str = "
meta: {id: t, endian: le}
seq:
  - {id: riff, contents: RIFF}
  - {id: len, type: u4}
  - {id: wave, contents: WAVE}
  - {id: fmt_id, contents: 'fmt '}
  - {id: len_fmt, type: u4}
  - {id: fmt, type: fmt, size: len_fmt}
  - {id: data_id, contents: data}
  - {id: len_data, type: u4}
  - {id: frames, size: fmt.frame, repeat: expr, repeat-expr: len_data / fmt.frame}
types:
  fmt:
    seq: [{id: format, type: u2}, {id: channels, type: u2}, {id: rate, type: u4}, {id: bytes_per_second, type: u4}]
    instances: {frame: {value: bytes_per_second / rate}}
";

#[test]
fn a_real_sound_file_is_cut_in_frames_by_a_quotient_given_back() {
    // 44100 frames a second and 176400 bytes: four bytes to a frame, and
    // four frames in the sixteen bytes of data.
    let wav = sample("tiny.wav");
    assert_eq!(
        read(WAV, &wav),
        r#"{"riff":"52494646","len":52,"wave":"57415645","fmt_id":"666d7420","len_fmt":16,"fmt":{"format":1,"channels":2,"rate":44100,"bytes_per_second":176400},"data_id":"64617461","len_data":16,"frames":["0000ffff","e80318fc","ff7f0080","0c00f4ff"]}"#
    );
    // With a rate of zero there is no frame to cut: no match.
    let mut silent = wav.clone();
    silent[24..28].fill(0);
    assert_eq!(read(WAV, &silent), "no match");
}

#[test]
fn a_size_is_asked_of_an_instance_read_like_a_field() {
    // A file that ends with a record: where it starts is known from the
    // sizes of its fields, which are asked of the instance that reads it. 1
    // for the tag, 2 for the length, 3 for the record; the instance with a
    // size has that size, 5, whatever its type takes.
    let footer = "
meta: {id: t, endian: le}
seq: [{id: a, size: $._sizeof}, {id: b, size: footer.len._sizeof}, {id: c, size: footer._sizeof}, {id: d, type: inner}]
instances:
  footer: {pos: ofs_footer, type: rec}
  ofs_footer: {value: _io.size - footer.tag._sizeof - footer.len._sizeof}
  sized: {pos: 0, size: 5, type: rec}
types:
  rec: {seq: [{id: tag, type: u1}, {id: len, type: u2}]}
  inner: {seq: [{id: e, size: _root.sized._sizeof - _root.footer.len._sizeof}]}
";
    reads(
        footer,
        r#"footer.tag => 'abbccc12345' 070200 => {"a":"61","b":"6262","c":"636363","d":{"e":"313233"},"footer":{"tag":7,"len":2},"sized":{"tag":97,"len":25186}}"#,
    );
    // A value that is computed is not read: it has no size, nor has a
    // field of a structure that is not found.
    refuses(
        footer,
        "
        ofs_footer => t/a: expr/_sizeof of what has no fixed size
        footer.nope => t/a: expr/_sizeof of what has no fixed size
        footer.tag.nope => t/a: expr/_sizeof of what has no fixed size
        nope.tag => t/a: expr/_sizeof of what has no fixed size
        ",
    );
    // What has no size as a field of the sequence has none as an instance.
    // One that may not be there has the size it has there.
    refuses(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: n, type: u1}, {id: x, size: far._sizeof}]
instances: {far: {pos: 0, $}, twice: {value: n * 2}}
types: {rec: {seq: [{id: tag, type: u1}, {id: len, type: u2le}]}}
",
        "
        type: u4le => lowered
        type: rec => lowered
        size: 7 => lowered
        type: rec, repeat: expr, repeat-expr: 3 => lowered
        type: rec, if: n == 1 => lowered
        size-eos: true => t/x: expr/_sizeof of what has no fixed size
        type: rec, size-eos: true => t/x: expr/_sizeof of what has no fixed size
        type: strz => t/x: expr/_sizeof of what has no fixed size
        type: rec, repeat: expr, repeat-expr: n => t/x: expr/_sizeof of what has no fixed size
        type: rec, repeat: eos => t/x: expr/_sizeof of what has no fixed size
        size: n => t/x: expr/_sizeof of what has no fixed size
        ",
    );
}

#[test]
fn a_field_of_no_byte_under_a_condition_leaves_a_size() {
    // `next` must be past the structure, which is 1 + 2 bytes after what the
    // first field takes.
    reads(
        "
meta: {id: t, endian: le}
seq: [{id: entry, type: entry}]
types:
  entry:
    seq: [$, {id: kind, type: u1}, {id: next, type: u2, valid: {min: _sizeof}}]
    instances: {start: {value: _io.pos}}
",
        r#"
        {size: 0, if: start < 0} => 070300 => {"entry":{"kind":7,"next":3}}
        => 070200 => no match
        # Where the condition holds, the field is there, and empty.
        {id: none, size: 0, if: start == 0} => 070300 => {"entry":{"none":"","kind":7,"next":3}}
        => 070200 => no match
        # No element is no byte either.
        {id: none, type: u4, repeat: expr, repeat-expr: 0, if: start < 0} => 070300 => {"entry":{"kind":7,"next":3}}
        # A field that takes a byte counts where it is not there too: the
        # size is that of the description.
        {id: one, size: 1, if: start < 0} => 070400 => {"entry":{"kind":7,"next":4}}
        => 070300 => no match
        # A field of no byte ends the byte that bits began, which the size
        # does not count: 4 bits and 4 more, 1 byte and 2.
        {id: half, type: b4}, {size: 0, if: start < 0}, {id: other, type: b4}
          => 21070400 => {"entry":{"half":2,"other":1,"kind":7,"next":4}}
        => 21070300 => no match
        # On a whole byte it ends nothing.
        {id: half, type: b4}, {id: other, type: b4}, {size: 0, if: start < 0}
          => 21070400 => {"entry":{"half":2,"other":1,"kind":7,"next":4}}
        => 21070300 => no match
        "#,
    );
}

/// An archive, read from its end: the last record is where the size of
/// the file less the sizes of its fields says, and the first member says
/// where its bytes are from its own size.
const ZIP: &str = "
meta: {id: t, endian: le}
instances:
  ofs_end: {value: _io.size - end.magic._sizeof - end.body._sizeof}
  end: {pos: ofs_end, type: end}
  first: {pos: 0, type: member}
types:
  end: {seq: [{id: magic, contents: [0x50, 0x4b, 5, 6]}, {id: body, type: end_body}]}
  end_body:
    seq:
      - {id: disk, type: u2}
      - {id: disk_of_directory, type: u2}
      - {id: entries_here, type: u2}
      - {id: entries, type: u2}
      - {id: len_directory, type: u4}
      - {id: ofs_directory, type: u4}
      - {id: len_comment, type: u2}
  member:
    seq:
      - {size: 0, if: start < 0}
      - {id: magic, contents: [0x50, 0x4b, 3, 4]}
      - {id: version, type: u2}
      - {id: flags, type: u2}
      - {id: method, type: u2}
      - {id: time, type: u2}
      - {id: date, type: u2}
      - {id: crc, type: u4}
      - {id: len_packed, type: u4}
      - {id: len_plain, type: u4}
      - {id: len_name, type: u2}
      - {id: len_extra, type: u2}
    instances:
      start: {value: _io.pos}
      body: {pos: start + _sizeof + len_name + len_extra, size: len_packed}
";

#[test]
fn a_real_archive_is_read_from_its_end_by_the_sizes_of_what_is_there() {
    assert_eq!(
        read(ZIP, &sample("tiny.zip")),
        r#"{"end":{"magic":"504b0506","body":{"disk":0,"disk_of_directory":0,"entries_here":2,"entries":2,"len_directory":123,"ofs_directory":125,"len_comment":0}},"first":{"magic":"504b0304","version":20,"flags":0,"method":0,"time":0,"date":33,"crc":2964715209,"len_packed":13,"len_plain":13,"len_name":9,"len_extra":0,"body":"68656c6c6f2c207472616d650a"}}"#
    );
}

/// A structure `a` that is read before the byte `n`.
const BEFORE_N: &str = "
meta: {id: t}
seq: [{id: a, type: part}, {id: n, type: u1}]
types:
  part: $
";

#[test]
fn an_instance_is_handed_a_field_that_is_read_after_its_structure() {
    // Kaitai reads an instance when it is asked for (guide, 4.13:
    // instances are lazy), and nothing asks for this one where sequences
    // are read: `n` is read by then.
    let far = |far: &str| {
        BEFORE_N.replace('$', &format!("{{seq: [{{id: x, type: u1}}], instances: {{far: {{pos: _parent.n, type: {far}}}}}}}"))
    };
    leaves(
        &far("u1"),
        r#"
        0503aabbcc => {"a":{"x":5,"far":187},"n":3}
        0502aabbcc => {"a":{"x":5,"far":170},"n":2}
        # A place that is not in the file: the file is without the instance.
        0509aa => {"a":{"x":5},"n":9}; a/far (t::part/far): OUTSIDE
        # The bytes of the structure are read once more, ahead and without
        # moving, for what it hands: a file that ends before `n` is no match.
        05 => no match
        "#,
    );
    // The type the instance reads may ask for it in its own sequence: that
    // sequence is read when the instance is.
    leaves(
        &format!(
            "{}  leaf: {{seq: [{{id: y, size: _parent._parent.n}}]}}\n",
            far("leaf")
        ),
        r#"
        0502aabbcc => {"a":{"x":5,"far":{"y":"aabb"}},"n":2}
        0502aa => {"a":{"x":5},"n":2}; a/far (t::part/far): OTHER
        "#,
    );
    // A list of nodes, each at the place the one before it says, and the
    // first where `n` says. In the run ahead `n` is not known: a list read
    // then from any other place could be one that never ends, as the one that
    // starts at the first byte here, and that is an error.
    leaves(
        &format!(
            "{}  node: {{seq: [{{id: next, type: u1}}], instances: {{more: {{pos: next, type: node, if: next != 0}}}}}}\n",
            far("node")
        ),
        r#"050204000305 => {"a":{"x":5,"far":{"next":4,"more":{"next":3,"more":{"next":0}}}},"n":2}"#,
    );
    leaves(
        "$\n",
        r#"
        # Two structures deep, each asked a field that comes after it: `m`
        # after `b`, and `n` after `a`.
        {meta: {id: t}, seq: [{id: a, type: outer}, {id: n, type: u1}], types: {
            outer: {seq: [{id: b, type: inner}, {id: m, type: u1}]},
            inner: {seq: [{id: x, type: u1}], instances: {far: {pos: _parent.m, type: u1}, farther: {pos: _parent._parent.n, type: u1}}}}}
          => 090304bbcc => {"a":{"b":{"x":9,"far":187,"farther":204},"m":3},"n":4}
        # A type that is inside itself asks the first type, which is not.
        {meta: {id: t}, seq: [{id: a, type: part}, {id: n, type: u1}], types: {
            part: {seq: [{id: x, type: u1}, {id: more, type: part, if: x != 0}], instances: {far: {pos: _root.n, type: u1}}}}}
          => 010003ddee => {"a":{"x":1,"more":{"x":0,"far":221},"far":221},"n":3}
        # What a structure and an array of offsets that come after hold. Three
        # offsets: the byte at 3, the byte at the second offset, the byte at
        # 4, and the byte at the second mark. One offset: there is no second,
        # and the file is without what it places.
        {meta: {id: t}, seq: [{id: a, type: part}, {id: head, type: head}, {id: ofs, type: u1, repeat: expr, repeat-expr: head.count}], types: {
            head: {seq: [{id: count, type: u1}, {id: marks, type: u1, repeat: expr, repeat-expr: 2}]},
            part: {seq: [{id: x, type: u1}], instances: {
              count: {pos: _parent.ofs.size, type: u1}, second: {pos: '_parent.ofs[1]', type: u1},
              of_head: {pos: _parent.head.count + 1, type: u1}, of_marks: {pos: '_parent.head.marks[1]', type: u1}}}}}
          => 09030602050002 => {"a":{"x":9,"count":2,"second":9,"of_head":5,"of_marks":6},"head":{"count":3,"marks":[6,2]},"ofs":[5,0,2]}
        => 0901060205 => {"a":{"x":9,"count":1,"of_head":6,"of_marks":6},"head":{"count":1,"marks":[6,2]},"ofs":[5]}; a/second (t::part/second): UNPLACED
        "#,
    );
}

#[test]
fn a_sequence_is_not_handed_a_field_that_is_read_later() {
    // Where a sequence is read Kaitai has nothing yet of a field that
    // comes later: that stays refused, by name.
    refuses(
        "{meta: {id: t}, seq: [{id: a, type: part}, {id: n, type: u1}$}}\n",
        "
        ], types: {part: {seq: [{id: x, size: _parent.n}]} => t/a: expr/field that is not read yet
        # Two structures deep.
        ], types: {part: {seq: [{id: inner, type: leaf}]}, leaf: {seq: [{id: y, size: _parent._parent.n}]} => t/a: expr/field that is not read yet
        # An instance that the sequence names is read where the sequence is.
        ], types: {part: {seq: [{id: x, type: u1}, {id: y, size: far}], instances: {far: {pos: _parent.n, type: u1}}} => t/a: expr/field that is not read yet
        # So is one that is asked of the structure by whoever reads it, though
        # Kaitai would read this one, which is asked for after `n`: a plan
        # works out what a structure gives back where the structure is read.
        , {id: tail, size: a.far}], types: {part: {seq: [{id: x, type: u1}], instances: {far: {pos: _parent.n, type: u1}}} => t/a: expr/field that is not read yet
        ",
    );
    // A field of the same sequence, as before.
    assert_eq!(
        refused("meta: {id: t}\nseq: [{id: x, size: n}, {id: n, type: u1}]\n"),
        ["t/x: expr/field that is not read yet"]
    );
    // A structure that hands what it has not read yet reads itself ahead
    // first: twice in all. Inside itself that would be twice at each level,
    // which the file would choose. The rest is read, and no deeper for it.
    reads(
        BEFORE_N,
        r#"
        {seq: [{id: x, type: u1}, {id: sub, type: part, if: x != 0}, {id: m, type: u1}], instances: {far: {pos: _parent.as<part>.m, type: u1, if: _parent.as<part>.x != 0}}}
          => 0100070809 => {"a":{"x":1,"sub":{"x":0,"m":7},"m":8},"n":9}; unread t::part/far <- t::part: expr/field that is read later, in a structure inside itself
        "#,
    );
}

/// A sound file whose format has two instances read in the stream of the
/// data, a field that comes after the format: the first frame and the
/// last one, which is placed by the size of the data, read later too.
const FRAMES: &str = "
meta: {id: t, endian: le}
seq:
  - {id: riff, size: 20}
  - {id: fmt, type: fmt, size: 16}
  - {id: data_id, contents: data}
  - {id: len_data, type: u4}
  - {id: data, type: frames, size: len_data}
types:
  fmt:
    seq: [{id: head, size: 12}, {id: frame, type: u2}, {id: bits, type: u2}]
    instances:
      first: {io: _parent.data._io, pos: 0, size: frame}
      last: {io: _parent.data._io, pos: _parent.len_data - frame, size: frame}
  frames: {seq: [{id: all, size-eos: true}]}
";

#[test]
fn an_instance_is_read_in_the_stream_of_what_comes_after_it() {
    // As the names of `instance_io_user` in Kaitai's suite, which are read
    // in the stream of a field that comes after the entries.
    let wav = sample("tiny.wav");
    assert_eq!(
        read(FRAMES, &wav),
        r#"{"riff":"524946463400000057415645666d742010000000","fmt":{"head":"0100020044ac000010b10200","frame":4,"bits":16,"first":"0000ffff","last":"0c00f4ff"},"data_id":"64617461","len_data":16,"data":{"all":"0000ffffe80318fcff7f00800c00f4ff"}}"#
    );
    // Frames longer than the data: the file is without both.
    let mut long = wav.clone();
    long[32] = 17;
    let found = read(FRAMES, &long);
    assert!(found.contains(r#""frame":17,"bits":16},"#), "{found}");
    let left = "; fmt/first (t::fmt/first): the bytes at its position do not match; fmt/last (t::fmt/last): its position is not in its stream";
    assert!(found.ends_with(left), "{found}");
    // Names read in a stream that an instance reads, where rows of another
    // instance say, which are being read when it is handed to them: it is
    // handed once they are. A row that is not there: no stream, and no name
    // in any row.
    leaves(
        "
meta: {id: t}
seq: [{id: header, type: head}]
types:
  head:
    seq: [{id: n, type: u1}, {id: idx, type: u1}]
    instances: {rows: {pos: 2, type: row, repeat: expr, repeat-expr: n}, names: {pos: 'rows[idx].ofs', size: 'rows[idx].len', type: strs}}
  row:
    seq: [{id: at, type: u1}, {id: ofs, type: u1}, {id: len, type: u1}]
    instances: {name: {io: _root.header.names._io, pos: at, type: strz, encoding: ASCII}}
  strs: {seq: [{id: all, size-eos: true}]}
",
        r#"
        0201 000802 030806 'AB' 00 'CD' 00 => {"header":{"n":2,"idx":1,"rows":[{"at":0,"ofs":8,"len":2,"name":"AB"},{"at":3,"ofs":8,"len":6,"name":"CD"}],"names":{"all":"414200434400"}}}
        0205 000802 030806 'AB' 00 'CD' 00 => {"header":{"n":2,"idx":5,"rows":[{"at":0,"ofs":8,"len":2},{"at":3,"ofs":8,"len":6}]}};
             header/rows/0/name (t::row/name): UNPLACED; header/rows/1/name (t::row/name): UNPLACED; header/names (t::head/names): UNPLACED
        "#,
    );
}

/// A part whose instance is placed by `v0`, the first of `count` values
/// of the first type that are each the next one, the last being `last`.
fn chain(count: usize, last: &str) -> String {
    let most = count - 1;
    let values = numbered(0..most, "", "v#: {value: v#+}, ");
    format!(
        "meta: {{id: t}}\nseq: [{{id: d, type: u1}}, {{id: a, type: part}}, {{id: n, type: u1}}]\ninstances: {{{values}v{most}: {{value: '{last}'}}}}\ntypes: {{part: {{seq: [{{id: x, type: u1}}], instances: {{far: {{pos: _parent.v0, type: u1}}}}}}}}\n"
    )
}

#[test]
fn how_far_a_handed_value_is_looked_at_has_a_bound() {
    // A value written with what is read already is handed as it is: no run
    // ahead. Sixteen instances are looked at to know it. Past that the value
    // is taken to wait, and handed by a run ahead: the same data. The last
    // one does wait, for `n`.
    for (count, last, waits) in [(16, "d + 1", false), (17, "d + 1", true), (3, "n", true)] {
        let source = chain(count, last);
        assert_eq!(ahead(&source), waits, "{count} {last}");
        assert_eq!(
            read(&source, &[2, 5, 3, 0xcc]),
            r#"{"d":2,"a":{"x":5,"far":204},"n":3}"#,
            "{count} {last}"
        );
    }
    // Values that are each other are an error of their own, not a crash.
    assert_eq!(
        unread(&lowered(&chain(2, "v0"))),
        ["t::part/far <- t: instance/defined by itself"]
    );
}

/// Offsets, one more than there are bodies: a body goes from its offset
/// to the next one, which the element after it holds.
const OFFSETS: &str = "
meta: {id: t, endian: le}
seq: [{id: num, type: u2}, {id: items, type: 'item(_index, _index < num)', repeat: expr, repeat-expr: num + 1}]
types:
  item:
    params: [{id: idx, type: s4}, {id: has_body, type: bool}]
    seq: [{id: ofs, type: u2}]
    instances:
      len: {value: '_parent.items[idx + 1].ofs - ofs', if: has_body}
      body: {pos: ofs, size: len, if: has_body}
";

#[test]
fn an_element_asks_for_the_one_after_it_once_the_array_is_read() {
    // The guide (7.11) has an element ask for the one before it in a
    // value. The one after it is asked for the same way: by an instance,
    // which Kaitai reads when it is asked for (4.13), the array read.
    leaves(
        OFFSETS,
        r#"
        0200 0800 0a00 0d00 aabbccddee => {"num":2,"items":[{"ofs":8,"body":"aabb"},{"ofs":10,"body":"ccddee"},{"ofs":13}]}
        # An offset that is before the one it ends: no body is that long.
        0100 0700 0600 aa => {"num":1,"items":[{"ofs":7},{"ofs":6}]}; items/0/body (t::item/body): OTHER
        # The file is no match where the array is not whole.
        0200 0800 0a00 0d => no match
        "#,
    );
    // A long array is read whole. An element that is read again for the one
    // before it is read for what it gives alone: its own body is not, nor the
    // element after it for that body, and so on to the end of the array.
    let count = 1500_u16;
    let place = |at: u16| 2 + 2 * (count + 1) + at + at / 2;
    let mut input = count.to_le_bytes().to_vec();
    input.extend((0..=count).flat_map(|at| place(at).to_le_bytes()));
    let mut wanted = format!(r#"{{"num":{count},"items":["#);
    for at in 0..count {
        // Bodies of one byte and of two bytes in turn.
        let (first, second) = ((at % 251) as u8, 255 - (at % 251) as u8);
        input.push(first);
        wanted += &format!(r#"{{"ofs":{},"body":"{first:02x}"#, place(at));
        if at % 2 == 1 {
            input.push(second);
            wanted += &format!("{second:02x}");
        }
        wanted += r#""},"#;
    }
    wanted += &format!(r#"{{"ofs":{}}}]}}"#, place(count));
    assert_eq!(read(OFFSETS, &input), wanted);
}

#[test]
fn the_last_element_is_told_by_the_size_of_the_array_or_by_the_one_after() {
    // Parts read until one that is not there, or the fourth: a part ends
    // where the next one starts, and the last one where the file ends. The
    // last is the one that the size of the array says, or the one before a
    // part that is not there.
    leaves(
        "
meta: {id: t}
seq: [{id: parts, type: part(_index), repeat: until, repeat-until: _index >= 3 or not _.present}]
types:
  part:
    params: [{id: idx, type: u1}]
    seq: [{id: ofs, type: u1}]
    instances:
      present: {value: ofs != 0}
      is_last: {value: '(idx == _parent.parts.size - 1) or (not _parent.parts[idx + 1].present)', if: present}
      len: {value: 'is_last ? _root._io.size - ofs : _parent.parts[idx + 1].ofs - ofs', if: present}
      body: {pos: ofs, size: len, if: present}
",
        r#"
        040600ffaabbccdd => {"parts":[{"ofs":4,"body":"aabb"},{"ofs":6,"body":"ccdd"},{"ofs":0}]}
        # The array ends full: the fourth part is the last, and there is no
        # part after it to ask. The left side of `or` decides, and the right
        # one is not worked out.
        04050607aabbccdd => {"parts":[{"ofs":4,"body":"aa"},{"ofs":5,"body":"bb"},{"ofs":6,"body":"cc"},{"ofs":7,"body":"dd"}]}
        "#,
    );
}

#[test]
fn what_is_asked_of_an_array_later_is_what_it_is_in_the_end() {
    // The guide says of `size` that it is the number of elements, and not
    // what an element that asks while the array is read is told. Chosen: an
    // instance that nothing asks for where sequences are read is asked for
    // once all is read (4.13), so it is told the size of the whole array,
    // each element the same.
    let items = "meta: {id: t}\nseq: [{id: n, type: u1}, {id: items, type: item, $}]\ntypes: {item: {seq: [{id: x, SEQ}], instances: {FAR}}}\n";
    let by_size = items.replace("SEQ", "type: u1").replace(
        "FAR",
        "count: {value: _parent.items.size}, far: {pos: count, type: u1}",
    );
    leaves(
        &by_size,
        r#"
        repeat: expr, repeat-expr: n => 030a0b0c => {"n":3,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}
        repeat: expr, repeat-expr: n, if: n != 9 => 030a0b0c => {"n":3,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}
        => 090a => {"n":9}
        repeat: expr, repeat-expr: _io.size - _io.pos => 090a0b0c => {"n":9,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}
        repeat: eos => 090a0b0c => {"n":9,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}
        repeat: until, repeat-until: _.x == 0 => 090a000c => {"n":9,"items":[{"x":10,"far":0},{"x":0,"far":0}]}
        "#,
    );
    // A count that is said before the first element is worked out again where
    // it is handed: nothing is read ahead for it. Not under a condition,
    // where the array may not be read at all, nor one that depends on where
    // it is worked out, nor one that is known once the array is read.
    let ahead = |keys: &str| ahead(&by_size.replace('$', keys));
    assert!(!ahead("repeat: expr, repeat-expr: n"));
    assert!(ahead("repeat: expr, repeat-expr: n, if: n != 9"));
    assert!(ahead("repeat: expr, repeat-expr: _io.size - _io.pos"));
    assert!(ahead("repeat: eos"));
    // Where a sequence is read, it is the size so far: each `x` is as long as
    // there are elements before it. The instance of the same element is told
    // the size in the end.
    let counted = items.replace('$', "repeat: expr, repeat-expr: n");
    leaves(
        &counted
            .replace("SEQ", "size: _parent.items.size")
            .replace("FAR", "far: {pos: _parent.items.size, type: u1}"),
        r#"030a0b0b0c0c0c => {"n":3,"items":[{"x":"","far":11},{"x":"0a","far":11},{"x":"0b0b","far":11}]}"#,
    );
    leaves(
        &counted
            .replace("SEQ", "type: u1")
            .replace("FAR", "far: {pos: '$', type: u1}"),
        r#"
        # The last of three, which the first two are read before: its byte is
        # 2, and the byte at 2 is 1.
        _parent.items[2].x => 03000102 => {"n":3,"items":[{"x":0,"far":1},{"x":1,"far":1},{"x":2,"far":1}]}
        # The last one: of the whole array, not of what is read so far.
        _parent.items.last.x => 03010200 => {"n":3,"items":[{"x":1,"far":3},{"x":2,"far":3},{"x":0,"far":3}]}
        # One that the element itself chooses: after it, before it, or not
        # there at all, which the file is without.
        _parent.items[x].x => 03020007 => {"n":3,"items":[{"x":2},{"x":0,"far":0},{"x":7}]}; items/0/far (t::item/far): OUTSIDE; items/2/far (t::item/far): UNPLACED
        "#,
    );
}

#[test]
fn an_element_is_asked_for_through_what_is_between_and_for_what_it_reads() {
    let three = "seq: [{id: items, type: item(_index), repeat: expr, repeat-expr: 3}], types";
    leaves(
        &"{meta: {id: t}, $}\n".replace('$', &format!("{three}: {{$}}")),
        r#"
        # By a structure inside the element.
        item: {params: [{id: idx, type: s4}], seq: [{id: ofs, type: u1}, {id: tail, type: tail(idx)}]},
          tail: {params: [{id: idx, type: s4}], seq: [{id: flag, type: u1}], instances: {body: {pos: '_parent._parent.items[idx + 1].ofs', type: u1, if: idx < 2}}}
          => 060007000800a6a7a8 => {"items":[{"ofs":6,"tail":{"flag":0,"body":167}},{"ofs":7,"tail":{"flag":0,"body":168}},{"ofs":8,"tail":{"flag":0}}]}
        # For an instance of the element after: that one is read when the
        # element is read again, as it is asked for, and the one that asks is
        # not.
        item: {params: [{id: idx, type: s4}], seq: [{id: ofs, type: u1}], instances: {mark: {pos: ofs, type: u1}, body: {pos: '_parent.items[idx + 1].mark', type: u1, if: idx < 2}}}
          => 030405060708a6a7a8 => {"items":[{"ofs":3,"mark":6,"body":167},{"ofs":4,"mark":7,"body":168},{"ofs":5,"mark":8}]}
        # Asked for where the sequence is read, the one before: reading it
        # again would read again the one before it, back to the first. It is
        # written down. The one after, which Kaitai has not read yet, is not
        # there.
        item: {params: [{id: idx, type: s4}], seq: [{id: ofs, type: u1}, {id: pad, size: 'idx == 0 ? 0 : _parent.items[idx - 1].ofs'}]}
          => 0201 'ab' 03 'cde' => {"items":[{"ofs":2,"pad":""},{"ofs":1,"pad":"6162"},{"ofs":3,"pad":"63"}]}
        item: {params: [{id: idx, type: s4}], seq: [{id: ofs, type: u1}, {id: pad, size: '_parent.items[idx + 1].ofs'}]}
          => 0201 'ab' 03 'cde' => no match
        "#,
    );
    // An element of the first array asks for the one after it, and has a
    // link that reads an element of the second array again. Those ask for
    // an element of the first array where their sequence is read: it is
    // read again for its offset alone, without its link, or reading it
    // would never end.
    leaves(
        "
meta: {id: t}
seq: [{id: items, type: item(_index), repeat: expr, repeat-expr: 2}, {id: es, type: e, repeat: expr, repeat-expr: 2}]
types:
  item:
    params: [{id: idx, type: s4}]
    seq: [{id: ofs, type: u1}]
    instances: {body: {pos: '_parent.items[idx + 1].ofs', type: u1, if: idx < 1}, link: {pos: 0, type: reader(idx)}}
  reader: {params: [{id: i, type: s4}], seq: [{id: r, size: '_parent._parent.es[i].v'}]}
  e: {seq: [{id: v, type: u1}, {id: pad, size: '_parent.items[v].ofs'}]}
",
        r#"010301aabbcc00dd => {"items":[{"ofs":1,"body":170,"link":{"r":"01"}},{"ofs":3,"link":{"r":""}}],"es":[{"v":1,"pad":"aabbcc"},{"v":0,"pad":"dd"}]}"#,
    );
}

#[test]
fn a_real_picture_gives_each_chunk_the_body_of_the_one_after_it() {
    // Which is as long as that chunk says: the last has none, and is told by
    // the size of the array, known once the stream is read to its end.
    let chunks = "
meta: {id: t, endian: be}
seq: [{id: magic, size: 8}, {id: chunks, type: 'chunk(_index, _io.pos)', repeat: eos}]
types:
  chunk:
    params: [{id: idx, type: s4}, {id: ofs, type: s4}]
    seq: [{id: len, type: u4}, {id: kind, type: str, size: 4, encoding: ASCII}, {id: body, size: len}, {id: crc, type: u4}]
    instances: {next: {pos: ofs + len + 20, size: '_parent.chunks[idx + 1].len', if: idx != _parent.chunks.size - 1}}
";
    let expected = r#"{"magic":"89504e470d0a1a0a","chunks":[{"len":13,"kind":"IHDR","body":"00000003000000020802000000","crc":303493453,"next":"DATA"},{"len":28,"kind":"IDAT","body":"DATA","crc":4238922739,"next":""},{"len":0,"kind":"IEND","body":"","crc":2923585666}]}"#;
    let data = "78da636060646266616563e760e0e4e2e6e1e5e3171004000401009a";
    assert_eq!(
        read(chunks, &sample("tiny.png")),
        expected.replace("DATA", data)
    );
}
