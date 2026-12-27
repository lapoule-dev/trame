use super::*;
use crate::plan::Stream;

/// The file: the bytes at 1 to 3 and at 6 to 9 are letters.
const INPUT: &[u8] = b"_ab___cde_ab________";

/// A run that decoded a stream of four bytes from those at 2 to 6 of the
/// file, and then made one of these bytes.
fn parsed(made: &[u8]) -> Parsed {
    let decoded = Stream {
        start: 100,
        bytes: b"_cd_".to_vec(),
        read: 2..6,
    };
    let made = Stream {
        start: 200,
        bytes: made.to_vec(),
        read: 200..200,
    };
    Parsed {
        end: 20,
        spans: Vec::new(),
        streams: vec![decoded, made],
    }
}

/// What a cut puts in each stream: the field, what it replaces and its
/// bytes.
type Put = Vec<(usize, Range<usize>, Vec<u8>)>;

fn cut(parts: &Parts, old: &[u8], new: &[u8]) -> Result<Vec<Put>, Refused> {
    let mut patches: Vec<Vec<Patch>> = (0..3).map(|_| Vec::new()).collect();
    parts.cut((INPUT, &parsed(old)), (2, new), &mut patches, 9)?;
    let put = |patch: Patch| {
        assert_eq!(patch.mask, None);
        (patch.field, patch.at, patch.bytes)
    };
    let each = patches.into_iter();
    Ok(each.map(|all| all.into_iter().map(put).collect()).collect())
}

fn refused(why: &str) -> Refused {
    Refused::Value {
        field: 9,
        why: why.into(),
    }
}

#[test]
fn each_field_keeps_as_many_bytes_as_it_had_and_the_last_takes_the_rest() {
    // Two bytes of the file, none, then three of them.
    let parts = Parts(vec![(3, 1..3), (5, 4..4), (7, 6..9)]);
    let old = b"abcde";
    // The one that had none and gets none is as it was.
    let file = |first: &[u8], last: &[u8]| -> Vec<Put> {
        let put = vec![(3, 1..3, first.to_vec()), (7, 6..9, last.to_vec())];
        vec![put, Vec::new(), Vec::new()]
    };
    // As many: each has its own, those that are the same too.
    assert_eq!(cut(&parts, old, b"abXde"), Ok(file(b"ab", b"Xde")));
    // More: the last one takes them.
    assert_eq!(cut(&parts, old, b"abcdefgh"), Ok(file(b"ab", b"cdefgh")));
    // Fewer: the first ones have theirs while there are some.
    assert_eq!(cut(&parts, old, b"abc"), Ok(file(b"ab", b"c")));
    assert_eq!(cut(&parts, old, b"a"), Ok(file(b"a", b"")));
    assert_eq!(cut(&parts, old, b""), Ok(file(b"", b"")));
    // The last takes them when it had none, too.
    let parts = Parts(vec![(3, 1..3), (5, 4..4)]);
    let put = cut(&parts, b"ab", b"abc").unwrap();
    assert_eq!(
        put[0],
        [(3, 1..3, b"ab".to_vec()), (5, 4..4, b"c".to_vec())]
    );
}

#[test]
fn a_field_is_given_its_bytes_in_the_stream_that_it_stands_in() {
    // One in the file, one in the stream that was decoded: from its start.
    let parts = Parts(vec![(3, 10..12), (5, 101..103)]);
    let put = cut(&parts, b"abcd", b"ABCDE").unwrap();
    assert_eq!(put[0], [(3, 10..12, b"AB".to_vec())]);
    assert_eq!(put[1], [(5, 1..3, b"CDE".to_vec())]);
    assert_eq!(put[2], []);
}

#[test]
fn fields_that_are_not_what_the_stream_was_made_of_are_refused() {
    let others = Err(refused(OTHERS));
    // They hold three bytes, and the stream had four.
    let parts = Parts(vec![(3, 1..3), (5, 6..7)]);
    assert_eq!(cut(&parts, b"abcd", b"abcX"), others);
    assert_eq!(cut(&parts, b"ab", b"abcX"), others);
    // As many bytes, and others.
    assert_eq!(cut(&parts, b"abd", b"abX"), others);
    assert!(cut(&parts, b"abc", b"abX").is_ok());
    // None any more.
    assert_eq!(cut(&Parts(Vec::new()), b"ab", b"aX"), others);
    // One that is not in the file.
    let parts = Parts(vec![(3, 19..23)]);
    assert_eq!(cut(&parts, b"_", b"a"), others);
}

