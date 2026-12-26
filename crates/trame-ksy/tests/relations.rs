//! What the key `-relation` of a field says, and what is told of one that
//! says nothing.

use trame_core::model::{Own, Quantity, Region, Relation, Type};
use trame_ksy::check::check_from;
use trame_ksy::import::import;
use trame_testing::directory::Directory;
use trame_testing::tables::table;

fn region(of: &Region) -> String {
    let decoded = of.decoded.map(|codec| format!(", {codec:?}"));
    format!("{} to {}{}", of.first, of.last, decoded.unwrap_or_default())
}

fn quantity(of: &Quantity) -> String {
    match of {
        Quantity::Len(of) => format!("len({})", region(of)),
        Quantity::Count(of) => format!("count({of})"),
        Quantity::Offset(of) => format!("offset({of})"),
        Quantity::Checksum {
            algorithm,
            region: of,
            own,
        } => {
            let own = match own {
                None => String::new(),
                Some(Own::Byte(byte)) => format!(", itself {byte}"),
                Some(Own::LeftOut) => ", without itself".into(),
            };
            format!("{}({}{own})", algorithm.name(), region(of))
        }
    }
}

/// A relation in one line: what is measured, its value, and the rest.
fn shown(relation: &Relation) -> String {
    let of: Vec<String> = relation.of.iter().map(quantity).collect();
    let mut shown = format!("[{}] {}", of.join("; "), relation.value);
    if let Some(cond) = &relation.cond {
        shown += &format!(" if {cond}");
    }
    if let Some(base) = relation.base {
        shown += &format!(" in base {base}");
    }
    shown
}

fn read(relation: &str) -> Result<Type, String> {
    let source = format!("{{meta: {{id: t}}, seq: [{{id: n, type: u1, -relation: {relation}}}]}}");
    import(&source).map_err(|error| format!("{}: {}", error.construct, error.msg))
}

#[test]
fn a_relation_is_read_from_the_key_of_a_field() {
    table(
        "
        ## One thing is measured, and the field is that.
        {len: a} => [len(a to a)] _[0]
        {len: {first: a, last: b.c}} => [len(a to b.c)] _[0]
        {len: {field: a, decoded: zstd}} => [len(a to a, Zstd)] _[0]
        {count: '_parent.entries'} => [count(_parent.entries)] _[0]
        {offset: 'entries[_index]'} => [offset(entries[_index])] _[0]
        {checksum: crc32, field: a} => [crc32(a to a)] _[0]
        {checksum: crc16-arc, first: a, last: b} => [crc16-arc(a to b)] _[0]
        {checksum: internet, first: a, last: b, self: 0} => [internet(a to b, itself 0)] _[0]
        {checksum: sum, first: a, last: b, self: 0x20, base: 8} => [sum(a to b, itself 32)] _[0] in base 8
        {checksum: sha1, first: _io, last: _root._io, self: skipped} => [sha1(_io to _root._io, without itself)] _[0]
        {checksum: crc32, field: a, decoded: deflate} => [crc32(a to a, Deflate)] _[0]
        {checksum: crc32, field: a, decoded: base64url} => [crc32(a to a, Base64(Url))] _[0]
        {checksum: crc32, field: a, decoded: snappy} => [crc32(a to a, Snappy)] _[0]
        {checksum: crc32, field: a, decoded: lz4-block} => [crc32(a to a, Lz4Block)] _[0]
        ## What is made of it, and where.
        {len: a, value: '_[0] + 4'} => [len(a to a)] (_[0] + 4)
        {len: a, value: 3} => [len(a to a)] 3
        {len: a, if: 'n != 0'} => [len(a to a)] _[0] if (n != 0)
        ## None is, one in a list, and several.
        {value: a + b} => [] (a + b)
        {of: [{len: a}]} => [len(a to a)] _[0]
        {of: [{offset: b}, {checksum: sum, field: a}], value: '_[0] - _[1]'} =>
            [offset(b); sum(a to a)] (_[0] - _[1])
        ",
        |cells| {
            let ty = read(cells[0]).unwrap();
            shown(ty.seq[0].relation.as_ref().expect("a relation"))
        },
    );
}

