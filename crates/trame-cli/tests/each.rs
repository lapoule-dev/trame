//! The elements of a file read one after the other, while it comes: what the
//! library gives, whatever the pieces, and what the command prints.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use trame_cli::each::Stopped;
use trame_cli::{Engine, Parser};
use trame_testing::command::{directory, run, run_with};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::{parser, parsers};

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// A header that says how many bytes more it has, then boxes of a kind and a
/// size. Those of kind 1 have a body of two numbers and one that is where
/// they say, those of kind 2 a string.
const BOXES: &str = "
meta: {id: boxes, endian: be, encoding: ASCII}
seq:
  - {id: head, type: head}
  - {id: boxes, type: box, repeat: eos}
instances:
  more: {value: head.long + 1}
  many: {value: boxes.size}
types:
  head:
    seq: [{id: magic, contents: BX}, {id: long, type: u1}, {id: name, size: long, type: name}]
  name:
    instances: {none: {pos: 40, type: u1}}
  box:
    seq:
      - {id: kind, type: u1, valid: {max: 9}}
      - {id: size, type: u1}
      - {id: body, size: size, type: {switch-on: kind, cases: {1: pair, 2: text}}}
    instances: {odd: {value: 10 / (size - 3)}}
  pair:
    seq: [{id: one, type: b4}, {id: two, type: b4}, {id: at, type: u1}]
    instances: {far: {pos: at, type: u1}}
  text:
    seq: [{id: text, type: strz}]
";

/// What the elements of a file are when all of it is there, and what is told
/// of them, or nothing when it is not what the description says.
fn whole(parser: &Parser, input: &[u8]) -> Option<(Vec<String>, Vec<String>)> {
    let data = parser.data(input).unwrap()?;
    let fields = parser.fields(input).unwrap().unwrap();
    let values = parser.values(input, &fields).unwrap();
    let boxes = values.contents.root().get("boxes").unwrap();
    let boxes = boxes.as_list().unwrap().map(|one| one.to_string());
    let left = data.left_out.iter();
    let mut told: Vec<_> = left.map(|one| format!("left out: {one}")).collect();
    let not = data.uncomputed.iter();
    told.extend(not.map(|one| format!("not computed: {one}")));
    told.sort();
    Some((boxes.collect(), told))
}

/// The same when it comes in pieces: what it stops with too.
fn come<'a>(
    parser: &Parser,
    pieces: impl IntoIterator<Item = &'a [u8]>,
) -> (Vec<String>, Vec<String>, Result<usize, Stopped>) {
    let mut each = parser.each(None).unwrap();
    assert_eq!(each.field(), "boxes");
    let (mut boxes, mut told) = (Vec::new(), Vec::new());
    for piece in pieces {
        let read = each.more(piece);
        for one in read.elements {
            assert_eq!(one.index, boxes.len());
            boxes.push(one.json);
        }
        told.extend(read.told);
        if let Some(stopped) = read.stopped {
            return (boxes, told, Err(stopped));
        }
    }
    told.sort();
    (boxes, told, each.end())
}

/// A file that is most often one of the description.
fn boxes(choices: &mut Choices) -> Vec<u8> {
    let long = choices.below(4);
    let mut file = [b"BX", &[long as u8][..], &vec![b'n'; long]].concat();
    while choices.left() {
        let kind = choices.pick(&[0, 1, 2]);
        let body = match kind {
            1 => {
                let far = choices.below(5) as u8;
                [&[choices.byte(), far][..], &choices.bytes(3)].concat()
            }
            2 => [&vec![b'x'; choices.below(4)][..], b"\0"].concat(),
            _ => choices.bytes(300),
        };
        let size = body.len().min(255);
        file.extend([kind, size as u8]);
        file.extend(&body[..size]);
    }
    // One byte is another, or the end is not there.
    if choices.one_in(3) {
        let at = choices.below(file.len());
        file[at] = choices.byte();
    }
    if choices.one_in(3) {
        file.truncate(choices.below(file.len()));
    }
    file
}