#[test]
fn a_field_that_was_read_after_the_stream_was_made_is_refused() {
    // What it is given would be put nowhere.
    let parts = Parts(vec![(3, 200..202)]);
    let made = Err(Refused::Made { field: 9 });
    assert_eq!(cut(&parts, b"ab", b"aX"), made);
}

#[test]
fn with_no_field_there_is_none_to_hold_the_bytes() {
    assert_eq!(cut(&Parts(Vec::new()), b"", b"a"), Err(refused(NONE)));
}

/// What a joined stream becomes when these patches, each in the stream that
/// it says, change what it is made of: `spans` are read in it.
fn follow(parts: &Parts, made: &[u8], put: &[(usize, Patch)], spans: &[Range<u64>]) -> Vec<Patch> {
    let mut parsed = parsed(made);
    parsed.spans = (spans.iter())
        .map(|at| Span {
            field: 0,
            start: at.start,
            end: at.end,
            inside: 0,
        })
        .collect();
    let mut patches: Vec<Vec<Patch>> = (0..3).map(|_| Vec::new()).collect();
    for (stream, patch) in put {
        patches[*stream].push(patch.clone());
    }
    parts.follow((INPUT, &parsed), 2, &patches, 9)
}

fn patch(at: Range<usize>, bytes: &[u8], field: usize) -> Patch {
    Patch {
        at,
        bytes: bytes.to_vec(),
        mask: None,
        field,
    }
}

#[test]
fn what_is_joined_is_what_its_fields_become() {
    let parts = Parts(vec![(3, 1..3), (4, 4..4), (5, 101..103)]);
    let follow = |put: &[(usize, Patch)], spans: &[Range<u64>]| follow(&parts, b"abcd", put, spans);
    let one = std::slice::from_ref(&(200..204));
    let two = [200..203, 203..204];
    // Nothing changed, or something else.
    assert_eq!(follow(&[], one), []);
    assert_eq!(follow(&[(0, patch(6..9, b"XYZ", 8))], one), []);
    // A field of the decoded stream, as long as it was: whatever is read.
    let same = (1, patch(1..3, b"CD", 5));
    assert_eq!(
        follow(std::slice::from_ref(&same), &two),
        [patch(2..4, b"CD", 9)]
    );
    // Longer: only when all of it is read as one.
    let longer = (0, patch(1..3, b"ABC", 3));
    let both = [longer.clone(), same.clone()];
    let whole = [patch(0..2, b"ABC", 9), patch(2..4, b"CD", 9)];
    assert_eq!(follow(&both, one), whole);
    assert_eq!(follow(&both, &two), []);
    // One that had no byte.
    let come = (0, patch(4..4, b"X", 4));
    assert_eq!(follow(&[come], one), [patch(2..2, b"X", 9)]);
    // Bytes of a field that are changed in part, by another field, or bits
    // of them.
    let part = (0, patch(1..2, b"A", 8));
    assert_eq!(follow(&[part, same.clone()], &two), []);
    let mask = Some(vec![1, 1]);
    let bits = (
        0,
        Patch {
            mask,
            ..patch(1..3, b"AB", 3)
        },
    );
    assert_eq!(follow(&[bits], &two), []);
}

#[test]
fn what_is_decoded_from_joined_bytes_does_not_follow() {
    let parts = Parts(vec![(3, 1..3)]);
    let mut parsed = parsed(b"ab");
    let mut patches: Vec<Vec<Patch>> = (0..4).map(|_| Vec::new()).collect();
    patches[0].push(patch(1..3, b"AB", 3));
    let follow = |parsed: &Parsed| parts.follow((INPUT, parsed), 2, &patches, 9);
    assert_eq!(follow(&parsed), [patch(0..2, b"AB", 9)]);
    parsed.streams.push(Stream {
        start: 300,
        bytes: b"x".to_vec(),
        read: 200..202,
    });
    assert_eq!(follow(&parsed), []);
}

#[test]
fn only_what_an_instance_joins_is_a_joined_stream() {
    assert!(is_joined(&Undo::Joined(Parts(Vec::new()))));
    assert!(is_joined(&Undo::NotJoined(String::new())));
    assert!(!is_joined(&Undo::Zlib));
    assert!(!is_joined(&Undo::NoKey));
}
