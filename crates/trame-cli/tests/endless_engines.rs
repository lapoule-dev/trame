//! Files that hold themselves, and lists that go on for longer than a run
//! does: what each engine gives of them.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use trame_cli::{Checked, Data, Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

fn parsers(source: &str) -> [Parser; 3] {
    let library = Library::alone(import(source).unwrap());
    Engine::ALL.map(|engine| {
        let parser = Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(parser.unread(), Vec::<String>::new());
        parser
    })
}

/// The data of a file, the same whichever engine runs. Checking it leaves
/// out the same instances.
fn data(parsers: &[Parser], input: &[u8]) -> Data {
    let mut all = parsers.iter().map(|parser| {
        let data = parser.data(input).unwrap().expect("no match");
        let checked = Checked {
            end: data.end,
            left_out: Ok(data.left_out.clone()),
        };
        assert_eq!(parser.check_told(input), Ok(Some(checked)));
        data
    });
    let first = all.next().unwrap();
    all.for_each(|other| assert_eq!(other, first));
    first
}

/// The data, then what was left out and what was not computed.
fn told(data: &Data) -> Vec<String> {
    let left = data.left_out.iter().map(|left| format!("left out: {left}"));
    let uncomputed = data
        .uncomputed
        .iter()
        .map(|one| format!("not computed: {one}"));
    left.chain(uncomputed).collect()
}

/// A small file system. A block starts with how many entries it has; an
/// entry has a name, a kind and the block it is in. As in many of them the
/// first entry of a directory is the directory, under the name `.`, and the
/// second is the one above, under `..`.
const DISK: &str = "
meta: {id: disk, endian: le, encoding: ASCII}
seq:
  - {id: magic, contents: DISK}
  - {id: root, type: entry}
types:
  entry:
    seq:
      - {id: kind, type: u1, enum: kinds}
      - {id: block, type: u1}
      - {id: len_name, type: u1}
      - {id: name, type: str, size: len_name}
    instances:
      directory:
        io: _root._io
        pos: block * 32
        size: 32
        type: directory
        if: 'kind == kinds::directory'
      text:
        io: _root._io
        pos: block * 32
        type: strz
        if: 'kind == kinds::file'
      entries:
        value: directory.count
        if: 'kind == kinds::directory'
      first:
        value: directory.entries[0].name
        if: 'kind == kinds::directory'
  directory:
    seq:
      - {id: count, type: u1}
      - {id: entries, type: entry, repeat: expr, repeat-expr: count}
enums:
  kinds: {1: file, 2: directory}
";

/// A disk of these blocks: the first holds the entry of the root.
fn disk(blocks: &[&[u8]]) -> Vec<u8> {
    let mut disk = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        disk.extend_from_slice(block);
        disk.resize(32 * (index + 1), 0);
    }
    disk
}