#[test]
fn a_relation_that_says_nothing_is_refused_for_what_is_wrong() {
    table(
        "
        len => relation/not a mapping: a mapping is expected
        [len] => relation/not a mapping: a mapping is expected
        {} => relation/value: one thing is measured, or a value says what is made of them
        {of: [{len: a}, {len: b}]} =>
            relation/value: one thing is measured, or a value says what is made of them
        {of: {len: a}} => relation/of: a list is expected
        {of: [], len: a} => relation/of: what is measured is in the list of `of` or beside it
        {of: [{len: a, value: 1}]} => unknown key/relation: value: not known
        {of: [a]} => relation/not a mapping: a mapping is expected
        {size: a} => unknown key/relation: size: not known
        {len: a, count: a} =>
            relation/what is measured: one of `len`, `count`, `offset` and `checksum` is expected
        {field: a} =>
            relation/what is measured: one of `len`, `count`, `offset` and `checksum` is expected
        {len: a, field: a} => relation/len: nothing goes beside `len` but what is made of it
        {count: a, self: 0} => relation/count: nothing goes beside `count` but what is made of it
        {len: {first: a}} => relation/region: a region is a `field`, or goes from `first` to `last`
        {len: {field: a, self: 0}} => unknown key/relation: self: not known
        {len: [a]} => relation/len: a scalar is expected
        {len: '1 +'} => relation/len: `1 +`: unexpected end of expression at offset 3
        {checksum: crc32} => relation/region: a region is a `field`, or goes from `first` to `last`
        {checksum: crc32, field: a, first: a} =>
            relation/region: a region is a `field`, or goes from `first` to `last`
        {checksum: crc, field: a} => relation/checksum: `crc` is none
        {checksum: crc32, field: a, decoded: json} => relation/decoded: `json` is no codec
        {checksum: crc32, field: a, self: 256} => relation/self: 256 is not a byte
        {checksum: crc32, field: a, self: none} => relation/self: an integer is expected
        {len: a, base: 37} => relation/base: a base is a number from 2 to 36
        {len: a, base: 1} => relation/base: a base is a number from 2 to 36
        {len: a, base: 36} => fine
        ",
        |cells| read(cells[0]).map_or_else(|why| why, |_| "fine".into()),
    );
}

/// What is told of a description by the places of its faults.
fn told(source: &str) -> String {
    let dir = Directory::of("");
    dir.write("t.ksy", source);
    let file = dir.join("t.ksy");
    let told = check_from(&file, &[&dir]).map_or_else(|why| why.to_string(), |_| "fine".into());
    let start = format!("{}: ", file.display());
    let lines: Vec<&str> = (told.lines())
        .map(|line| line.strip_prefix(&start).unwrap_or(line))
        .collect();
    lines.join(" | ")
}

#[test]
fn what_a_relation_is_stated_of_is_looked_at() {
    let source = "\
meta: {id: t, endian: le}
seq:
  - {id: a, size: 4}
  - id: n
    type: $T
    -relation: $R
  - {id: items, type: item, repeat: expr, repeat-expr: 2}
types:
  item:
    seq:
      - {id: x, type: u1}
      - {id: y, type: u1, -relation: $I}
instances:
  far: {pos: 0, type: u4}
  made: {value: 1}
";
    table(
        "
        u4 => {len: a} => {value: x} => fine
        => {len: b} => {value: x} => line 6: /seq/1/-relation: `b` is no field here
        => {len: made} => {value: x} => line 6: /seq/1/-relation: `made` is computed, and takes no bytes
        => {count: a} => {value: x} => line 6: /seq/1/-relation: `a` is not repeated: it has no elements
        => {len: a, value: n} => {value: x} =>
            line 6: /seq/1/-relation: the value uses the field that it is the value of
        => {len: a, if: n > 1} => {value: x} => fine
        => {len: a, value: '_'} => {value: x} =>
            line 6: /seq/1/-relation: `_` stands for nothing here: `_[0]` is what is measured
        => {len: a, value: '_[1]'} => {value: x} =>
            line 6: /seq/1/-relation: `_[i]` has the number of one of the things that are measured
        => {len: a, value: _index} => {value: x} =>
            line 6: /seq/1/-relation: neither the field nor what holds it is repeated: it has no `_index`
        => {len: {first: items, last: a}} => {value: x} =>
            line 6: /seq/1/-relation: the region ends before it starts
        => {len: {first: a, last: far}} => {value: x} =>
            line 6: /seq/1/-relation: the two ends of the region are not in one run of bytes
        => {checksum: sum, first: a, last: items} => {value: x} =>
            line 6: /seq/1/-relation: the region holds the field itself: `self` says what its bytes count for
        => {checksum: sum, first: a, last: items, self: 0} => {value: x} => fine
        => {checksum: sum, first: a, last: _io} => {value: x} => fine
        => {len: 'a + 1'} => {value: x} =>
            line 6: /seq/1/-relation: a field is named in a way that is not followed
        f4 => {len: a} => {value: x} =>
            line 6: /seq/1/-relation: the field holds no whole number, nor digits with a `base`, nor the bytes of a digest
        ## By the way of keys to the type, and for each thing that is wrong.
        u4 => {len: b} => {len: z} =>
            line 6: /seq/1/-relation: `b` is no field here
            | line 12: /types/item/seq/1/-relation: `z` is no field here
        => {len: a} => {offset: _parent.a} => fine
        => {len: a} => {value: _parent._parent.a} =>
            line 12: /types/item/seq/1/-relation: nothing is around this type
        ",
        |cells| {
            let source = source.replace("$T", cells[0]);
            told(&source.replace("$R", cells[1]).replace("$I", cells[2]))
        },
    );
}

