//! What is known of each byte: one label a byte, boundaries that are those
//! of the truth, what a field is for, and what is rare.

use std::collections::BTreeSet;
use std::num::NonZero;

use trame_bench::battery::families::{self, Family};
use trame_bench::battery::format::{Coded, Format, HELD, Made, NEVER_RARE, SEEN, encoded, parser};
use trame_bench::battery::labels::{Inside, Kind, Label, Part, parts, plain_path, written};
use trame_bench::battery::piece::Role;
use trame_bench::battery::say::{constant, expr, named, sized, ty};
use trame_bench::battery::table::{DEVELOPMENT, Entry};
use trame_core::model::{Library, Process, What};
use trame_score::Leaf;
use trame_testing::tag;

fn leaf(start: u64, end: u64, path: &str, what: &str) -> Leaf {
    Leaf {
        start,
        end,
        path: path.into(),
        what: what.into(),
        bits: 0.0,
    }
}

fn part(start: usize, end: usize, leaf: Option<usize>) -> Part {
    Part {
        start,
        end,
        leaf,
        inside: Inside::Whole,
    }
}

#[test]
fn a_byte_is_of_the_first_leaf_that_covers_it() {
    // Leaves one after the other.
    let leaves = [leaf(0, 2, "a", "u2le"), leaf(2, 5, "b", "bytes")];
    assert_eq!(
        parts(5, &leaves, &[]),
        [part(0, 2, Some(0)), part(2, 5, Some(1))]
    );
    // Two leaves of the same bytes, as bit fields are: the first has them.
    let leaves = [
        leaf(0, 1, "a", "b3"),
        leaf(0, 1, "b", "b5"),
        leaf(1, 2, "c", "u1"),
    ];
    assert_eq!(
        parts(2, &leaves, &[]),
        [part(0, 1, Some(0)), part(1, 2, Some(2))]
    );
    // Bytes read at a position, then again in sequence with others around
    // them: the later leaf has only what the first left, in two parts.
    let leaves = [leaf(2, 4, "body", "bytes"), leaf(1, 6, "heap", "bytes")];
    assert_eq!(
        parts(6, &leaves, &[]),
        [
            part(0, 1, None),
            part(1, 2, Some(1)),
            part(2, 4, Some(0)),
            part(4, 6, Some(1))
        ]
    );
    // The same bytes read twice are two parts, and a leaf of no byte is
    // none.
    let leaves = [
        leaf(0, 1, "a", "bytes"),
        leaf(1, 1, "none", "bytes"),
        leaf(1, 2, "a", "bytes"),
    ];
    assert_eq!(
        parts(2, &leaves, &[]),
        [part(0, 1, Some(0)), part(1, 2, Some(2))]
    );
    // A leaf that ends after the file is cut at its end, and no leaf at all
    // is one part of bytes that nothing reads.
    assert_eq!(
        parts(2, &[leaf(1, 9, "a", "bytes")], &[])[1],
        part(1, 2, Some(0))
    );
    assert_eq!(parts(3, &[], &[]), [part(0, 3, None)]);
    assert_eq!(parts(0, &[], &[]), []);
}

