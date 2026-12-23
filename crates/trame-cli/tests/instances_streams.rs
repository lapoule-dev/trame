//! Instances with no position, the streams that `io` names and the
//! stream of a type inside an instance read in another, read by every
//! engine: the library and the `trame` command give the same data on the
//! same bytes, whichever ran.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use trame_cli::{Engine, Failed, Parser};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// What `trame parse` and `trame check` print for a file, with the code
/// each ends with: the same under every engine.
fn said(test: &str, source: &str, input: &[u8]) -> [(Option<i32>, String); 2] {
    let name = format!("trame-cli-streams-{}-{test}", std::process::id());
    let dir: PathBuf = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("t.ksy"), source).unwrap();
    fs::write(dir.join("file"), input).unwrap();
    let run = |command: &str, engine: &str| {
        let output = Command::new(TRAME)
            .args([command, "--engine", engine, "t.ksy", "file"])
            .current_dir(&dir)
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let by = |engine: &str| [run("parse", engine), run("check", engine)];
    let reference = by("reference");
    assert_eq!(by("compiled"), reference, "compiled");
    assert_eq!(by("tiered"), reference, "tiered");
    fs::remove_dir_all(dir).unwrap();
    reference
}

/// A real file: the samples of `trame-core`.
fn sample(name: &str) -> Vec<u8> {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../trame-core/tests/data");
    fs::read(format!("{data}/{name}")).unwrap()
}

/// A ZIP archive from its end: the record at the end says where the
/// directory is, and each entry of the directory where its member is.
///
/// - `members` and `directory` are streams of their own, cut out of the
///   file by the record at the end, which an instance of the first type
///   reads;
/// - `local` is read in `members`, named from inside the record through
///   the instance that reads the record;
/// - `kind` and `where` have no position: one reads nothing in the
///   directory, the other reads the file at the place it is handed;
/// - `end_again` is read in the file, at a place and of a length that the
///   size of the directory's own stream says;
/// - `magic_there` is read in one of two streams.
const ZIP: &str = "
meta:
  id: zip
  endian: le
  encoding: ASCII
instances:
  end:
    pos: _io.size - 22
    type: end_record
  magic_there:
    io: 'end.entries == 2 ? end.directory._io : _io'
    pos: 0
    size: 4
types:
  end_record:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 5, 6]
      - id: disks
        size: 6
      - id: entries
        type: u2
      - id: directory_size
        type: u4
      - id: directory_at
        type: u4
      - id: comment_size
        type: u2
    instances:
      members:
        io: _root._io
        pos: 0
        size: directory_at
        type: raw
      directory:
        io: _root._io
        pos: directory_at
        size: directory_size
        type: directory
  raw:
    seq:
      - id: magic
        size: 4
  directory:
    seq:
      - id: entries
        type: entry
        repeat: eos
    instances:
      end_again:
        io: _root._io
        pos: _parent.directory_at + _io.size
        size: '_io.size > 100 ? 4 : 2'
  entry:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 1, 2]
      - id: skipped
        size: 6
      - id: method
        type: u2
      - id: more
        size: 16
      - id: name_size
        type: u2
      - id: extra_size
        type: u2
      - id: comment_size
        type: u2
      - id: attributes
        size: 8
      - id: local_at
        type: u4
      - id: name
        type: str
        size: name_size
      - id: extra
        size: extra_size
      - id: comment
        type: str
        size: comment_size
    instances:
      local:
        io: _root.end.members._io
        pos: local_at
        type: local
      kind:
        type: kind(method)
      where:
        io: _root._io
        type: place(local_at)
  local:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 3, 4]
      - id: skipped
        size: 22
      - id: name_size
        type: u2
      - id: extra_size
        type: u2
      - id: name
        type: str
        size: name_size
  kind:
    params:
      - id: method
        type: u2
    instances:
      first_of_directory:
        pos: 0
        size: 'method == 0 ? 2 : 4'
  place:
    params:
      - id: at
        type: u4
    instances:
      magic:
        pos: at
        size: 4
";