#[test]
fn a_directory_whose_first_entry_is_itself_is_read_once() {
    let parsers = parsers(DISK);
    let disk = disk(&[
        b"DISK\x02\x01\x01/",
        b"\x04\x02\x01\x01.\x02\x01\x02..\x01\x03\x01a\x02\x02\x01d",
        b"\x02\x02\x02\x01.\x02\x01\x02..",
        b"hello\0",
    ]);
    let itself = |block: u8, name: &str, path: &str, entries: u8| {
        format!(
            concat!(
                r#"{{"kind":{{"name":"directory","value":2}},"block":{},"len_name":{},"name":"{}","#,
                r#""directory":{{"path":"{}"}},"entries":{},"first":"."}}"#
            ),
            block,
            name.len(),
            name,
            path,
            entries
        )
    };
    let below = "root/directory/entries/3/directory";
    let expected = [
        r#"{"magic":"4449534b","root":{"kind":{"name":"directory","value":2},"block":1,"#,
        r#""len_name":1,"name":"/","directory":{"count":4,"entries":["#,
        &itself(1, ".", "root/directory", 4),
        ",",
        &itself(1, "..", "root/directory", 4),
        r#",{"kind":{"name":"file","value":1},"block":3,"len_name":1,"name":"a","text":"hello"},"#,
        r#"{"kind":{"name":"directory","value":2},"block":2,"len_name":1,"name":"d","#,
        r#""directory":{"count":2,"entries":["#,
        &itself(2, ".", below, 2),
        ",",
        &itself(1, "..", "root/directory", 4),
        r#"]},"entries":2,"first":"."}]},"entries":4,"first":"."}}"#,
    ];
    let data = data(&parsers, &disk);
    assert_eq!(data.json, expected.concat());
    assert_eq!(told(&data), Vec::<String>::new());

    // The command writes the same, whichever engine runs.
    let dir = directory(
        "disk",
        &[("disk.ksy", DISK.as_bytes()), ("disk.bin", &disk)],
    );
    for engine in Engine::ALL {
        let args = ["parse", "--engine", engine.name(), "disk.ksy", "disk.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!((code, err.as_str()), (Some(0), ""));
        assert_eq!(out, format!("{}\n", expected.concat()));
        let args = ["check", "--engine", engine.name(), "disk.ksy", "disk.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!((code, err.as_str()), (Some(0), ""));
        let last = "the last field read is root/name, which ends at byte 8";
        assert_eq!(out, format!("disk.bin: ok, 8 of 128 bytes, {last}\n"));
    }
    fs::remove_dir_all(dir).unwrap();
}

/// A directory of its own for a test, with these files.
fn directory(test: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let name = format!("trame-cli-endless-{}-{test}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, content) in files {
        fs::write(dir.join(name), content).unwrap();
    }
    dir
}

/// The exit code, standard output and standard error of a run.
fn run_in(dir: &PathBuf, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_trame"))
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

/// Nodes of two bytes anywhere in the file, each with two others: the one on
/// the right is read with the other argument.
const GRAPH: &str = "
meta: {id: graph}
seq:
  - {id: node, type: node(0)}
types:
  node:
    params: [{id: side, type: u1}]
    seq:
      - {id: a, type: u1}
      - {id: b, type: u1}
    instances:
      left: {pos: a, type: node(side), if: a != 7}
      right: {pos: b, type: node(1 - side), if: b != 7}
      it: {value: left}
      sum: {value: left.a + right.b}
";

/// The same by hand.
struct Graph<'f> {
    file: &'f [u8],
    /// The nodes being read, each with its way.
    around: Vec<((usize, u8), String)>,
    told: Vec<String>,
}

/// What an instance is: the way to it and its two bytes.
struct Found {
    json: String,
    path: String,
    bytes: [u8; 2],
}

impl Graph<'_> {
    fn node(&mut self, at: usize, side: u8, path: &str) -> Option<Found> {
        let bytes: [u8; 2] = self.file.get(at..at + 2)?.try_into().unwrap();
        self.around.push(((at, side), path.to_string()));
        let [a, b] = bytes;
        let left = self.other(a, side, &format!("{path}/left"));
        let right = self.other(b, 1 - side, &format!("{path}/right"));
        let mut json = format!(r#"{{"a":{a},"b":{b}"#);
        for (name, one) in [("left", &left), ("right", &right)] {
            if let Some(one) = one {
                json += &format!(r#","{name}":{}"#, one.json);
            }
        }
        match &left {
            Some(one) => json += &format!(r#","it":{{"path":"{}"}}"#, one.path),
            // Nothing is what one that is not there on purpose is worth.
            None if a == 7 => {}
            None => self.told.push(format!("{path}/it")),
        }
        match (&left, &right) {
            (Some(left), Some(right)) => {
                let sum = u32::from(left.bytes[0]) + u32::from(right.bytes[1]);
                json += &format!(r#","sum":{sum}"#);
            }
            _ => self.told.push(format!("{path}/sum")),
        }
        json.push('}');
        self.around.pop();
        let path = path.to_string();
        Some(Found { json, path, bytes })
    }

    fn other(&mut self, at: u8, side: u8, path: &str) -> Option<Found> {
        let at = usize::from(at);
        if at == 7 {
            return None;
        }
        let around = self.around.iter().find(|(node, _)| *node == (at, side));
        if let Some((_, path)) = around {
            return Some(Found {
                json: format!(r#"{{"path":"{path}"}}"#),
                path: path.clone(),
                bytes: self.file[at..at + 2].try_into().unwrap(),
            });
        }
        let found = self.node(at, side, path);
        if found.is_none() {
            self.told.push(path.to_string());
        }
        found
    }
}

#[test]
fn nodes_drawn_at_random_are_what_they_are_by_hand() {
    let parsers = parsers(GRAPH);
    let mut state = 0x6772_6170_6800_0001_u64;
    let mut below = |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) % bound
    };
    let (mut same, mut left_out) = (0, 0);
    for _ in 0..400 {
        let len = 2 + below(5);
        let file: Vec<u8> = (0..len)
            .map(|_| match below(4) {
                0 => 7,
                _ => below(len + 1) as u8,
            })
            .collect();
        let mut graph = Graph {
            file: &file,
            around: Vec::new(),
            told: Vec::new(),
        };
        let node = graph.node(0, 0, "node").unwrap();
        let data = data(&parsers, &file);
        assert_eq!(
            data.json,
            format!(r#"{{"node":{}}}"#, node.json),
            "{file:?}"
        );
        let left = data.left_out.iter().map(|left| left.path.clone());
        let uncomputed = data.uncomputed.iter().map(|one| one.path.clone());
        let mut paths: Vec<String> = left.chain(uncomputed).collect();
        paths.sort();
        graph.told.sort();
        assert_eq!(paths, graph.told, "{file:?}");
        same += usize::from(node.json.contains(r#""left":{"path""#));
        left_out += usize::from(!data.left_out.is_empty());
    }
    assert!(same > 100 && left_out > 100, "{same} {left_out}");
}
