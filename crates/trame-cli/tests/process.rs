//! `process` through the command and through both engines: the data of
//! fields whose bytes are decoded, where a file stops inside them, and
//! compiled code that finds what the reference engine finds.
//!
//! The compressed bytes were made with the zlib library, through Python 3:
//! `zlib.compress(bytes, 9)`.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Checked, Engine, Failed, LeftOut, Missing, Parser};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

const ENGINES: [&str; 3] = ["tiered", "compiled", "reference"];

/// A name that is xored with a key read before it, and a structure in
/// bytes that are compressed.
const CLOTH: &str = "\
meta:
  id: cloth
seq:
  - id: magic
    contents: TR
  - id: key
    type: u1
  - id: name
    size: 4
    process: xor(key)
  - id: len
    type: u1
  - id: body
    size: len
    process: zlib
    type: body
  - id: tail
    type: u1
types:
  body:
    seq:
      - id: count
        type: u1
      - id: words
        size: 4
        repeat: expr
        repeat-expr: count
";

/// `\\x02warpweft` in zlib, and `\\x03warpweft`: 17 bytes each.
const TWO: &[u8] = b"\x78\xda\x63\x2a\x4f\x2c\x2a\x28\x4f\x4d\x2b\x01\x00\x0f\xa1\x03\x73";
const THREE: &[u8] = b"\x78\xda\x63\x2e\x4f\x2c\x2a\x28\x4f\x4d\x2b\x01\x00\x0f\xaa\x03\x74";

/// A gibibyte of zeros in zlib, in zlib, in zlib: 225 bytes.
const BOMB: &[u8] = b"\x78\xda\xab\xb8\xf5\xf6\x8e\xa1\xde\x52\x46\x89\xb6\x8b\xff\xdb\
    \x9c\x44\xce\x88\x68\xf5\xf2\xfa\x68\x5e\xf4\xc8\xf0\x59\xbd\x40\x6c\xa9\x93\xe6\
    \xcc\x73\xbe\x17\x6e\x77\x7a\xe5\x5b\x59\x27\x2c\xdb\xc4\x10\xd8\xb1\x82\xa5\xd0\
    \x5c\xf1\xe7\xfc\xe2\x69\x1f\xa6\xe6\xef\xb3\xa9\xff\x67\xff\x6f\xae\x4f\x5b\xe2\
    \x8c\xb8\x7d\xf1\xb6\xba\x3a\x7c\x0c\x0c\x0c\x07\x4e\xf8\xfe\x9f\x7b\xb6\xb6\x97\
    \xf1\xf0\xad\xe3\x77\xcf\xbd\xb3\x03\x0a\x19\x94\xb5\x9f\xf6\xfe\xbc\x39\xf0\xc1\
    \xdb\x84\xd2\xdb\x96\x40\x81\x84\x2f\x7a\x66\xe6\x75\x67\xec\x58\xe6\xf9\xf7\x3f\
    \x9f\xcb\x0c\x14\x71\xcb\x7f\xfa\x35\x31\x7b\x1b\xeb\x9d\xba\x98\xff\x77\x8a\xf9\
    \x81\x22\x12\x7b\xab\x0f\x02\x29\x06\x0f\x41\x1e\x20\xd9\x20\x06\xe6\x64\x40\x38\
    \x12\xc8\x9c\x51\x99\x51\x99\x51\x99\x51\x99\x51\x99\x51\x19\x42\x32\x96\x51\x71\
    \x51\x3f\x6e\x31\x9d\x8b\xf7\xf3\xaf\xe3\xbf\x9f\xf3\xf7\xd9\x75\x83\x9f\x2c\x49\
    \x69\x9b\xee\x03\x00\xd7\x44\x3b\x3e";

/// `warp` in zlib, in zlib, in zlib: 29 bytes.
const SMALL: &[u8] = b"\x78\xda\xab\xb8\xb5\x7a\xc7\xd2\xb7\xeb\x17\x1f\x3d\x70\x40\xe8\
    \xdc\x0e\x69\x06\xf1\xeb\xcc\x56\x00\x84\xc5\x0a\xbd";