#[test]
fn the_numbers_of_an_array_are_one_field_however_they_are_read() {
    let numbers = |start: usize, end: usize, leaf: usize, size: usize| Part {
        inside: Inside::Elements(size),
        ..part(start, end, Some(leaf))
    };
    // A number, three numbers of one field one after the other, a number.
    let leaves = [
        leaf(0, 2, "r/len", "u2le"),
        leaf(2, 4, "r/items", "u2le"),
        leaf(4, 6, "r/items", "u2le"),
        leaf(6, 8, "r/items", "u2le"),
        leaf(8, 9, "r/last", "u1"),
    ];
    let fields = [
        part(0, 2, Some(0)),
        numbers(2, 8, 1, 2),
        part(8, 9, Some(4)),
    ];
    assert_eq!(parts(9, &leaves, &[]), fields);
    // The same array read as a column, in one leaf, is the same field.
    let column = [
        leaf(0, 2, "r/len", "u2le"),
        leaf(2, 8, "r/items", "array of u2le"),
        leaf(8, 9, "r/last", "u1"),
    ];
    let as_column = [
        part(0, 2, Some(0)),
        numbers(2, 8, 1, 2),
        part(8, 9, Some(2)),
    ];
    assert_eq!(parts(9, &column, &[]), as_column);
    // Between two of its numbers a boundary is not judged; inside a
    // number it is, and so are its two ends.
    let array = fields[1];
    assert!(array.unjudged(4) && array.unjudged(6));
    assert!(!array.unjudged(3) && !array.unjudged(5) && !array.unjudged(7));
    assert!(!array.unjudged(2) && !array.unjudged(8));
    // Two numbers of the same type that are two fields of the description
    // are two fields.
    let apart = [leaf(0, 2, "r/a", "u2le"), leaf(2, 4, "r/b", "u2le")];
    assert_eq!(
        parts(4, &apart, &[]),
        [part(0, 2, Some(0)), part(2, 4, Some(1))]
    );
    // The elements of an array of structures are not numbers of one
    // array: each has its fields, and the same field comes again later.
    let records = [
        leaf(0, 1, "r::rec/tag", "u1"),
        leaf(1, 3, "r::rec/n", "u2le"),
        leaf(3, 4, "r::rec/tag", "u1"),
        leaf(4, 6, "r::rec/n", "u2le"),
    ];
    assert_eq!(parts(6, &records, &[]).len(), 4);
    // Nor are bytes or texts that come again, nor numbers of the same
    // field that do not touch.
    let texts = [leaf(0, 3, "r/s", "text"), leaf(3, 6, "r/s", "text")];
    assert_eq!(parts(6, &texts, &[]).len(), 2);
    let bytes = [leaf(0, 3, "r/s", "bytes"), leaf(3, 6, "r/s", "bytes")];
    assert_eq!(parts(6, &bytes, &[]).len(), 2);
    let far = [leaf(0, 2, "r/n", "u2le"), leaf(3, 5, "r/n", "u2le")];
    assert_eq!(
        parts(5, &far, &[]),
        [part(0, 2, Some(0)), part(2, 3, None), part(3, 5, Some(1))]
    );
    // A number of which another leaf has a byte is not a whole element.
    let cut = [
        leaf(0, 2, "r/n", "u2le"),
        leaf(2, 3, "r/x", "bytes"),
        leaf(2, 4, "r/n", "u2le"),
    ];
    assert_eq!(parts(4, &cut, &[]).len(), 3);
    // Nor is one that is read again from the middle of the one before:
    // the byte that is left of it is not a number.
    let again = [leaf(0, 2, "r/n", "u2le"), leaf(1, 3, "r/n", "u2le")];
    assert_eq!(
        parts(3, &again, &[]),
        [part(0, 2, Some(0)), part(2, 3, Some(1))]
    );
}

