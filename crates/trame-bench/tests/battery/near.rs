//! The descriptions that are one change away from a truth.

use std::collections::BTreeSet;
use std::num::NonZero;

use trame_bench::battery::format::{found, parser, read};
use trame_bench::battery::near::{Change, MOST, Neighbour, Seen, VALUES, neighbours};
use trame_bench::battery::say::*;
use trame_bench::battery::table::DEVELOPMENT;
use trame_core::expr::Expr;
use trame_core::model::{Attr, Endian, Library, Number, Type, Valid, What};
use trame_core::prim::{Kind, Order};
use trame_testing::tag;

fn text(id: &str, size: &str) -> Attr {
    let what = What::Str {
        encoding: Some("ASCII".into()),
        zero_ended: false,
    };
    sized(named(id, what), size)
}

fn bits(id: &str, width: u8) -> Attr {
    let order = Some(Order::Big);
    named(id, What::Bits { width, order })
}

/// What a truth of these fields becomes by a change, each as the field it
/// is made at and the fields that are there then.
fn made(truth: &Library, seen: &Seen, change: Change) -> Vec<(String, Vec<Attr>)> {
    let (all, more) = neighbours(truth, seen);
    assert_eq!(more, 0);
    let of = all.into_iter().filter(|one| one.change == change);
    of.map(|one| (one.at, one.library.roots[0].seq.clone()))
        .collect()
}

/// The same of one type alone, with nothing seen.
fn of(seq: Vec<Attr>, change: Change) -> Vec<(String, Vec<Attr>)> {
    made(&Library::alone(ty("t", seq)), &Seen::new(), change)
}

fn at(place: &str, seq: Vec<Attr>) -> (String, Vec<Attr>) {
    (format!("t/{place}"), seq)
}

#[test]
fn two_fields_that_follow_one_another_are_made_one() {
    let seq = vec![
        constant("a", b"AB"),
        constant("b", b"C"),
        num("n", "u2le"),
        text("s", "3"),
        text("t", "n"),
        bytes("d", "n"),
        to_end(named("e", What::Bytes)),
    ];
    let with = |index: usize, one: Attr| {
        let mut seq = seq.clone();
        seq.splice(index..index + 2, [one]);
        seq
    };
    let expected = [
        at("a", with(0, constant("a", b"ABC"))),
        at("b", with(1, bytes("b", "3"))),
        at("n", with(2, bytes("n", "5"))),
        at("s", with(3, text("s", "n + 3"))),
        at("t", with(4, bytes("t", "n + n"))),
        at("d", with(5, to_end(named("d", What::Bytes)))),
    ];
    assert_eq!(of(seq, Change::Joined), expected);
    // Bits with bits, and not with bytes; and not two fields of which one
    // is there when the other is not.
    let seq = vec![
        bits("x", 3),
        bits("y", 5),
        num("n", "u1"),
        when(num("m", "u1"), "n > 1"),
    ];
    let one = vec![bits("x", 8), seq[2].clone(), seq[3].clone()];
    assert_eq!(of(seq, Change::Joined), [at("x", one)]);
}

