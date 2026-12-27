//! Files that are almost of a format, and files that are of no format.

use std::collections::BTreeSet;
use std::num::NonZero;

use trame_bench::battery::families::{self, Family};
use trame_bench::battery::format::{Fault, Format, MAX_FILE, Made, accepted, read, refused};
use trame_bench::battery::labels::Kind;
use trame_bench::battery::none;
use trame_bench::battery::piece::Role;
use trame_bench::battery::rng::Rng;
use trame_bench::battery::table::DEVELOPMENT;
use trame_bench::battery::wrong::{Sort, Tags, stepped};
use trame_codec::Codec;
use trame_core::prim::Order;
use trame_testing::tag;

fn files(format: &Format, count: usize) -> Vec<Made> {
    let files = format.files(count, NonZero::new(2).unwrap());
    files.into_iter().map(Result::unwrap).collect()
}

#[test]
fn a_number_is_stepped_in_its_bytes_and_in_its_order() {
    let step = |bytes: &[u8], order: Order, up: bool| {
        let mut bytes = bytes.to_vec();
        stepped(&mut bytes, order, up);
        bytes
    };
    assert_eq!(step(&[7], Order::Little, true), [8]);
    assert_eq!(step(&[7], Order::Little, false), [6]);
    assert_eq!(step(&[0xff, 0x00], Order::Little, true), [0x00, 0x01]);
    assert_eq!(step(&[0x00, 0xff], Order::Big, true), [0x01, 0x00]);
    assert_eq!(step(&[0x00, 0x01], Order::Little, false), [0xff, 0x00]);
    assert_eq!(step(&[0x01, 0x00], Order::Big, false), [0x00, 0xff]);
    // Past the last it is the first again, and before the first the last.
    assert_eq!(step(&[0xff, 0xff], Order::Big, true), [0, 0]);
    assert_eq!(step(&[0, 0, 0, 0], Order::Little, false), [0xff; 4]);
    assert_eq!(step(&[], Order::Little, true), [0u8; 0]);
}

/// The bytes that differ between a file and another of the same length.
fn differing(one: &[u8], other: &[u8]) -> Vec<usize> {
    assert_eq!(one.len(), other.len());
    (0..one.len()).filter(|at| one[*at] != other[*at]).collect()
}

/// The role and the kind of the leaf that a byte of a file is of.
fn about(format: &Format, file: &Made, at: usize) -> (Role, Kind) {
    let labels = format.labels(&file.bytes, &file.leaves);
    let label = labels
        .iter()
        .find(|label| label.start <= at && at < label.end);
    let label = label.unwrap();
    (label.role, label.kind)
}

#[test]
fn a_change_is_of_its_sort_and_is_one() {
    // A format with a constant, a length, a count and a checksum.
    let format = families::format(Family::Checked, 2, 0x1b2).unwrap();
    let files = files(&format, 6);
    let tags = Tags::new();
    let roles = [
        (Sort::Length, Role::Length),
        (Sort::Count, Role::Count),
        (Sort::Checksum, Role::Checksum),
    ];
    for (index, file) in files.iter().enumerate() {
        let mut rng = Rng::new(index as u64);
        for (sort, role) in roles {
            let changed = format.changed(sort, file, &tags, &mut rng);
            let (at, bytes) = changed.unwrap_or_else(|| panic!("{}: no {role:?}", format.name));
            let differ = differing(&file.bytes, &bytes);
            assert!(!differ.is_empty(), "{sort:?}");
            // All in one field, which is for what the sort says.
            for byte in &differ {
                assert_eq!(about(&format, file, *byte).0, role, "{sort:?}");
            }
            assert_eq!(about(&format, file, at).0, role);
            if sort == Sort::Checksum {
                assert_eq!(differ, [at]);
            }
        }
        let (at, bytes) = (format.changed(Sort::Cut, file, &tags, &mut rng)).unwrap();
        assert_eq!(bytes, file.bytes[..file.bytes.len() - 1]);
        assert_eq!(at, bytes.len());
        let (at, bytes) = (format.changed(Sort::Added, file, &tags, &mut rng)).unwrap();
        assert_eq!(bytes[..file.bytes.len()], file.bytes[..]);
        assert_eq!((at, bytes.len()), (file.bytes.len(), file.bytes.len() + 1));
        // It has no position: nothing of that sort is made.
        assert_eq!(format.changed(Sort::Position, file, &tags, &mut rng), None);
    }
}