#[test]
fn bit_fields_are_one_field_up_to_the_byte_boundary_where_one_ends() {
    let bits = |start: u64, end: u64, name: &str, width: u8| {
        leaf(start, end, &format!("r/{name}"), &format!("b{width}"))
    };
    // b5 then b11: sixteen bits, one field of two bytes, where the byte
    // boundary in the middle is no boundary of a field.
    let leaves = [bits(0, 1, "a", 5), bits(0, 2, "b", 11)];
    assert_eq!(parts(2, &leaves, &[]), [part(0, 2, Some(0))]);
    // b9 then b7 the same.
    let leaves = [bits(0, 2, "a", 9), bits(1, 2, "b", 7)];
    assert_eq!(parts(2, &leaves, &[]), [part(0, 2, Some(0))]);
    // b4, b4, b8: a field ends at the first byte boundary, and the b8 is
    // a field of its own.
    let leaves = [bits(0, 1, "a", 4), bits(0, 1, "b", 4), bits(1, 2, "c", 8)];
    assert_eq!(
        parts(2, &leaves, &[]),
        [part(0, 1, Some(0)), part(1, 2, Some(2))]
    );
    // b3, b13, then b4, b12: two fields of two bytes.
    let leaves = [
        bits(0, 1, "a", 3),
        bits(0, 2, "b", 13),
        bits(2, 3, "c", 4),
        bits(2, 4, "d", 12),
    ];
    assert_eq!(
        parts(4, &leaves, &[]),
        [part(0, 2, Some(0)), part(2, 4, Some(2))]
    );
    // b3, b7, b14: the third starts in the byte where the second ends,
    // which is not where the first does: three bytes, one field.
    let leaves = [bits(0, 1, "a", 3), bits(0, 2, "b", 7), bits(1, 3, "c", 14)];
    assert_eq!(parts(3, &leaves, &[]), [part(0, 3, Some(0))]);
    // Bits and a number that follows them are two fields.
    let leaves = [bits(0, 1, "a", 8), leaf(1, 2, "r/n", "u1")];
    assert_eq!(parts(2, &leaves, &[]).len(), 2);
    // A byte of eight flags of one bit is one field, of the first read.
    let flags: Vec<Leaf> = (0..8).map(|at| bits(0, 1, &format!("f{at}"), 1)).collect();
    assert_eq!(parts(1, &flags, &[]), [part(0, 1, Some(0))]);
}

#[test]
fn bit_fields_that_are_one_field_are_for_what_one_of_them_is_for() {
    let optional = |entry: &&Entry| entry.family == Family::Optional && entry.level == 2;
    let format = DEVELOPMENT.iter().find(optional).unwrap().format().unwrap();
    let mut flags = 0;
    for file in files(&format, 6) {
        let labels = format.labels(&file.bytes, &file.leaves);
        let bits: Vec<&Label> = (labels.iter())
            .filter(|label| label.kind == Kind::Bits)
            .collect();
        // The byte of flags is one label, and it is a flag, though the
        // bit that is read first says nothing.
        let said = |leaf: &&Leaf| {
            leaf.what == "b1" && format.roles.get(&plain_path(&leaf.path)) == Some(&Role::Flag)
        };
        let first = file.leaves.iter().find(|leaf| leaf.what == "b1").unwrap();
        assert!(!said(&first), "{first:?}");
        let flag = file.leaves.iter().find(said).unwrap();
        let of_flags = bits.iter().find(|label| label.start == flag.start as usize);
        let of_flags = of_flags.unwrap();
        assert_eq!(
            (of_flags.end - of_flags.start, of_flags.role),
            (1, Role::Flag)
        );
        assert_eq!(of_flags.field, first.path);
        flags += 1;
    }
    assert_eq!(flags, 6);
}

#[test]
fn an_encoded_body_is_one_part_whatever_reads_it() {
    let body = |start: usize, end: usize| Coded {
        start,
        end,
        field: "root/body".into(),
    };
    let encoded = |start: usize, end: usize| Part {
        inside: Inside::Encoded,
        ..part(start, end, None)
    };
    // A length, a body under a layer that no leaf pays, and a number.
    let leaves = [leaf(0, 2, "len", "u2le"), leaf(8, 9, "n", "u1")];
    assert_eq!(
        parts(9, &leaves, &[body(2, 8)]),
        [part(0, 2, Some(0)), encoded(2, 8), part(8, 9, Some(1))]
    );
    // Without the body, the same bytes are bytes that nothing reads.
    assert_eq!(parts(9, &leaves, &[])[1], part(2, 8, None));
    // A leaf that covers bytes of the body does not cut it, and two
    // bodies that touch are two fields.
    let leaves = [leaf(0, 4, "a", "bytes"), leaf(5, 9, "b", "bytes")];
    assert_eq!(
        parts(9, &leaves, &[body(2, 5), body(5, 7)]),
        [
            part(0, 2, Some(0)),
            encoded(2, 5),
            encoded(5, 7),
            part(7, 9, Some(1))
        ]
    );
    // A body that ends after the file is cut at its end.
    assert_eq!(
        parts(4, &[], &[body(1, 9)]),
        [part(0, 1, None), encoded(1, 4)]
    );
}