#[test]
fn a_field_is_cut_in_two() {
    let cut = |attr: Attr| -> Vec<Vec<Attr>> {
        of(vec![attr], Change::Cut)
            .into_iter()
            .map(|(_, seq)| seq)
            .collect()
    };
    // A number in numbers of its own order, and in bytes where there is no
    // such number.
    let expected = [
        vec![num("n", "u1"), bytes("n_2", "3")],
        vec![num("n", "u2be"), num("n_2", "u2be")],
        vec![bytes("n", "3"), num("n_2", "u1")],
    ];
    assert_eq!(cut(num("n", "u4be")), expected);
    assert_eq!(cut(num("n", "u1")), Vec::<Vec<Attr>>::new());
    let expected = [
        [constant("c", b"A"), constant("c_2", b"BC")],
        [constant("c", b"AB"), constant("c_2", b"C")],
    ];
    assert_eq!(cut(constant("c", b"ABC")), expected);
    // A long one in three places only.
    let expected = [("1", "19"), ("10", "10"), ("19", "1")];
    let expected = expected.map(|(one, two)| [text("s", one), text("s_2", two)]);
    assert_eq!(cut(text("s", "20")), expected);
    let to_end = |id: &str| to_end(named(id, What::Bytes));
    assert_eq!(cut(to_end("d")), [[bytes("d", "1"), to_end("d_2")]]);
    assert_eq!(cut(bits("b", 5)), [[bits("b", 2), bits("b_2", 3)]]);
    let seq = vec![num("n", "u1"), bytes("d", "n")];
    let expected = vec![num("n", "u1"), bytes("d", "1"), bytes("d_2", "n - 1")];
    assert_eq!(of(seq, Change::Cut), [at("d", expected)]);
}

#[test]
fn a_boundary_is_moved_by_one() {
    let moved = |one: Attr, two: Attr| -> Vec<Vec<Attr>> {
        let made = of(vec![one, two], Change::Moved);
        made.into_iter().map(|(_, seq)| seq).collect()
    };
    let expected = [
        [bytes("n", "3"), num("m", "u1")],
        [num("n", "u1"), bytes("m", "3")],
    ];
    assert_eq!(moved(num("n", "u2le"), num("m", "u2le")), expected);
    // Between constants, the bytes stay constant; a constant is not made
    // longer by a byte that nobody said is one.
    let expected = [
        [constant("a", b"ABC"), constant("b", b"D")],
        [constant("a", b"A"), constant("b", b"BCD")],
    ];
    assert_eq!(moved(constant("a", b"AB"), constant("b", b"CD")), expected);
    let expected = [[constant("a", b"A"), bytes("b", "3")]];
    assert_eq!(moved(constant("a", b"AB"), bytes("b", "2")), expected);
    // Nothing is left of a field of one byte.
    let expected = [[bytes("n", "2"), bytes("d", "3")]];
    assert_eq!(moved(num("n", "u1"), bytes("d", "4")), expected);
    let expected = [[bits("x", 4), bits("y", 4)], [bits("x", 2), bits("y", 6)]];
    assert_eq!(moved(bits("x", 3), bits("y", 5)), expected);
    let none = Vec::<Vec<Attr>>::new();
    assert_eq!(moved(bits("x", 8), bytes("y", "2")), none);
}

#[test]
fn a_constant_is_shortened_or_is_plain_bytes() {
    let seq = || vec![constant("c", b"ABC"), num("n", "u1")];
    let expected = [
        at(
            "c",
            vec![constant("c", b"AB"), bytes("c_2", "1"), num("n", "u1")],
        ),
        at(
            "c",
            vec![bytes("c_2", "1"), constant("c", b"BC"), num("n", "u1")],
        ),
    ];
    assert_eq!(of(seq(), Change::Shortened), expected);
    let plain = at("c", vec![bytes("c", "3"), num("n", "u1")]);
    assert_eq!(of(seq(), Change::Plain), [plain]);
    // One of a byte is not shortened to nothing.
    assert_eq!(of(vec![constant("c", b"A")], Change::Shortened), []);
}