#[test]
fn one_byte_of_a_constant_is_changed() {
    let format = families::format(Family::Plain, 1, 0x101).unwrap();
    for (index, file) in files(&format, 6).iter().enumerate() {
        let mut rng = Rng::new(index as u64);
        let (at, bytes) = (format.changed(Sort::Constant, file, &Tags::new(), &mut rng)).unwrap();
        assert_eq!(differing(&file.bytes, &bytes), [at]);
        assert_eq!(about(&format, file, at), (Role::Magic, Kind::Constant));
        assert!(format.refuses(&bytes));
        // It has nothing else that a change is made in.
        for sort in [Sort::Length, Sort::Count, Sort::Position, Sort::Checksum] {
            assert_eq!(format.changed(sort, file, &Tags::new(), &mut rng), None);
        }
    }
}

#[test]
fn a_position_is_one_more_or_one_less_and_some_are_refused() {
    let format = families::format(Family::Pointed, 2, 0x1a2).unwrap();
    let files = files(&format, 40);
    for (index, file) in files.iter().enumerate() {
        let mut rng = Rng::new(index as u64);
        let (at, bytes) = (format.changed(Sort::Position, file, &Tags::new(), &mut rng)).unwrap();
        assert_eq!(about(&format, file, at).0, Role::Offset);
        for byte in differing(&file.bytes, &bytes) {
            assert_eq!(about(&format, file, byte).0, Role::Offset);
        }
    }
    // What stands at a position starts with a constant, and is not found
    // one byte further: the engine leaves it out and gets to the end of the
    // file, and the truth refuses it.
    let mut rng = Rng::new(0);
    let (_, moved) = (format.changed(Sort::Position, &files[1], &Tags::new(), &mut rng)).unwrap();
    let parsed = format.reader().fields(&moved).unwrap().unwrap();
    assert_eq!(parsed.end, moved.len());
    assert!(format.leaves(&moved).is_err());
    assert!(format.refuses(&moved));
    let wrong = format.wrong(&files, &Tags::new(), 400);
    let moved = wrong.iter().filter(|one| one.sort == Sort::Position);
    assert!(moved.count() >= 20);
    // Where bytes stand at a position, they are bytes still one further:
    // such a file is of the format, and is not kept.
    let format = families::format(Family::Pointed, 1, 0x1a1).unwrap();
    let files = self::files(&format, 12);
    let mut rng = Rng::new(1);
    let changed = format.changed(Sort::Position, &files[0], &Tags::new(), &mut rng);
    assert!(changed.is_some());
    let wrong = format.wrong(&files, &Tags::new(), 400);
    assert!(wrong.iter().all(|one| format.refuses(&one.bytes)));
}

#[test]
fn a_length_is_one_more_or_one_less() {
    let format = families::format(Family::Sized, 1, 0x131).unwrap();
    let files = files(&format, 8);
    let mut steps = BTreeSet::new();
    for (index, file) in files.iter().enumerate() {
        let mut rng = Rng::new(index as u64);
        let (at, bytes) = (format.changed(Sort::Length, file, &Tags::new(), &mut rng)).unwrap();
        let leaf = file.leaves.iter().find(|leaf| leaf.start as usize == at);
        let leaf = leaf.unwrap();
        let number = |bytes: &[u8]| {
            let mut bytes = bytes[leaf.start as usize..leaf.end as usize].to_vec();
            if leaf.what.ends_with("be") {
                bytes.reverse();
            }
            bytes
                .iter()
                .rev()
                .fold(0i128, |all, byte| all << 8 | i128::from(*byte))
        };
        let step = number(&bytes) - number(&file.bytes);
        let all = 1i128 << (8 * (leaf.end - leaf.start));
        assert!([1, -1, all - 1, 1 - all].contains(&step), "{step}");
        steps.insert(step.signum());
    }
    assert_eq!(steps.len(), 2, "both ways");
}

#[test]
fn a_tag_that_no_file_has_is_put_where_a_tag_is() {
    let format = families::format(Family::Switched, 1, 0x181).unwrap();
    let files = files(&format, 30);
    let tags = format.tags(&files);
    assert!(tags.len() > 1);
    for (index, file) in files.iter().take(8).enumerate() {
        let mut rng = Rng::new(index as u64);
        let (at, bytes) = (format.changed(Sort::Tag, file, &tags, &mut rng)).unwrap();
        let leaf = file.leaves.iter().find(|leaf| leaf.start as usize == at);
        let leaf = leaf.unwrap();
        assert_eq!(format.role(leaf), Role::Tag);
        let tag = bytes[leaf.start as usize..leaf.end as usize].to_vec();
        assert!(!tags.contains(&(leaf.path.clone(), tag)));
        for byte in differing(&file.bytes, &bytes) {
            assert!((leaf.start as usize..leaf.end as usize).contains(&byte));
        }
        // A body is chosen by its tag, and no body is for this one.
        assert!(format.refuses(&bytes));
    }
}