#[test]
fn the_encoded_bodies_of_a_file_are_the_bytes_that_were_decoded() {
    // Two bytes, then a body under a process in the bytes that are left.
    let body = |size: &str| {
        let mut body = sized(named("body", What::Bytes), size);
        body.process = Some(Process::Xor(expr("1")));
        let library = Library::alone(ty("root", vec![constant("magic", b"ab"), body]));
        parser(&library).unwrap()
    };
    let coded = encoded(&body("3"), b"abxyz");
    assert_eq!(coded.len(), 1);
    assert_eq!((coded[0].start, coded[0].end), (2, 5));
    assert_eq!(coded[0].field, "root/body");
    // A body of no byte is no run of bytes of the file.
    assert_eq!(encoded(&body("0"), b"ab"), []);
    // Nor is there one in a file that is not read, or under a description
    // that decodes nothing.
    assert_eq!(encoded(&body("3"), b"abx"), []);
    let plain = Library::alone(ty("root", vec![constant("magic", b"ab")]));
    assert_eq!(encoded(&parser(&plain).unwrap(), b"ab"), []);
}

#[test]
fn the_kind_of_a_field_is_what_the_truth_says_it_is() {
    let kinds = [
        ("constant", Kind::Constant),
        ("text", Kind::Text),
        ("bytes", Kind::Bytes),
        ("gap", Kind::Bytes),
        ("b1", Kind::Bits),
        ("b13", Kind::Bits),
        ("u1", Kind::Number),
        ("s8be", Kind::Number),
        ("f4le", Kind::Number),
        ("array of u2le", Kind::Number),
        ("array of nothing", Kind::Bytes),
        ("b", Kind::Bytes),
        ("b1x", Kind::Bytes),
        ("structure", Kind::Bytes),
    ];
    for (what, kind) in kinds {
        assert_eq!(Kind::of(what), kind, "{what}");
    }
}

#[test]
fn a_field_of_which_nothing_is_said_is_a_magic_padding_or_a_payload() {
    let format = families::format(Family::Sized, 1, 0x131).unwrap();
    // Nothing was said of these fields: what they are tells what they are
    // for.
    assert_eq!(
        format.role(&leaf(0, 2, "other/field", "constant")),
        Role::Magic
    );
    assert_eq!(format.role(&leaf(0, 2, "", "gap")), Role::Padding);
    assert_eq!(
        format.role(&leaf(0, 2, "other/field", "u2le")),
        Role::Payload
    );
    assert_eq!(
        format.role(&leaf(0, 2, "other/field", "bytes")),
        Role::Payload
    );
    // What was said of a field holds whatever it is.
    let (path, role) = format.roles.iter().next().unwrap();
    assert_eq!(format.role(&leaf(0, 2, path, "constant")), *role);
    assert_eq!(format.role(&leaf(0, 2, path, "bytes")), *role);
    // A file has no bytes that no field reads here, and labels say so of
    // bytes that no leaf covers.
    let labels = format.labels(&[0; 4], &[leaf(1, 3, "other/field", "u2le")]);
    let roles: Vec<Role> = labels.iter().map(|label| label.role).collect();
    assert_eq!(roles, [Role::Padding, Role::Payload, Role::Padding]);
    assert_eq!(labels[0].field, "");
}