#[test]
fn every_engine_reads_a_real_archive_by_the_streams_its_instances_name() {
    let parsers = parsers(ZIP);
    for parser in &parsers {
        assert_eq!(parser.unread(), [] as [String; 0]);
    }
    let zip = sample("tiny.zip");
    // The directory is the 123 bytes from 125, before the record at the
    // end; the two members are at 0 and at 52.
    assert_eq!(
        (zip.len(), &zip[125..129], &zip[248..252]),
        (270, &b"PK\x01\x02"[..], &b"PK\x05\x06"[..])
    );
    let data = agreed(&parsers, &zip).unwrap();
    let entry = |method: u8, more: &str, sizes: &str, at: u8, rest: &str| {
        format!(
            concat!(
                r#"{{"magic":"504b0102","skipped":"140314000000","method":{},"more":"{}","#,
                r#"{},"attributes":"0000000000008001","local_at":{},{}}}"#
            ),
            method, more, sizes, at, rest
        )
    };
    let hello = entry(
        0,
        "00002100c9f6b5b00d0000000d000000",
        r#""name_size":9,"extra_size":0,"comment_size":0"#,
        0,
        concat!(
            r#""name":"hello.txt","extra":"","comment":"","#,
            r#""local":{"magic":"504b0304","skipped":"14000000000000002100c9f6b5b00d0000000d000000","#,
            r#""name_size":9,"extra_size":0,"name":"hello.txt"},"#,
            // Stored: two bytes of the directory, where `kind` stands.
            r#""kind":{"first_of_directory":"504b"},"where":{"magic":"504b0304"}"#
        ),
    );
    let rows = entry(
        8,
        "0000210000f531a519000000a0000000",
        r#""name_size":12,"extra_size":6,"comment_size":4"#,
        52,
        concat!(
            r#""name":"dir/rows.bin","extra":"747202006f6b","comment":"rows","#,
            r#""local":{"magic":"504b0304","skipped":"1400000008000000210000f531a519000000a0000000","#,
            r#""name_size":12,"extra_size":6,"name":"dir/rows.bin"},"#,
            r#""kind":{"first_of_directory":"504b0102"},"where":{"magic":"504b0304"}"#
        ),
    );
    let expected = format!(
        concat!(
            r#"{{"end":{{"magic":"504b0506","disks":"000000000200","entries":2,"#,
            r#""directory_size":123,"directory_at":125,"comment_size":0,"#,
            r#""members":{{"magic":"504b0304"}},"#,
            // The record at the end again: it starts where the directory
            // ends, which the size of the directory's own stream says.
            r#""directory":{{"entries":[{},{}],"end_again":"504b0506"}}}},"#,
            // The first bytes of the directory, not those of the file.
            r#""magic_there":"504b0102"}}"#
        ),
        hello, rows
    );
    assert_eq!(data, expected);
    // The command says the same, under every engine.
    let [parse, check] = said("zip", ZIP, &zip);
    assert_eq!(parse, (Some(0), format!("{expected}\n")));
    assert_eq!(check.0, Some(0));
    // Half an archive has no record at its end: every instance is left
    // out, and every engine says so.
    assert_eq!(agreed(&parsers, &zip[..125]).as_deref(), Some("{}"));
}

/// A structure of four bytes in a file: what it reads with no position,
/// in its own stream and in that of the file, and what it reads in the
/// file by the size and the position of its own stream.
const HELD: &str = "
meta:
  id: t
  endian: le
seq:
  - id: lead
    type: u1
  - id: head
    size: 4
    type: holder
  - id: rest
    size-eos: true
types:
  ref:
    params:
      - id: at
        type: u4
    instances:
      byte:
        pos: at
        type: u1
  holder:
    seq:
      - id: n
        type: u1
      - id: body
        size: 'early == [13, 14] ? 1 : 0'
    instances:
      mark:
        size: 0
      each:
        type: ref(_index)
        repeat: expr
        repeat-expr: n
      rooted:
        io: _root._io
        type: ref(n)
      either:
        io: 'n == 2 ? _root._io : _io'
        pos: 1
        size: 2
      whole:
        io: _root._io
        pos: 0
        size: _io.size
      early:
        io: _root._io
        pos: 4
        size: '_io.pos == 1 ? 2 : 0'
      late:
        io: _root._io
        pos: _io.size + _io.pos
        size: '_io.eof ? 0 : 1'
";

#[test]
fn every_engine_reads_what_has_no_position_and_what_another_stream_holds() {
    let parsers = parsers(HELD);
    for parser in &parsers {
        assert_eq!(parser.unread(), [] as [String; 0]);
    }
    // `head` is 2, 1, 12, 13 and the file goes on with 14, 15, 16.
    let input = [9, 2, 1, 12, 13, 14, 15, 16];
    let data = concat!(
        r#"{"lead":9,"head":{"n":2,"body":"01","mark":"","each":[{"byte":2},{"byte":1}],"#,
        r#""rooted":{"byte":1},"either":"0201","whole":"0902010c","early":"0d0e","#,
        r#""late":"0f"},"rest":"0e0f10"}"#
    );
    assert_eq!(agreed(&parsers, &input).as_deref(), Some(data));
    assert_eq!(
        said("held", HELD, &input)[0],
        (Some(0), format!("{data}\n"))
    );
    // Another count: three structures, and `either` is then read in the
    // stream of `head`.
    let three = [9, 3, 1, 12, 13, 14, 15, 16];
    let data = concat!(
        r#"{"lead":9,"head":{"n":3,"body":"01","mark":"","#,
        r#""each":[{"byte":3},{"byte":1},{"byte":12}],"#,
        r#""rooted":{"byte":12},"either":"010c","whole":"0903010c","early":"0d0e","#,
        r#""late":"0f"},"rest":"0e0f10"}"#
    );
    assert_eq!(agreed(&parsers, &three).as_deref(), Some(data));
}

#[test]
fn every_engine_gives_up_on_a_count_of_nothing_that_no_byte_bounds() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u4
instances:
  each:
    type: empty
    repeat: expr
    repeat-expr: n
types:
  empty:
    instances:
      zero:
        value: 0
";
    let parsers = parsers(source);
    assert_eq!(
        agreed(&parsers, &[2, 0, 0, 0]).as_deref(),
        Some(r#"{"n":2,"each":[{"zero":0},{"zero":0}]}"#)
    );
    // Four thousand million structures in four bytes: an error, under
    // every engine, and no crash.
    for (parser, engine) in parsers.iter().zip(Engine::ALL) {
        let gave_up = parser.parse(&[0xff; 4]);
        assert!(
            matches!(
                gave_up,
                Err(Failed::Run(
                    plan::Error::TooManySteps { .. } | plan::Error::TooManyFields
                ))
            ),
            "{engine:?}: {gave_up:?}"
        );
    }
}