/// The number of what holds a field is one that all that hold it have.
#[test]
fn the_number_of_what_holds_a_field_is_known_when_it_is_always_repeated() {
    let source = "\
meta: {id: t}
seq:
  - {id: a, type: item, repeat: expr, repeat-expr: 2}
  - {id: b, type: item$R}
types:
  item: {seq: [{id: x, type: u1, -relation: {offset: '_parent.a[_index]'}}]}
";
    assert_eq!(told(&source.replace("$R", ", repeat: eos")), "fine");
    let why = "line 6: /types/item/seq/0/-relation: \
        neither the field nor what holds it is repeated: it has no `_index`";
    assert_eq!(told(&source.replace("$R", "")), why);
}

/// A field that is read elsewhere has a relation as another does, and what
/// is computed is not read: it has none.
#[test]
fn an_instance_has_a_relation_when_it_is_read() {
    let of = |instance: &str| {
        told(&format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, size: 4}}\ninstances:\n  i: {{{instance}}}\n"
        ))
    };
    table(
        "
        pos: 0, type: u1, -relation: {len: a} => fine
        pos: 0, type: u1, -relation: {len: b} => line 5: /instances/i/-relation: `b` is no field here
        value: 1, -note: {len: b} => fine
        value: 1, -relation: {len: a} =>
            line 5: instance/value with -relation: a computed value is not read
        ",
        |cells| of(cells[0]),
    );
}

/// Digits and digests, in a field that holds a text or bytes.
#[test]
fn a_text_and_bytes_have_a_relation_when_it_gives_one() {
    let of = |field: &str| {
        told(&format!(
            "meta: {{id: t, encoding: ASCII}}\nseq:\n  - {{id: a, size: 4}}\n  - {{id: n, {field}}}\n"
        ))
    };
    let wrong = "NOT WHOLE";
    table(
        "
        type: str, size: 8, -relation: {len: a, base: 8} => fine
        type: str, size: 8, -relation: {len: a} => NOT WHOLE
        type: u1, -relation: {len: a, base: 8} => NOT WHOLE
        size: 20, -relation: {checksum: sha1, field: a} => fine
        size: 20, -relation: {checksum: crc32, field: a} => NOT WHOLE
        size: 20, -relation: {value: a} => fine
        ",
        |cells| {
            let told = of(cells[0]);
            let said = "line 4: /seq/1/-relation: the field holds no whole number, nor digits with a `base`, nor the bytes of a digest";
            told.replace(said, wrong)
        },
    );
}

/// What a relation says is looked at once a file is read: the plan is the
/// one of the same description without it.
#[test]
fn a_relation_changes_nothing_of_how_a_file_is_read() {
    for rest in [
        "seq: [{id: a, size: 2}, {id: n, type: u4, -relation: {checksum: crc32, field: a}}]",
        // Of a list and of its elements, of a choice, of what is there or not.
        "seq:
           - {id: n, type: b4, -relation: {count: list}}
           - {id: list, type: u1, repeat: expr, repeat-expr: n, -relation: {value: n}}
           - {id: text, type: str, size: 4, if: n > 1, -relation: {offset: list, base: 10}}
           - id: chosen
             type: {switch-on: n, cases: {1: u1, 2: u2}}
             -relation: {len: list}",
        // An instance with no position is read when it is first asked for.
        "seq: [{id: a, type: u1, -relation: {len: b}}, {id: b, type: str, size: next + a}]
instances: {next: {type: u1, -relation: {len: b}}}",
    ] {
        let source = format!("meta: {{id: t, endian: le, encoding: ASCII}}\n{rest}");
        let with = trame_testing::lowering::lowered(&source);
        assert_eq!(
            with,
            trame_testing::lowering::lowered(&source.replace(" -relation:", " -other:"))
        );
    }
}