#[test]
fn the_types_that_a_composite_is_given_are_no_part_of_the_path_of_a_field() {
    assert_eq!(plain_path("list<a::b>/count"), "list/count");
    assert_eq!(plain_path("list<pair<u1>>/count"), "list/count");
    assert_eq!(plain_path("a::b/count"), "a::b/count");
}

#[test]
fn labels_are_written_one_a_line() {
    let labels = [
        Label {
            start: 0,
            end: 4,
            field: "a/magic".into(),
            kind: Kind::Constant,
            role: Role::Magic,
        },
        Label {
            start: 4,
            end: 6,
            field: String::new(),
            kind: Kind::Bytes,
            role: Role::Padding,
        },
    ];
    assert_eq!(
        written(&labels),
        "0\t4\ta/magic\tconstant\tmagic\n4\t6\t\tbytes\tpadding\n"
    );
}

#[tag(slow)]
#[test]
fn a_body_under_a_process_or_a_layer_is_labelled_encoded_and_not_padding() {
    let mut with_body = Vec::new();
    for entry in DEVELOPMENT.iter() {
        let format = entry.format().unwrap();
        let layered = matches!(entry.family, Family::Processed | Family::Layered);
        let mut bodies = 0;
        for file in files(&format, 12) {
            let labels = format.labels(&file.bytes, &file.leaves);
            let coded = encoded(format.reader(), &file.bytes);
            let of_body = |label: &&Label| label.kind == Kind::Encoded;
            let found: Vec<&Label> = labels.iter().filter(of_body).collect();
            // One label for each body, with its field, and a payload.
            assert_eq!(found.len(), coded.len(), "{}", format.name);
            for (label, body) in found.iter().zip(&coded) {
                assert_eq!((label.start, label.end), (body.start, body.end));
                assert_eq!(label.field, body.field);
                assert!(label.field.starts_with(&format.name), "{label:?}");
                assert_eq!(label.role, Role::Payload, "{label:?}");
            }
            // No leaf of the truth is told of the bytes of a body.
            for leaf in &file.leaves {
                let (start, end) = (leaf.start as usize, leaf.end as usize);
                let apart = |body: &Coded| end <= body.start || body.end <= start;
                assert!(coded.iter().all(apart) || leaf.what == "gap", "{leaf:?}");
            }
            if layered {
                // The body is there, a number before it says its size, and
                // at levels 1 and 2 nothing in the file is padding.
                assert!(!found.is_empty(), "{}", format.name);
                for body in &found {
                    let before = labels.iter().find(|label| label.end == body.start);
                    assert_eq!(before.map(|label| label.role), Some(Role::Length));
                }
                let padded = labels.iter().any(|label| label.role == Role::Padding);
                assert!(entry.level == 3 || !padded, "{}", format.name);
            }
            bodies += found.len();
        }
        if bodies > 0 {
            with_body.push(format.name.clone());
        }
    }
    // The formats that have one: every processed and layered format, and
    // those that hold a piece of one of them.
    let with = |family: &str| {
        let of_family = with_body.iter().filter(|name| name.starts_with(family));
        of_family.count()
    };
    assert_eq!((with("processed"), with("layered")), (3, 3));
    assert!(with_body.len() > 6, "{with_body:?}");
}

fn files(format: &Format, count: usize) -> Vec<Made> {
    let files = format.files(count, NonZero::new(2).unwrap());
    let files = files.into_iter().enumerate();
    files
        .map(|(index, file)| file.unwrap_or_else(|why| panic!("{} {index}: {why}", format.name)))
        .collect()
}