#[test]
fn the_truth_refuses_what_it_does_not_read_and_what_does_not_hold() {
    let format = families::format(Family::Checked, 1, 0x1b1).unwrap();
    let truth = format.reader();
    for file in files(&format, 6) {
        assert!(!format.refuses(&file.bytes));
        assert_eq!(refused(truth, &file.bytes), None);
        assert_eq!(accepted(truth, &file.bytes), Ok(file.leaves.clone()));
        // A checksum that is wrong: the file is read to its last byte and
        // written again the same, and is refused all the same, with why.
        let mut rng = Rng::new(3);
        let (_, bytes) = (format.changed(Sort::Checksum, &file, &Tags::new(), &mut rng)).unwrap();
        assert!(read(truth, &bytes).is_ok());
        assert!(format.refuses(&bytes));
        let why = refused(truth, &bytes).unwrap();
        assert!(
            why.starts_with("it states of it what does not hold: "),
            "{why}"
        );
        // Such a file is not one of the format: the truth is asked whether
        // it refuses a file that is made, not only whether it reads it.
        assert_eq!(format.leaves(&bytes), Err(Fault::NotPossible(why)));
        // A file that stops early is not read.
        let half = &file.bytes[..file.bytes.len() / 2];
        assert!(format.refuses(half));
        let why = refused(truth, half).unwrap();
        assert!(why.starts_with("it does not read it: "), "{why}");
        assert!(format.refuses(&[]));
    }
}

#[test]
fn a_wrong_file_is_kept_once() {
    let format = families::format(Family::Plain, 1, 0x101).unwrap();
    let file = files(&format, 1).remove(0);
    let tags = format.tags(std::slice::from_ref(&file));
    // The same file twice: without its last byte it is one wrong file, as
    // there is one way to cut it.
    let wrong = format.wrong(&[file.clone(), file], &tags, 100);
    let cut = wrong.iter().filter(|one| one.sort == Sort::Cut);
    assert_eq!(cut.count(), 1);
    let known: BTreeSet<&[u8]> = wrong.iter().map(|one| &one.bytes[..]).collect();
    assert_eq!(known.len(), wrong.len());
    assert!(wrong.len() > 1);
}

#[tag(slow)]
#[test]
fn every_wrong_file_is_refused_by_the_truth_and_every_sort_gives_some() {
    let mut sorts = BTreeSet::new();
    let mut counts = Vec::new();
    for entry in DEVELOPMENT.iter().filter(|entry| entry.level == 2) {
        let format = entry.format().unwrap();
        let files = files(&format, 40);
        let tags = format.tags(&files);
        let wrong = format.wrong(&files[20..], &tags, 30);
        assert!(wrong.len() <= 30);
        assert_eq!(
            wrong,
            format.wrong(&files[20..], &tags, 30),
            "{}",
            format.name
        );
        let mut known = BTreeSet::new();
        for one in &wrong {
            assert!(
                format.refuses(&one.bytes),
                "{}: {:?}",
                format.name,
                one.sort
            );
            assert!(known.insert(one.bytes.clone()), "{}: twice", format.name);
            // It is the file it was made from, but for one change.
            let from = &files[20 + one.from].bytes;
            match one.sort {
                Sort::Cut => assert_eq!(one.bytes[..], from[..from.len() - 1]),
                Sort::Added => assert_eq!(one.bytes[..from.len()], from[..]),
                _ => {
                    let differ = differing(from, &one.bytes);
                    assert!(!differ.is_empty() && differ.len() <= 8, "{differ:?}");
                    assert!(differ.last().unwrap() - differ[0] < 8, "{differ:?}");
                }
            }
            sorts.insert(one.sort);
        }
        // No file of the format is among them.
        assert!(files.iter().all(|file| !known.contains(&file.bytes)));
        counts.push((format.name.clone(), wrong.len()));
    }
    assert_eq!(sorts.len(), Sort::ALL.len(), "{sorts:?}");
    // Most formats have as many as are asked for.
    let full = counts.iter().filter(|(_, count)| *count == 30).count();
    assert!(full * 4 >= counts.len() * 3, "{counts:?}");
}