#[test]
fn what_was_seen_is_taken_for_all_that_there_is() {
    let leaves = |all: &[&[u8]]| {
        all.iter()
            .map(|leaf| leaf.to_vec())
            .collect::<BTreeSet<_>>()
    };
    let one_of = |values: &[i128]| {
        let all: Vec<Expr> = values.iter().map(|value| Expr::Int(*value)).collect();
        match &all[..] {
            [one] => Valid {
                eq: Some(one.clone()),
                ..Valid::default()
            },
            _ => Valid {
                any_of: all,
                ..Valid::default()
            },
        }
    };
    let valid = |attr: Attr, valid: Valid| Attr {
        valid: Some(valid),
        ..attr
    };
    let seq = vec![
        num("n", "u2le"),
        num("m", "s2be"),
        times(num("r", "u1"), "3"),
        bytes("d", "9"),
    ];
    let truth = Library::alone(ty("t", seq.clone()));
    let mut seen = Seen::new();
    seen.insert("t/n".into(), leaves(&[&[1, 2], &[0, 1]]));
    seen.insert("t/m".into(), leaves(&[&[0xff, 0xfe]]));
    // Numbers in a row are one leaf, and a value each.
    seen.insert("t/r".into(), leaves(&[&[4, 5, 4], &[5, 6, 6]]));
    // Too long to be a value of a list.
    seen.insert("t/d".into(), leaves(&[&[0; 9]]));
    let with = |index: usize, values: &[i128]| {
        let mut all = seq.clone();
        all[index] = valid(all[index].clone(), one_of(values));
        all
    };
    let expected = [
        at("n", with(0, &[0x100, 0x201])),
        at("m", with(1, &[-2])),
        at("r", with(2, &[4, 5, 6])),
    ];
    assert_eq!(made(&truth, &seen, Change::Accident), expected);
    // More values than a list has; and one that is said of already.
    let many = (0..=VALUES as u16).map(|value| value.to_le_bytes().to_vec());
    seen.insert("t/n".into(), many.collect());
    let all = made(&truth, &seen, Change::Accident);
    assert!(all.iter().all(|(at, _)| at != "t/n"));
    let said = Library::alone(ty("t", vec![valid(num("m", "s2be"), one_of(&[-2]))]));
    assert_eq!(made(&said, &seen, Change::Accident), []);
    let expected = at("m", vec![num("m", "s2be")]);
    assert_eq!(made(&said, &seen, Change::Unchecked), [expected]);
}

#[test]
fn what_says_how_far_a_field_goes_is_dropped_for_bytes_to_the_end() {
    let rest = |id: &str| to_end(named(id, What::Bytes));
    for (attr, change) in [
        (bytes("d", "n"), Change::Unsized),
        (ended("d", 0), Change::Unended),
        (times(num("d", "u2le"), "n"), Change::Uncounted),
        (all(num("d", "u2le")), Change::Unrepeated),
        (until(num("d", "u1"), "_ == 0"), Change::Unrepeated),
    ] {
        // And so is what follows it.
        let seq = vec![num("n", "u1"), attr, num("last", "u1")];
        let expected = at("d", vec![num("n", "u1"), rest("d")]);
        let dropped = [
            Change::Unsized,
            Change::Unended,
            Change::Uncounted,
            Change::Unrepeated,
        ];
        for one in dropped {
            let is: &[_] = if one == change {
                std::slice::from_ref(&expected)
            } else {
                &[]
            };
            assert_eq!(of(seq.clone(), one), is, "{change:?} by {one:?}");
        }
    }
    // A size that is the same in every file is no length.
    assert_eq!(
        of(vec![bytes("d", "4"), num("n", "u1")], Change::Unsized),
        []
    );
}