#[tag(slow)]
#[test]
fn every_byte_has_one_label_and_the_boundaries_are_those_of_the_truth() {
    for entry in DEVELOPMENT {
        let format = entry.format().unwrap();
        for (index, file) in files(&format, 12).iter().enumerate() {
            let about = format!("{} {index}", format.name);
            let labels = format.labels(&file.bytes, &file.leaves);
            // Labels follow one another from the first byte to the last.
            let mut at = 0;
            for label in &labels {
                assert_eq!(label.start, at, "{about}");
                assert!(label.end > label.start, "{about}");
                at = label.end;
            }
            assert_eq!(at, file.bytes.len(), "{about}");
            // Where a label starts or ends, a leaf of the truth does, or
            // a body that the truth decodes.
            let coded = encoded(format.reader(), &file.bytes);
            let of_bodies = coded.iter().flat_map(|body| [body.start, body.end]);
            let ends: BTreeSet<usize> = (file.leaves.iter())
                .flat_map(|leaf| [leaf.start as usize, leaf.end as usize])
                .chain(of_bodies)
                .collect();
            for label in &labels {
                assert!(ends.contains(&label.start), "{about}: {label:?}");
                assert!(ends.contains(&label.end), "{about}: {label:?}");
            }
            // A leaf that no other covers is one label, with its field and
            // its kind.
            let alone = |leaf: &&Leaf| {
                let others = file.leaves.iter().filter(|other| {
                    other.start < leaf.end && leaf.start < other.end && other.end > other.start
                });
                leaf.end > leaf.start && others.count() == 1
            };
            for leaf in file.leaves.iter().filter(alone) {
                let (start, end) = (leaf.start as usize, leaf.end as usize);
                let label = labels
                    .iter()
                    .find(|label| label.start <= start && start < label.end);
                let label = label.unwrap_or_else(|| panic!("{about}: {leaf:?}"));
                // The numbers of an array are one label, of the field
                // that they all are of, and bit fields that share bytes
                // with others are not alone.
                if (label.start, label.end) != (start, end) && label.kind == Kind::Number {
                    assert!(label.end >= end && label.field == leaf.path, "{about}");
                    assert_eq!((start - label.start) % (end - start), 0, "{about}");
                    assert_eq!(label.kind, Kind::of(&leaf.what), "{about}");
                    continue;
                }
                assert_eq!(label.start, start, "{about}: {leaf:?}");
                // Bytes that no leaf paid and that the truth decodes are
                // an encoded body, which another test holds: what ends
                // the body, when something does, is a label after it.
                if leaf.what == "gap" && label.kind == Kind::Encoded {
                    assert!(label.end <= leaf.end as usize, "{about}: {leaf:?}");
                    continue;
                }
                assert_eq!(label.end, leaf.end as usize, "{about}: {leaf:?}");
                assert_eq!(label.field, leaf.path, "{about}");
                assert_eq!(label.kind, Kind::of(&leaf.what), "{about}");
                assert_eq!(label.role, format.role(leaf), "{about}");
            }
        }
    }
}

#[tag(slow)]
#[test]
fn a_constant_is_a_magic_and_never_a_tag() {
    let mut constants = 0;
    for entry in DEVELOPMENT {
        let format = entry.format().unwrap();
        for file in files(&format, 6) {
            for label in format.labels(&file.bytes, &file.leaves) {
                // A tag chooses among several values: what is the same in
                // every file chooses nothing, and a wrong file that has
                // another value there is a constant that was changed.
                let about = format!("{}: {label:?}", format.name);
                if label.kind == Kind::Constant {
                    assert_eq!(label.role, Role::Magic, "{about}");
                    constants += 1;
                }
                assert!(label.role != Role::Tag || label.kind != Kind::Constant);
            }
        }
    }
    assert!(constants > 300, "{constants} constants");
}

