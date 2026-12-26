//! What is known of each byte: one label a byte, boundaries that are those
//! of the truth, what a field is for, and what is rare.

use std::collections::BTreeSet;
use std::num::NonZero;

use trame_bench::battery::families::{self, Family};
use trame_bench::battery::format::{Format, HELD, Made, NEVER_RARE, SEEN};
use trame_bench::battery::labels::{Kind, Label, Part, parts, plain_path, written};
use trame_bench::battery::piece::Role;
use trame_bench::battery::table::DEVELOPMENT;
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
    Part { start, end, leaf }
}

#[test]
fn a_byte_is_of_the_first_leaf_that_covers_it() {
    // Leaves one after the other.
    let leaves = [leaf(0, 2, "a", "u2le"), leaf(2, 5, "b", "bytes")];
    assert_eq!(
        parts(5, &leaves),
        [part(0, 2, Some(0)), part(2, 5, Some(1))]
    );
    // Two leaves of the same bytes, as bit fields are: the first has them.
    let leaves = [
        leaf(0, 1, "a", "b3"),
        leaf(0, 1, "b", "b5"),
        leaf(1, 2, "c", "u1"),
    ];
    assert_eq!(
        parts(2, &leaves),
        [part(0, 1, Some(0)), part(1, 2, Some(2))]
    );
    // Bytes read at a position, then again in sequence with others around
    // them: the later leaf has only what the first left, in two parts.
    let leaves = [leaf(2, 4, "body", "bytes"), leaf(1, 6, "heap", "bytes")];
    assert_eq!(
        parts(6, &leaves),
        [
            part(0, 1, None),
            part(1, 2, Some(1)),
            part(2, 4, Some(0)),
            part(4, 6, Some(1))
        ]
    );
    // The same field read twice is two parts, and a leaf of no byte is none.
    let leaves = [
        leaf(0, 1, "a", "u1"),
        leaf(1, 1, "none", "bytes"),
        leaf(1, 2, "a", "u1"),
    ];
    assert_eq!(
        parts(2, &leaves),
        [part(0, 1, Some(0)), part(1, 2, Some(2))]
    );
    // A leaf that ends after the file is cut at its end, and no leaf at all
    // is one part of bytes that nothing reads.
    assert_eq!(
        parts(2, &[leaf(1, 9, "a", "bytes")])[1],
        part(1, 2, Some(0))
    );
    assert_eq!(parts(3, &[]), [part(0, 3, None)]);
    assert_eq!(parts(0, &[]), []);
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
    let labels = format.labels(4, &[leaf(1, 3, "other/field", "u2le")]);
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
            let labels = format.labels(file.bytes.len(), &file.leaves);
            // Labels follow one another from the first byte to the last.
            let mut at = 0;
            for label in &labels {
                assert_eq!(label.start, at, "{about}");
                assert!(label.end > label.start, "{about}");
                at = label.end;
            }
            assert_eq!(at, file.bytes.len(), "{about}");
            // Where a label starts or ends, a leaf of the truth does.
            let ends: BTreeSet<usize> = (file.leaves.iter())
                .flat_map(|leaf| [leaf.start as usize, leaf.end as usize])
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
                let label = labels
                    .iter()
                    .find(|label| label.start == leaf.start as usize);
                let label = label.unwrap_or_else(|| panic!("{about}: {leaf:?}"));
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
            let labels = format.labels(file.bytes.len(), &file.leaves);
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