#[test]
fn a_number_is_read_in_the_other_order_and_in_another_width() {
    let seq = |ty: &str| vec![num("n", ty), bytes("d", "3")];
    assert_eq!(of(seq("u2le"), Change::Order), [at("n", seq("u2be"))]);
    assert_eq!(of(seq("s4be"), Change::Order), [at("n", seq("s4le"))]);
    assert_eq!(of(seq("u1"), Change::Order), []);
    // The half that is kept is the one of the small values.
    let expected = [
        at(
            "n",
            vec![num("n", "u1"), bytes("n_2", "1"), bytes("d", "3")],
        ),
        at("n", vec![num("n", "u4le"), bytes("d", "1")]),
    ];
    assert_eq!(of(seq("u2le"), Change::Width), expected);
    let expected = [at(
        "n",
        vec![bytes("n_2", "2"), num("n", "u2be"), bytes("d", "3")],
    )];
    assert_eq!(of(seq("u4be"), Change::Width), expected);
    // One of a byte is made wider in each order, and all of the next field
    // is taken when that is all there is of it.
    let expected = ["u2le", "u2be"].map(|ty| at("n", vec![num("n", ty)]));
    assert_eq!(
        of(vec![num("n", "u1"), bytes("d", "1")], Change::Width),
        expected
    );
    // In a row, as many bytes are read.
    let row = |ty: &str, count: &str| vec![times(num("n", ty), count)];
    let expected = [at("n", row("u1", "6 * 2")), at("n", row("u4le", "3"))];
    assert_eq!(of(row("u2le", "6"), Change::Width), expected);
    assert_eq!(
        of(row("u2le", "5"), Change::Width),
        [at("n", row("u1", "5 * 2"))]
    );
    // The order that the type says is the one that is turned.
    let what = What::Number(Number::Default {
        kind: Kind::Unsigned,
        bytes: 2,
    });
    let around = Type {
        endian: Some(Endian::Fixed(Order::Big)),
        ..ty("t", vec![named("n", what)])
    };
    let made = made(&Library::alone(around), &Seen::new(), Change::Order);
    assert_eq!(made, [at("n", vec![num("n", "u2le")])]);
}

/// A truth of records that repeat, after a field.
fn records(repeat: impl Fn(Attr) -> Attr) -> Library {
    let record = ty(
        "rec",
        vec![num("tag", "u1"), num("v", "u2le"), num("w", "u1")],
    );
    let root = Type {
        types: vec![record],
        ..ty("t", vec![num("n", "u1"), repeat(user("rows", "rec"))])
    };
    Library::alone(root)
}

fn turned(truth: &Library) -> Library {
    let (all, _) = neighbours(truth, &Seen::new());
    let mut of = all.into_iter().filter(|one| one.change == Change::Turned);
    let one = of.next().unwrap();
    assert_eq!((one.at.as_str(), of.count()), ("t/rows", 0));
    one.library
}

#[test]
fn a_record_is_turned_by_one_field_and_reads_the_same_files() {
    let file = [2, 1, 2, 3, 4, 5, 6, 7, 8];
    let leaves = |library: &Library, file: &[u8]| -> Vec<(u64, u64, String)> {
        let leaves = read(&parser(library).unwrap(), file).unwrap();
        leaves
            .into_iter()
            .map(|leaf| (leaf.start, leaf.end, leaf.path))
            .collect()
    };
    // Each time round starts at the second field, and ends with the first
    // of the next record.
    let to_end = turned(&records(all));
    let path = |path: &str| path.to_string();
    let round = |start: u64| {
        [
            (start, start + 2, path("t::rec_turned/v")),
            (start + 2, start + 3, path("t::rec_turned/w")),
        ]
    };
    let mut expected = vec![(0, 1, path("t/n")), (1, 2, path("t/first_tag"))];
    expected.extend(round(2));
    expected.push((5, 6, path("t::rec_turned/tag")));
    expected.extend(round(6));
    assert_eq!(leaves(&to_end, &file), expected);
    // By a count, the last has no first field after it.
    let counted = turned(&records(|rows| times(rows, "n")));
    let last = leaves(&counted, &file).pop().unwrap();
    assert_eq!(last, (8, 9, path("t::rec_end/w")));
    // A record of one field has nothing to be turned.
    let mut one = records(all);
    one.roots[0].types[0].seq.truncate(1);
    let (made, _) = neighbours(&one, &Seen::new());
    assert!(made.iter().all(|one| one.change != Change::Turned));
}

#[test]
fn a_type_inside_another_is_changed_where_it_is() {
    let truth = records(all);
    let (made, _) = neighbours(&truth, &Seen::new());
    let order: Vec<&Neighbour> = made
        .iter()
        .filter(|one| one.change == Change::Order)
        .collect();
    assert_eq!(order.len(), 1);
    assert_eq!(order[0].at, "t::rec/v");
    let mut expected = truth.clone();
    expected.roots[0].types[0].seq[1] = num("v", "u2be");
    assert_eq!(order[0].library, expected);
}