#[tag(slow)]
#[test]
fn what_a_family_draws_has_its_role_in_the_files() {
    let roles = [
        (Family::Plain, Role::Magic),
        (Family::Plain, Role::Payload),
        (Family::Sized, Role::Length),
        (Family::Counted, Role::Count),
        (Family::Tagged, Role::Tag),
        (Family::Tagged, Role::Length),
        (Family::Switched, Role::Tag),
        (Family::Optional, Role::Flag),
        (Family::Pointed, Role::Offset),
        (Family::Pointed, Role::Length),
        (Family::Checked, Role::Checksum),
        (Family::Processed, Role::Length),
        (Family::Layered, Role::Length),
        (Family::Shared, Role::Count),
        (Family::Shared, Role::Length),
        (Family::Ordered, Role::Flag),
        (Family::Mixed, Role::Length),
    ];
    for entry in DEVELOPMENT.iter().filter(|entry| entry.level < 3) {
        let format = entry.format().unwrap();
        let mut found = BTreeSet::new();
        for file in files(&format, 12) {
            let labels = format.labels(&file.bytes, &file.leaves);
            found.extend(labels.into_iter().map(|label| label.role));
        }
        for (_, role) in roles.iter().filter(|(family, _)| *family == entry.family) {
            let (name, role) = (&format.name, role.name());
            if (entry.family, entry.level) == (Family::Mixed, 2) && role == "length" {
                continue;
            }
            assert!(found.iter().any(|one| one.name() == role), "{name}: {role}");
        }
    }
}

#[tag(slow)]
#[test]
fn a_field_that_is_said_to_be_for_something_is_a_field_of_the_truth() {
    for entry in DEVELOPMENT {
        let format = entry.format().unwrap();
        let fields: BTreeSet<String> = (format.reader().lowered().plan.fields.iter())
            .map(|path| plain_path(path))
            .collect();
        for path in format.roles.keys() {
            assert!(fields.contains(path), "{}: {path}", format.name);
        }
        for (says, field, of) in &format.relations {
            let about = format!("{}: {field} says the {} of {of}", format.name, says.name());
            assert!(fields.contains(field), "{about}");
            assert!(fields.contains(of), "{about}");
        }
    }
}

/// What tells a file from another: the fields that it has, and the bytes of
/// those that are a tag or a flag.
fn marks(format: &Format, file: &Made) -> BTreeSet<(String, Vec<u8>)> {
    let mut marks = BTreeSet::new();
    for leaf in &file.leaves {
        marks.insert((leaf.path.clone(), Vec::new()));
        if matches!(format.role(leaf), Role::Tag | Role::Flag) {
            let bytes = &file.bytes[leaf.start as usize..leaf.end as usize];
            marks.insert((leaf.path.clone(), bytes.to_vec()));
        }
    }
    marks
}

#[tag(slow)]
#[test]
fn what_is_rare_is_in_a_file_seen_and_a_file_held_and_in_none_of_the_first_twenty() {
    let mut formats = 0;
    for entry in DEVELOPMENT {
        let format = entry.format().unwrap();
        if format.rare.is_empty() {
            continue;
        }
        formats += 1;
        let files = files(&format, SEEN + HELD);
        let rare: Vec<usize> = (0..files.len()).filter(|at| format.is_rare(*at)).collect();
        assert!(rare.iter().all(|at| *at >= NEVER_RARE), "{}", format.name);
        assert!(rare.iter().any(|at| *at < SEEN), "{}", format.name);
        assert!(rare.iter().any(|at| *at >= SEEN), "{}", format.name);
        assert!(rare.len() <= 15, "{}: {rare:?}", format.name);
        // Something is in every file that has what is rare and in no other.
        let mut only = marks(&format, &files[rare[0]]);
        for (at, file) in files.iter().enumerate() {
            let marks = marks(&format, file);
            match format.is_rare(at) {
                true => only.retain(|mark| marks.contains(mark)),
                false => only.retain(|mark| !marks.contains(mark)),
            }
        }
        assert!(!only.is_empty(), "{}: {:?}", format.name, format.rare);
    }
    assert!(formats >= 8, "{formats} formats with something rare");
    // A format without anything rare says so.
    let plain = families::format(Family::Plain, 1, 1).unwrap();
    assert!(plain.rare.is_empty());
}