/// Whatever the pieces that a file comes in, its elements are those that it
/// has when it is all there, and it is refused when it is then.
#[test]
fn elements_are_those_of_the_whole_file() {
    let parsers = parsers(BOXES);
    drawn(50, 60, |choices| {
        let cuts = choices.pick(&[1, 7, 40, 1000]);
        let mut sizes: Vec<usize> = Vec::new();
        for _ in 0..8 {
            sizes.push(choices.below(cuts + 1));
        }
        sizes.push(cuts);
        let file = boxes(choices);
        let pieces = || {
            let mut left = &file[..];
            let mut sizes = sizes.iter().cycle();
            std::iter::from_fn(move || {
                let size = (*sizes.next()?).min(left.len());
                let piece;
                (piece, left) = left.split_at(size);
                (size > 0 || !left.is_empty()).then_some(piece)
            })
        };
        for parser in &parsers {
            let (elements, told, end) = come(parser, pieces());
            match (whole(parser, &file), end) {
                (Some(whole), Ok(count)) => {
                    assert_eq!((elements, told), whole, "{file:02x?} in {sizes:?}");
                    assert_eq!(count, whole.0.len());
                }
                (None, Err(Stopped::Not { read, .. })) => {
                    assert_eq!(read, elements.len(), "{file:02x?} in {sizes:?}");
                }
                (whole, end) => panic!("{whole:?} and {end:?}: {file:02x?} in {sizes:?}"),
            }
        }
    });
}

/// A file with a box of three bytes, and what comes after it.
fn file(after: &[u8]) -> Vec<u8> {
    [b"BX\x02no\x01\x02\xab\x01", after].concat()
}

/// What stops is said by where it is in the file, by the number of the
/// element that it is in, as soon as no more bytes can make it right.
#[test]
fn what_is_no_element_is_told_by_its_place_in_the_file() {
    let parser = parser(BOXES, Engine::Tiered);
    let stops = |input: &[u8], pieces: usize| {
        let mut each = parser.each(Some("boxes")).unwrap();
        for (at, piece) in input.chunks(pieces).enumerate() {
            if let Some(stopped) = each.more(piece).stopped {
                return format!("{}: {stopped}", at * pieces + piece.len());
            }
        }
        each.end().unwrap_err().to_string()
    };
    let long = file(b"\x00\x03abc\x0a\x00\x00\x00\x00");
    let why = "after 2 elements: at byte 15, in boxes/2, after boxes/2/kind";
    for pieces in [1, 3, 100] {
        let told = stops(&long, pieces);
        assert!(told.contains(why), "{told}");
    }
    // Once it is there, and not at the end.
    assert!(stops(&long, 1).starts_with("15: "), "{}", stops(&long, 1));
    let told = stops(&file(b"\x00\x03ab"), 2);
    let why = "after 1 elements: at byte 11, in boxes/1/body: the end comes too soon: 3 bytes \
               wanted, 2 left";
    assert_eq!(told, why);
    let told = stops(b"BX", 1);
    let why = "after 0 elements: at byte 2, in head/long: the end comes too soon";
    assert!(told.starts_with(why), "{told}");
    let told = stops(b"no", 1);
    assert!(told.starts_with("1: after 0 elements: at byte 0"), "{told}");
}

/// What is read is forgotten, but for what is before the first element.
#[test]
fn what_is_kept_is_the_head_and_what_is_not_whole() {
    let parser = parser(BOXES, Engine::Tiered);
    let mut each = parser.each(None).unwrap();
    let mut kept = |bytes: &[u8]| {
        let read = each.more(bytes);
        (read.elements.len(), each.kept())
    };
    assert_eq!(kept(b"BX\x02n"), (0, 4));
    assert_eq!(kept(b"o"), (0, 5));
    assert_eq!(kept(b"\x00\x03ab"), (0, 9));
    assert_eq!(kept(b"c\x00"), (1, 6));
    assert_eq!(kept(&[0; 9]), (5, 5));
    assert_eq!(each.end().unwrap(), 6);
}