/// The bits that a byte of these files takes, by how often each byte is
/// there.
fn entropy(files: &[Vec<u8>]) -> f64 {
    let mut counts = [0u64; 256];
    for byte in files.iter().flatten() {
        counts[usize::from(*byte)] += 1;
    }
    let all: u64 = counts.iter().sum();
    let bits = |count: &u64| match *count {
        0 => 0.0,
        count => {
            let share = count as f64 / all as f64;
            -share * share.log2()
        }
    };
    counts.iter().map(bits).sum()
}

#[test]
fn a_size_is_even_on_the_scale_of_the_sizes_and_is_drawn_in_whole_numbers() {
    let mut rng = Rng::new(11);
    let sizes: Vec<usize> = (0..20_000).map(|_| none::size(&mut rng)).collect();
    assert!(sizes.iter().all(|size| (16..24 << 10).contains(size)));
    let within = |least: usize, most: usize| {
        let inside = |size: &&usize| (least..most).contains(*size);
        sizes.iter().filter(inside).count()
    };
    // Nine in ten are between 100 bytes and 8 KiB, and one in twenty on
    // each side.
    assert!((17_600..18_400).contains(&within(100, 8 << 10)));
    assert!((800..1200).contains(&within(16, 100)));
    assert!((800..1200).contains(&within(8 << 10, 24 << 10)));
    // As many between 100 and 200 as between 3200 and 6400: of the six
    // doublings and a third from 100 to 8192, each has its share.
    let doublings: Vec<usize> = (0..6).map(|at| within(100 << at, 200 << at)).collect();
    for count in &doublings {
        assert!((2600..3100).contains(count), "{doublings:?}");
    }
    // A size is any in its step, not the first.
    let known: BTreeSet<usize> = sizes.iter().copied().collect();
    assert!(known.len() > 4000, "{} sizes", known.len());
    // No number that is not whole is in what draws the files: what a
    // library makes of one is not the same on every machine.
    let source = include_str!("../../src/battery/none.rs");
    for word in ["f64", "f32", ".ln()", ".exp()", ".powf(", ".log2()"] {
        assert!(!source.contains(word), "{word}");
    }
    // The same sizes again.
    let mut rng = Rng::new(11);
    let again: Vec<usize> = (0..20_000).map(|_| none::size(&mut rng)).collect();
    assert_eq!(again, sizes);
}

#[test]
fn the_files_of_no_format_are_a_thousand_of_three_sorts() {
    let all: Vec<(none::Sort, Vec<Vec<u8>>)> = none::Sort::ALL
        .into_iter()
        .map(|sort| (sort, none::files(7, sort)))
        .collect();
    let counts: Vec<usize> = all.iter().map(|(_, files)| files.len()).collect();
    // A thousand of no format, and the control beside them.
    assert_eq!(counts, [334, 333, 333, none::CONTROL]);
    assert_eq!(counts[..3].iter().sum::<usize>(), none::FILES);
    assert_eq!(none::Sort::NONE, none::Sort::ALL[..3]);
    let control: Vec<bool> = (none::Sort::ALL.iter())
        .map(|sort| sort.is_control())
        .collect();
    assert_eq!(control, [false, false, false, true]);
    let places: Vec<&str> = none::Sort::ALL.iter().map(|sort| sort.place()).collect();
    assert_eq!(places, ["none", "none", "none", "control"]);
    let every: Vec<&Vec<u8>> = all.iter().flat_map(|(_, files)| files).collect();
    let known: BTreeSet<&Vec<u8>> = every.iter().copied().collect();
    assert_eq!(known.len(), every.len(), "no two are the same");
    // Sizes as those of the files of the formats, in each sort.
    for (sort, files) in &all {
        assert!(
            files
                .iter()
                .all(|file| !file.is_empty() && file.len() <= MAX_FILE)
        );
        let usual = files
            .iter()
            .filter(|file| (100..=8 << 10).contains(&file.len()));
        assert!(usual.count() * 10 >= files.len() * 8, "{sort:?}");
        assert!(files.iter().any(|file| file.len() < 100), "{sort:?}");
        assert!(files.iter().any(|file| file.len() > 8 << 10), "{sort:?}");
    }
    // The same seed gives the same files, and another seed others.
    for (sort, files) in &all {
        assert_eq!(&none::files(7, *sort), files);
        assert_ne!(&none::files(8, *sort), files);
        assert_eq!(none::Sort::named(sort.name()), Some(*sort));
    }
    // Bytes drawn evenly, a stream under a key and the middle of
    // compressed text take eight bits a byte, or nearly.
    for (sort, files) in &all[..3] {
        assert!(entropy(files) > 7.99, "{sort:?}: {}", entropy(files));
    }
}