/// Three streams, each in the one before.
const DEEP: &str = "\
meta:
  id: deep
seq:
  - id: outer
    size-eos: true
    process: zlib
    type: middle
types:
  middle:
    seq:
      - id: inner
        size-eos: true
        process: zlib
        type: last
  last:
    seq:
      - id: zeros
        size-eos: true
        process: zlib
";

/// A file of `cloth` with this compressed body.
fn cloth(body: &[u8]) -> Vec<u8> {
    [b"TR\x20WARP", &[body.len() as u8][..], body, &[7]].concat()
}

/// A directory of its own for a test, with these files.
fn directory(test: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let name = format!("trame-cli-process-{}-{test}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, content) in files {
        fs::write(dir.join(name), content).unwrap();
    }
    dir
}

/// The exit code, standard output and standard error of a run.
fn run_in<A: AsRef<OsStr>>(dir: &Path, args: &[A]) -> (Option<i32>, String, String) {
    let output = Command::new(TRAME)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (
        output.status.code(),
        text(output.stdout),
        text(output.stderr),
    )
}

#[test]
fn parse_gives_the_data_of_fields_whose_bytes_are_decoded() {
    let file = cloth(TWO);
    assert_eq!(file.len(), 26);
    let longer = [&file[..], b"??"].concat();
    let open = CLOTH.replace("  - id: tail\n    type: u1\n", "");
    let files: [(&str, &[u8]); 4] = [
        ("cloth.ksy", CLOTH.as_bytes()),
        ("open.ksy", open.as_bytes()),
        ("cloth.bin", &file),
        ("longer.bin", &longer),
    ];
    let dir = directory("data", &files);
    let data = concat!(
        r#"{"magic":"5452","key":32,"name":"77617270","len":17,"#,
        r#""body":{"count":2,"words":["77617270","77656674"]},"tail":7}"#,
        "\n"
    );
    for engine in ENGINES {
        let args = ["parse", "--engine", engine, "cloth.ksy", "cloth.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (Some(0), data, ""),
            "{engine}"
        );
        let args = [
            "check",
            "--engine",
            engine,
            "cloth.ksy",
            "cloth.bin",
            "longer.bin",
        ];
        let (code, out, err) = run_in(&dir, &args);
        let lines = "cloth.bin: ok, 26 of 26 bytes\n\
                     longer.bin: ok, 26 of 28 bytes, the last field read is tail, \
                     which ends at byte 26\n";
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (Some(0), lines, ""),
            "{engine}"
        );
        // The last field read is one of the decoded bytes: it ends, in the
        // file, where the bytes it was decoded from end.
        let args = ["check", "--engine", engine, "open.ksy", "cloth.bin"];
        let (code, out, err) = run_in(&dir, &args);
        let line = "cloth.bin: ok, 25 of 26 bytes, the last field read is body/words/1, \
                    which ends at byte 25\n";
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (Some(0), line, ""),
            "{engine}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_says_where_a_file_stops_in_decoded_bytes_and_why() {
    let mut wrong = TWO.to_vec();
    wrong[16] ^= 1;
    let (three, wrong, cut) = (cloth(THREE), cloth(&wrong), cloth(&TWO[..16]));
    let files: [(&str, &[u8]); 4] = [
        ("cloth.ksy", CLOTH.as_bytes()),
        ("three.bin", &three),
        ("wrong.bin", &wrong),
        ("cut.bin", &cut),
    ];
    let dir = directory("why", &files);
    let why = |file: &str, line: &str| {
        format!("trame: {file}: not what the description says\ntrame: {file}: {line}\n")
    };
    let expected = [
        // Three words are said and two are there: the place is one of the
        // nine bytes that the body decodes to.
        why(
            "three.bin",
            "at byte 9 of what the bytes 8 to 25 decode to, in body/words/2: \
             the end comes too soon: 4 bytes wanted, 0 left",
        ),
        // Bytes that are not what zlib reads: the sum of the data, which
        // starts at their byte 13, and a stream that is cut.
        why(
            "wrong.bin",
            "at byte 8, after len: what follows cannot be decoded: \
             wrong checksum, at byte 13 of it",
        ),
        why(
            "cut.bin",
            "at byte 8, after len: what follows cannot be decoded: \
             the input ends too early, at byte 16 of it",
        ),
    ];
    for engine in ENGINES {
        let args = [
            "check",
            "--engine",
            engine,
            "cloth.ksy",
            "three.bin",
            "wrong.bin",
            "cut.bin",
        ];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(code, Some(1), "{engine}");
        assert_eq!(
            out, "three.bin: no\nwrong.bin: no\ncut.bin: no\n",
            "{engine}"
        );
        assert_eq!(err, expected.concat(), "{engine}");
        // Parsing says that the file is not read, and not why.
        let args = ["parse", "--engine", engine, "cloth.ksy", "three.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(1), "null\n"), "{engine}");
        let said = "trame: three.bin: not what the description says\n";
        assert_eq!(err, said, "{engine}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_few_bytes_that_stand_for_a_gibibyte_are_an_error_for_that_file_only() {
    let files: [(&str, &[u8]); 3] = [
        ("deep.ksy", DEEP.as_bytes()),
        ("bomb.bin", BOMB),
        ("small.bin", SMALL),
    ];
    let dir = directory("bomb", &files);
    // The run gives up at the same point whichever engine runs it: 2^18
    // steps and 16 for each of the 225 bytes. The file after it is read.
    let gave_up = "trame: bomb.bin: more than 265744 steps\n";
    let said = [
        (
            "parse",
            "null\n{\"outer\":{\"inner\":{\"zeros\":\"77617270\"}}}\n",
        ),
        ("check", "bomb.bin: no\nsmall.bin: ok, 29 of 29 bytes\n"),
    ];
    for engine in ENGINES {
        for (command, lines) in said {
            let args = [
                command,
                "--engine",
                engine,
                "deep.ksy",
                "bomb.bin",
                "small.bin",
            ];
            let (code, out, err) = run_in(&dir, &args);
            assert_eq!(
                (code, out.as_str(), err.as_str()),
                (Some(1), lines, gave_up),
                "{engine} {command}"
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

fn parser(source: &str, engine: Engine) -> Parser {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// Boxes of two bytes that are xored, each saying where a byte of its own
/// two is; and compressed bytes to the end of the file, that nothing asks
/// for.
const BOXED: &str = "\
meta:
  id: t
seq:
  - id: len
    type: u1
  - id: boxes
    size: 2
    process: xor(0x5a)
    type: box
    repeat: expr
    repeat-expr: len
instances:
  packed:
    pos: 2 * len + 1
    size-eos: true
    process: zlib
types:
  box:
    seq:
      - id: ofs
        type: u1
    instances:
      far:
        pos: ofs
        type: u1
";

/// Three streams, each in the one before, that nothing asks for.
const TRIED: &str = "\
meta:
  id: t
seq:
  - id: len
    type: u1
instances:
  packed:
    pos: 1
    size-eos: true
    process: zlib
    type: middle
types:
  middle:
    seq:
      - id: inner
        size-eos: true
        process: zlib
        type: last
  last:
    seq:
      - id: zeros
        size-eos: true
        process: zlib
";

#[test]
fn what_cannot_be_decoded_or_found_in_decoded_bytes_is_left_out_and_told() {
    // A box says where its byte is: in its two bytes, or past them.
    let boxes = |second: u8| [2, 1 ^ 0x5a, 9 ^ 0x5a, second ^ 0x5a, 7 ^ 0x5a];
    let whole = [&boxes(0)[..], TWO].concat();
    let mut file = [&boxes(5)[..], TWO].concat();
    // The checksum of the compressed bytes is wrong.
    *file.last_mut().unwrap() ^= 1;
    let whole_data = concat!(
        r#"{"len":2,"boxes":[{"ofs":1,"far":9},{"ofs":0,"far":0}],"#,
        r#""packed":"027761727077656674"}"#
    );
    let file_data = r#"{"len":2,"boxes":[{"ofs":1,"far":9},{"ofs":5}]}"#;
    let left_out = vec![
        LeftOut {
            // An element is told by its number: the array that holds it
            // is kept, around the bytes that are decoded.
            path: "boxes/1/far".into(),
            name: "t::box/far".into(),
            why: Missing::Outside,
        },
        LeftOut {
            path: "packed".into(),
            name: "t/packed".into(),
            why: Missing::NoMatch,
        },
    ];
    for engine in Engine::ALL {
        let parser = parser(BOXED, engine);
        assert!(parser.unread().is_empty());
        let data = parser.data(&whole).unwrap().expect("no match");
        assert_eq!(
            (data.json.as_str(), data.left_out),
            (whole_data, Vec::new())
        );
        let data = parser.data(&file).unwrap().expect("no match");
        assert_eq!(
            (data.json.as_str(), &data.left_out),
            (file_data, &left_out),
            "{engine:?}"
        );
        // Checking tells the same from the few fields it records: those
        // that stand in decoded bytes too.
        let checked = Checked {
            end: 5,
            left_out: Ok(left_out.clone()),
        };
        assert_eq!(parser.check_told(&file), Ok(Some(checked)), "{engine:?}");
        let checked = Checked {
            end: 5,
            left_out: Ok(Vec::new()),
        };
        assert_eq!(parser.check_told(&whole), Ok(Some(checked)), "{engine:?}");
    }

    let small = [&[0], SMALL].concat();
    let bomb = [&[0], BOMB].concat();
    let files: [(&str, &[u8]); 6] = [
        ("boxed.ksy", BOXED.as_bytes()),
        ("tried.ksy", TRIED.as_bytes()),
        ("whole.bin", &whole),
        ("file.bin", &file),
        ("small.bin", &small),
        ("bomb.bin", &bomb),
    ];
    let dir = directory("left-out", &files);
    let lines = "\
trame: file.bin: left out: boxes/1/far (t::box/far): its position is not in its stream
trame: file.bin: left out: packed (t/packed): the bytes at its position do not match
";
    // The last field read is one of the data, and it ends, in the file,
    // where the bytes it was decoded from end.
    let checked = "\
whole.bin: ok, 5 of 22 bytes, the last field read is boxes/1/far, which ends at byte 5
file.bin: ok, 5 of 22 bytes, the last field read is boxes/1/ofs, which ends at byte 5
";
    // What nothing asks for is left out where decoding it would take more
    // steps than there are, whichever engine runs.
    let bomb = "\
trame: bomb.bin: left out: packed (t/packed): reading it takes too many steps
";
    let tried = r#"{"len":0,"packed":{"inner":{"zeros":"77617270"}}}"#;
    for engine in ENGINES {
        let args = ["--engine", engine, "boxed.ksy", "whole.bin", "file.bin"];
        let (code, out, err) = run_in(&dir, &[&["parse"], &args[..]].concat());
        assert_eq!(code, Some(0), "{engine}");
        assert_eq!(out, format!("{whole_data}\n{file_data}\n"), "{engine}");
        assert_eq!(err, lines, "{engine}");
        let (code, out, err) = run_in(&dir, &[&["check"], &args[..]].concat());
        assert_eq!((code, out.as_str()), (Some(0), checked), "{engine}");
        assert_eq!(err, lines, "{engine}");

        let args = ["--engine", engine, "tried.ksy", "bomb.bin", "small.bin"];
        let (code, out, err) = run_in(&dir, &[&["parse"], &args[..]].concat());
        assert_eq!(code, Some(0), "{engine}");
        assert_eq!(out, format!("{{\"len\":0}}\n{tried}\n"), "{engine}");
        assert_eq!(err, bomb, "{engine}");
        let (code, out, err) = run_in(&dir, &[&["check"], &args[..]].concat());
        assert_eq!(code, Some(0), "{engine}");
        let ok = |file: &str, size: usize| {
            let last = "the last field read is len, which ends at byte 1";
            format!("{file}: ok, 1 of {size} bytes, {last}\n")
        };
        assert_eq!(out, ok("bomb.bin", 226) + &ok("small.bin", 30), "{engine}");
        assert_eq!(err, bomb, "{engine}");
    }
    fs::remove_dir_all(dir).unwrap();
}

/// Nodes that each hold the next one in bytes that are xored, down to one
/// that holds nothing; and a byte that nothing asks for.
const NESTED: &str = "\
meta:
  id: t
seq:
  - id: node
    type: node
instances:
  far:
    pos: 0
    type: u1
types:
  node:
    seq:
      - id: len
        type: u1
      - id: inner
        size: len
        process: xor(1)
        type: node
        if: len != 0
";

/// So many nodes, each in the one before.
fn nested(nodes: u8) -> Vec<u8> {
    let mut node = vec![0];
    for _ in 1..nodes {
        let inner = node.iter().map(|byte| byte ^ 1);
        node = [node.len() as u8].into_iter().chain(inner).collect();
    }
    node
}

#[test]
fn checking_takes_away_the_fields_of_decoded_bytes_that_hold_no_instance() {
    for engine in [Engine::Reference, Engine::Compiled] {
        let parser = parser(NESTED, engine);
        assert!(parser.unread().is_empty());
        let data = parser.data(&nested(3)).unwrap().expect("no match");
        let expected = r#"{"node":{"len":2,"inner":{"len":1,"inner":{"len":0}}},"far":2}"#;
        assert_eq!((data.json.as_str(), data.left_out), (expected, Vec::new()));
        // The deepest file whose fields are found: searched, with a bound.
        let found = |nodes: u8| parser.fields(&nested(nodes)).is_ok();
        let (mut reads, mut gives_up) = (3, 250);
        assert!(found(reads) && !found(gives_up));
        while gives_up - reads > 1 {
            let middle = reads + (gives_up - reads) / 2;
            match found(middle) {
                true => reads = middle,
                false => gives_up = middle,
            }
        }
        let deeper = nested(gives_up);
        assert_eq!(parser.data(&deeper), Err(Failed::Run(plan::Error::TooDeep)));
        // One node deeper is still checked, and what was left out of it
        // told: a field is one level of nesting, and those of the nodes,
        // which hold no instance, are not recorded.
        let checked = Checked {
            end: deeper.len(),
            left_out: Ok(Vec::new()),
        };
        assert_eq!(parser.check_told(&deeper), Ok(Some(checked)), "{engine:?}");
    }
}

struct Drawn(u64);

impl Drawn {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    /// Bytes whose first one is small: it is a count, a key or the value
    /// that chooses a type. The others hold only the bits of `mask`: with
    /// few of them, a terminator or padding is met often.
    fn input(&mut self, len: usize, mask: u8) -> Vec<u8> {
        let mut input: Vec<u8> = (0..len).map(|_| self.next() as u8 & mask).collect();
        if let Some(first) = input.first_mut() {
            *first %= 5;
        }
        input
    }
}

/// One description for each way bytes are decoded.
const DESCRIPTIONS: [&str; 7] = [
    // Counted bytes, with a key read before; what follows is read as it
    // stands.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: buf\n    size: n\n    \
     process: xor(n + 1)\n  - id: rest\n    type: u1\n    repeat: eos\n",
    // A structure up to a terminator, rotated; bits inside it.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: body\n    terminator: 0\n    \
     process: rol(n)\n    type: pair\n  - id: after\n    type: b4\ntypes:\n  pair:\n    seq:\n      \
     - id: a\n        type: b3\n      - id: b\n        type: u1\n        if: _io.size > 1\n",
    // Each element with bytes read before for key.
    "meta:\n  id: t\nseq:\n  - id: key\n    size: 2\n  - id: blocks\n    size: 2\n    \
     process: xor(key)\n    type: one\n    repeat: eos\ntypes:\n  one:\n    seq:\n      \
     - id: a\n        type: u2le\n",
    // One of several types, or bytes, in what was decoded.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: body\n    size: 3\n    \
     process: ror(n)\n    type:\n      switch-on: n\n      cases:\n        0: wide\n        \
     1: bits\n  - id: tail\n    size-eos: true\n    process: xor([1, 2, 3])\ntypes:\n  wide:\n    \
     seq:\n      - id: x\n        type: u2be\n  bits:\n    seq:\n      - id: y\n        type: b3\n      \
     - id: z\n        type: b5\n      - id: w\n        type: u1\n",
    // A stream in a stream, a key that is bytes read before, and keys that
    // depend on the position or on the structure above.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: key\n    size: 1\n  - id: body\n    \
     size-eos: true\n    process: xor(key)\n    type: inner(n)\ntypes:\n  inner:\n    params:\n      \
     - id: n\n        type: u1\n    seq:\n      - id: bufs\n        size: 2\n        \
     process: xor(_index + _io.pos)\n        repeat: expr\n        repeat-expr: n\n      \
     - id: last\n        size-eos: true\n        process: xor(_parent.n + 1)\n",
    // Bytes that are cut at a terminator or of their padding, then decoded.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: buf\n    size: 4\n    \
     terminator: 0x80\n    pad-right: 0\n    process: rol(n)\n  - id: more\n    size: n\n    \
     pad-right: 0x80\n    process: xor(0x80)\n",
    // What is read at a position, in the file and in what was decoded.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: body\n    size: 4\n    \
     process: xor(0x55)\n    type: inner\ninstances:\n  far:\n    pos: n\n    size: 2\n    \
     process: ror(3)\ntypes:\n  inner:\n    seq:\n      - id: a\n        type: u1\n    \
     instances:\n      near:\n        pos: _parent.n\n        type: u1\n",
];

#[test]
fn compiled_code_reads_decoded_bytes_as_the_reference_engine_does() {
    let mut drawn = Drawn(0x9e37_79b9_7f4a_7c15);
    for source in DESCRIPTIONS {
        let compiled = parser(source, Engine::Compiled);
        let reference = parser(source, Engine::Reference);
        assert!(compiled.compiled() && !reference.compiled());
        assert_eq!(reference.unread(), Vec::<String>::new(), "{source}");
        let (mut matched, mut unmatched) = (0, 0);
        for round in 0..300 {
            let mask = if round % 2 == 0 { 0xff } else { 0x83 };
            let input = drawn.input(round % 13, mask);
            let fields = reference.fields(&input);
            assert_eq!(compiled.fields(&input), fields, "{source}{input:02x?}");
            let data = reference.parse(&input);
            assert_eq!(compiled.parse(&input), data, "{source}{input:02x?}");
            assert_eq!(
                compiled.check(&input),
                reference.check(&input),
                "{source}{input:02x?}"
            );
            // What was left out is told the same, from the plan that
            // checks as from the fields.
            let told = reference.check_told(&input);
            assert_eq!(compiled.check_told(&input), told, "{source}{input:02x?}");
            if let (Ok(Some(told)), Ok(Some(fields))) = (&told, &fields) {
                let left_out = Ok(reference.left_out(fields));
                assert_eq!(told.left_out, left_out, "{source}{input:02x?}");
            }
            match data.unwrap() {
                Some(_) => matched += 1,
                None => unmatched += 1,
            }
        }
        // Both ways are met: files that match, and files that do not.
        assert!(
            matched >= 20 && unmatched >= 20,
            "{matched} {unmatched}\n{source}"
        );
    }
}

#[test]
fn both_engines_say_the_same_of_a_file_with_one_bit_changed() {
    let file = cloth(TWO);
    let compiled = parser(CLOTH, Engine::Compiled);
    let reference = parser(CLOTH, Engine::Reference);
    let (mut matched, mut unmatched) = (0, 0);
    for bit in 0..file.len() * 8 {
        let mut input = file.clone();
        input[bit / 8] ^= 1 << (bit % 8);
        let fields = reference.fields(&input);
        assert_eq!(compiled.fields(&input), fields, "{bit}");
        let data = reference.parse(&input);
        assert_eq!(compiled.parse(&input), data, "{bit}");
        match data.unwrap() {
            Some(_) => matched += 1,
            None => unmatched += 1,
        }
    }
    // The key, the name and the last byte may be anything: 48 bits. The
    // rest is the magic, the count and what zlib checks, but for the six
    // bits that follow the end of the last block in its byte, which zlib
    // does not read: Python 3 decompresses the same from those six alone.
    assert_eq!((matched, unmatched), (54, 154));
}