#[test]
fn a_description_whose_elements_need_the_whole_file_is_refused() {
    let to_end = "{meta: {id: t}, seq: [{id: a, size-eos: true, repeat: eos}]}";
    let why = |source: &str, field| match parser(source, Engine::Tiered).each(field) {
        Ok(_) => panic!("{source}: {field:?}"),
        Err(why) => why.to_string(),
    };
    assert_eq!(
        why(to_end, None),
        "the whole file is needed: t.a: it depends on where the stream ends"
    );
    assert_eq!(
        why(BOXES, Some("head")),
        "the elements that can be read alone are in boxes"
    );
}

#[test]
fn the_command_prints_an_element_a_line() {
    let input = file(b"\x00\x03abc\x01\x02\xcd\x07");
    let dir = directory("each", &[("boxes.ksy", BOXES)]);
    std::fs::write(dir.join("file"), &input).unwrap();
    let args = ["parse", "--each", "boxes", "boxes.ksy"];
    let (code, out, told) = run(TRAME, &dir, &[&args[..], &["file"]].concat());
    let body = |one, two, at| format!(r#""body":{{"one":{one},"two":{two},"at":{at}"#);
    let lines = [
        format!(
            r#"{{"kind":1,"size":2,{},"far":1}},"odd":-10}}"#,
            body(10, 11, 1)
        ),
        r#"{"kind":0,"size":3,"body":"616263"}"#.into(),
        format!(r#"{{"kind":1,"size":2,{}}},"odd":-10}}"#, body(12, 13, 7)),
    ];
    assert_eq!(out.lines().collect::<Vec<_>>(), lines, "{told}");
    assert_eq!(code, Some(0));
    let told: Vec<_> = told.lines().collect();
    let left = ["head/name/none", "boxes/1/odd", "boxes/2/body/far"];
    assert_eq!(told.len(), left.len(), "{told:?}");
    for path in left {
        assert!(told.iter().any(|line| line.contains(path)), "{told:?}");
    }

    // What is before what it stops at is printed.
    let cut = &input[..input.len() - 1];
    let with = |args: &[&str], input: &[u8]| run_with(TRAME, &dir, args, input);
    let (code, out, told) = with(&[&args[..], &["-"]].concat(), cut);
    let first = lines[..2].join("\n") + "\n";
    assert_eq!((code, out), (Some(1), first.into_bytes()));
    assert!(
        told.contains("trame: -: after 2 elements: at byte 16"),
        "{told}"
    );

    let not = with(&["parse", "--each", "head", "boxes.ksy", "-"], &input);
    let told = "trame: -: --each head: the elements that can be read alone are in boxes\n";
    assert_eq!(not, (Some(1), Vec::new(), told.into()));
    let not = with(&[&args[..], &["nowhere"]].concat(), b"");
    assert_eq!((not.0, &not.1[..]), (Some(1), &b""[..]));
    assert!(not.2.starts_with("trame: nowhere: "), "{}", not.2);
}

/// Each line is there before the next element is given.
#[test]
fn an_element_is_printed_before_the_file_ends() {
    let dir = directory("each_live", &[("boxes.ksy", BOXES)]);
    let mut child = Command::new(TRAME)
        .args(["parse", "--each", "boxes", "boxes.ksy", "-"])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    to.write_all(b"BX\x00").unwrap();
    for number in 1..4 {
        // The end of one comes with the start of the next.
        to.write_all(&[0, 1]).unwrap();
        to.flush().unwrap();
        to.write_all(&[number]).unwrap();
        to.flush().unwrap();
        let line = lines.next().unwrap().unwrap();
        assert_eq!(
            line,
            format!(r#"{{"kind":0,"size":1,"body":"{number:02x}","odd":-5}}"#)
        );
    }
    drop(to);
    assert!(lines.next().is_none());
    assert!(child.wait().unwrap().success());
}