/// How many values the first bytes of files take, so many bytes of each.
fn starts(files: &[Vec<u8>], len: usize) -> usize {
    let starts: BTreeSet<&[u8]> = (files.iter()).filter_map(|file| file.get(..len)).collect();
    starts.len()
}

#[test]
fn a_packed_file_has_no_header_at_all() {
    let files = none::files(7, none::Sort::Packed);
    let even = none::files(7, none::Sort::Uniform);
    // Its first byte is any byte, as that of bytes drawn evenly is, and
    // its first two are hardly ever those of another file.
    assert!(starts(&files, 1) > 150, "{}", starts(&files, 1));
    assert!(starts(&even, 1) > 150, "{}", starts(&even, 1));
    assert!(starts(&files, 2) > 320, "{}", starts(&files, 2));
    // So is its last byte: a stream that ends has bits of nothing there.
    let last = |file: &Vec<u8>| file[file.len() - 1];
    let ends: BTreeSet<u8> = files.iter().map(last).collect();
    assert!(ends.len() > 150, "{}", ends.len());
    // No bit of its first byte is the same in nearly every file, as the
    // bits that say what a block of a stream is would be.
    for bit in 0..8 {
        let set = files.iter().filter(|file| file[0] >> bit & 1 == 1).count();
        assert!((120..=213).contains(&set), "bit {bit}: {set} of 333");
    }
    // It has the size that was drawn for it, as the other sorts have:
    // the sizes of the two sorts, drawn alike, are of the same scale.
    let size = |files: &[Vec<u8>]| files.iter().map(Vec::len).sum::<usize>();
    assert!(size(&files) * 2 > size(&even) && size(&files) < size(&even) * 2);
    // It is not a stream that decodes: its start is not there.
    let decodes = |file: &&Vec<u8>| {
        let mut text = Vec::new();
        trame_codec::decode(Codec::Deflate, file, 1 << 20, &mut text) == Ok(file.len())
    };
    assert_eq!(files.iter().filter(decodes).count(), 0);
}

#[test]
fn the_control_is_text_in_its_containers_each_with_its_header() {
    let files = none::files(7, none::Sort::Containers);
    assert_eq!(files.len(), none::CONTROL);
    // Every file, to the last, is its container whole: it decodes to its
    // last byte and gives text. None was cut.
    for (index, file) in files.iter().enumerate() {
        let codec = none::CODECS[index % none::CODECS.len()];
        let mut text = Vec::new();
        let read = trame_codec::decode(codec, file, 1 << 20, &mut text);
        assert_eq!(read, Ok(file.len()), "{index}: {codec:?}");
        assert!(!text.is_empty(), "{index}");
        let letters = |byte: &u8| byte.is_ascii_lowercase() || *byte == b' ';
        assert!(text.iter().all(letters), "{index}");
    }
    // What the files of a container start with: the bytes that its
    // specification gives it, the same in each. Deflate alone and one
    // block of Snappy have none.
    let headers: [&[u8]; 6] = [
        &[0x78],
        &[0x1f, 0x8b, 0x08],
        &[],
        &[0x04, 0x22, 0x4d, 0x18],
        &[0x28, 0xb5, 0x2f, 0xfd],
        &[],
    ];
    for (index, file) in files.iter().enumerate() {
        let header = headers[index % headers.len()];
        assert!(file.starts_with(header), "{index}: {:02x?}", &file[..4]);
    }
    // So the files of the control start in a few ways, where those of no
    // format start in as many ways as there are files, or nearly.
    let with_header: Vec<Vec<u8>> = (files.iter().enumerate())
        .filter(|(index, _)| !headers[index % headers.len()].is_empty())
        .map(|(_, file)| file.clone())
        .collect();
    assert_eq!(with_header.len(), 200);
    assert!(starts(&with_header, 1) <= 4, "{}", starts(&with_header, 1));
    // No container makes the text much longer than the size drawn.
    assert!(files.iter().all(|file| file.len() <= (24 << 10) + 64));
}

#[test]
fn the_stream_of_a_key_is_the_same_for_the_same_key_and_no_other() {
    let stream = none::stream(b"a key", 4096);
    assert_eq!(stream.len(), 4096);
    assert_eq!(none::stream(b"a key", 4096), stream);
    assert_eq!(none::stream(b"a key", 100), stream[..100]);
    let other = none::stream(b"a kez", 4096);
    let same = (0..4096).filter(|at| stream[*at] == other[*at]).count();
    assert!(same < 64, "{same} bytes are the same");
    assert!(entropy(&[stream]) > 7.9);
    // No key is a key too, and gives a stream.
    assert_eq!(none::stream(&[], 8).len(), 8);
}