#[test]
fn a_long_truth_has_no_more_of_a_kind_than_the_limit() {
    // Eight boundaries that are moved for each that is kept: at even steps,
    // all of them would be moved the same way.
    let fields = 4 * MOST + 1;
    let seq = (0..fields)
        .map(|index| num(&format!("n{index}"), "u2le"))
        .collect();
    let truth = Library::alone(ty("t", seq));
    let (made, more) = neighbours(&truth, &Seen::new());
    let of = |change: Change| made.iter().filter(move |one| one.change == change);
    for change in [
        Change::Joined,
        Change::Cut,
        Change::Moved,
        Change::Order,
        Change::Width,
    ] {
        assert_eq!(of(change).count(), MOST, "{change:?}");
    }
    // Drawn over all of it, in its order, none twice, and the same each
    // time.
    let place = |one: &Neighbour| one.at["t/n".len()..].parse::<usize>().unwrap();
    let at: Vec<usize> = of(Change::Order).map(place).collect();
    assert!(at.windows(2).all(|two| two[0] < two[1]), "{at:?}");
    assert!(
        at[0] < fields / 4 && at[MOST - 1] >= 3 * fields / 4,
        "{at:?}"
    );
    assert_eq!(neighbours(&truth, &Seen::new()), (made.clone(), more));
    // A boundary is moved both ways, and not at the same places as another
    // change is made.
    let longer = |one: &&Neighbour| {
        let first = &one.library.roots[0].seq[place(one)];
        first.extent == sized(bytes("n", "3"), "3").extent
    };
    let further = of(Change::Moved).filter(longer).count();
    assert!(further > 0 && further < MOST, "{further} of {MOST}");
    assert_ne!(at, of(Change::Joined).map(place).collect::<Vec<_>>());
    // Of two in a row one is joined, two are moved, and the first is
    // widened; each is cut, turned to the other order and halved.
    assert_eq!(made.len() + more, 4 * (fields - 1) + 3 * fields);
}

/// Whatever a truth is made of: each neighbour is not the truth, is changed
/// by a kind that has a name of its own, and the same are made each time.
/// The first format of each family.
#[tag(slow)]
#[test]
fn every_truth_has_neighbours_and_none_is_the_truth() {
    let names: BTreeSet<&str> = Change::ALL.iter().map(|change| change.name()).collect();
    assert_eq!(names.len(), Change::ALL.len());
    let mut reads = BTreeSet::new();
    let mut families = BTreeSet::new();
    for entry in DEVELOPMENT {
        if !families.insert(entry.family) {
            continue;
        }
        let format = entry.format().unwrap();
        let files = format.files(3, NonZero::new(2).unwrap());
        let files: Vec<Vec<u8>> = files.into_iter().map(|file| file.unwrap().bytes).collect();
        let mut seen = Seen::new();
        for file in &files {
            for leaf in read(format.reader(), file).unwrap() {
                let bytes = file[leaf.start as usize..leaf.end as usize].to_vec();
                seen.entry(leaf.path).or_default().insert(bytes);
            }
        }
        let (made, more) = neighbours(&format.truth, &seen);
        assert!(!made.is_empty(), "{}", format.name);
        assert_eq!((made.clone(), more), neighbours(&format.truth, &seen));
        for one in &made {
            assert_ne!(one.library, format.truth, "{}: {}", format.name, one.at);
            let Ok(with) = parser(&one.library) else {
                continue;
            };
            if files.iter().all(|file| found(&with, file).is_ok()) {
                reads.insert(one.change);
            }
        }
    }
    // Each kind has one at least that reads the files of a format.
    let none: Vec<&Change> = Change::ALL
        .iter()
        .filter(|one| !reads.contains(one))
        .collect();
    assert!(none.is_empty(), "{none:?}");
}
