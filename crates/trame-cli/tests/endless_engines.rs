//! Files that hold themselves, and lists that go on for longer than a run
//! does: what each engine gives of them.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, OnceLock};

use trame_cli::{Arg, Checked, Data, Engine, Failed, Functions, Missing, Parser, Reader};
use trame_core::model::Library;
use trame_core::plan;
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

/// Each node says where the next one is. What the end of the file holds is
/// read after the list: a byte, and a list of its own.
const LIST: &str = "
meta: {id: list, endian: le}
seq: [{id: first, type: node}]
instances: {end: {pos: _io.size - 3, type: tail}}
types:
  node:
    seq: [{id: next, type: u2}]
    instances: {then: {pos: next, type: node, if: next != 0}}
  tail: {seq: [{id: a, type: u1}, {id: list, type: node}]}
";

/// A list of so many nodes, and at the end the last five of them.
fn list(nodes: u16) -> Vec<u8> {
    let next = |at: u16| if at + 1 < nodes { 2 * (at + 1) } else { 0 };
    let mut file: Vec<u8> = (0..nodes).flat_map(|at| next(at).to_le_bytes()).collect();
    file.push(7);
    file.extend_from_slice(&(2 * (nodes - 4)).to_le_bytes());
    file
}

#[test]
fn a_list_longer_than_a_run_is_deep_is_read_as_deep_as_it_goes() {
    // How many nodes a run reads inside one another.
    const DEEP: u16 = 145;
    let parsers = parsers(LIST);
    let nested = |nodes: Vec<u16>, last: &str| {
        let open: String = (nodes.iter())
            .map(|next| format!(r#"{{"next":{next},"then":"#))
            .collect();
        format!("{}{last}{}", open, "}".repeat(nodes.len()))
    };
    let end = |nodes: u16| {
        let last = (1..4).map(|back| 2 * (nodes - 4 + back)).collect();
        let list = nested(last, r#"{"next":0}"#);
        format!(
            r#"{{"a":7,"list":{{"next":{},"then":{list}}}}}"#,
            2 * (nodes - 4)
        )
    };
    // One that ends there is read whole.
    let whole = data(&parsers, &list(DEEP));
    let nodes = nested((1..DEEP).map(|at| 2 * at).collect(), r#"{"next":0}"#);
    let json = format!(r#"{{"first":{nodes},"end":{}}}"#, end(DEEP));
    assert_eq!((told(&whole), whole.json), (vec![], json));
    // One node more, or five thousand: the next is left out, and what
    // comes after the list is read as if nothing was.
    for nodes in [DEEP + 1, 5000] {
        let data = data(&parsers, &list(nodes));
        let last = format!(r#"{{"next":{}}}"#, 2 * DEEP);
        let first = nested((1..DEEP).map(|at| 2 * at).collect(), &last);
        let json = format!(r#"{{"first":{first},"end":{}}}"#, end(nodes));
        assert_eq!(data.json, json);
        let way = "/then".repeat(usize::from(DEEP));
        let why = format!("left out: first{way} (list::node/then): it is nested too deep");
        assert_eq!(told(&data), [why]);
    }
}

/// What is left out, with how many times each thing is said.
fn counted(data: &Data) -> Vec<(String, usize)> {
    let mut counted: Vec<(String, usize)> = Vec::new();
    for left in &data.left_out {
        let line = left.to_string();
        let what = line.split_once(" (").unwrap().1.to_string();
        match counted.iter_mut().find(|(one, _)| *one == what) {
            Some((_, count)) => *count += 1,
            None => counted.push((what, 1)),
        }
    }
    counted
}

#[test]
fn what_takes_too_many_steps_is_left_out_and_the_rest_is_read() {
    // As many structures of no byte as the file says, and what is read
    // before and after them.
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: u4}, {id: rows, type: row, repeat: eos}]
instances:
  before: {pos: 4, type: row}
  each: {type: empty, repeat: expr, repeat-expr: n}
  byte: {pos: 5, type: u1}
  after: {pos: 5, type: row}
types:
  row: {seq: [{id: v, type: u1}]}
  empty: {instances: {zero: {value: 0}}}
";
    let parsers = parsers(source);
    let few = data(&parsers, &[1, 0, 0, 0, 8, 9]);
    let json = concat!(
        r#"{"n":1,"rows":[{"v":8},{"v":9}],"before":{"v":8},"each":[{"zero":0}],"#,
        r#""byte":9,"after":{"v":9}}"#
    );
    assert_eq!((few.json.as_str(), told(&few)), (json, vec![]));
    // The instances have so many steps for all of them: once they are
    // taken, one that needs none is still read. The fields have their own.
    let many = data(&parsers, &[255, 255, 255, 255, 8, 9]);
    let json = r#"{"n":4294967295,"rows":[{"v":8},{"v":9}],"before":{"v":8},"byte":9}"#;
    assert_eq!(many.json, json);
    let why = |name: &str| format!("left out: {name} (t/{name}): reading it takes too many steps");
    assert_eq!(told(&many), [why("each"), why("after")]);
}

#[test]
fn a_field_that_needs_what_passes_a_bound_is_an_error_still() {
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: u4}, {id: body, size: each.size}]
instances: {each: {type: empty, repeat: expr, repeat-expr: n}}
types: {empty: {instances: {zero: {value: 0}}}}
";
    for parser in parsers(source) {
        let steps = plan::Error::TooManySteps {
            most: plan::most_steps(5),
        };
        assert_eq!(
            parser.data(&[255, 255, 255, 255, 8]),
            Err(Failed::Run(steps.clone()))
        );
        assert_eq!(parser.check_told(&[255, 255, 255, 255, 8]), Err(steps));
        let data = parser.data(&[1, 0, 0, 0, 8]).unwrap().unwrap();
        assert_eq!(data.json, r#"{"n":1,"body":"08","each":[{"zero":0}]}"#);
    }
}

#[test]
fn what_decodes_too_much_is_left_out() {
    // The whole file, decoded as many times as it has rows of 512 bytes.
    let source = "
meta: {id: t}
seq: [{id: rows, type: row, size: 512, repeat: eos}]
types:
  row:
    seq: [{id: v, type: u1}]
    instances:
      all: {io: _root._io, pos: 0, size-eos: true, process: xor(0), type: sum}
      last: {pos: 511, type: u1}
  sum: {seq: [{id: first, type: u1}]}
";
    let parsers = parsers(source);
    // 60 rows decode 60 times as much as there is: 1.8 million bytes.
    let few = data(&parsers, &[1; 60 * 512]);
    assert_eq!(told(&few), Vec::<String>::new());
    // 120 would decode 7.4 million, where a file of 60 thousand bytes has
    // room for 5.2.
    let many = data(&parsers, &[1; 120 * 512]);
    let room = plan::most_decoded(120 * 512);
    let whole = room / (120 * 512);
    assert_eq!(whole, 84);
    let what = "t::row/all): reading it decodes too many bytes".to_string();
    assert_eq!(counted(&many), [(what, 120 - 84)]);
    assert_eq!(many.json.matches(r#""all":{"first":1}"#).count(), 84);
    assert_eq!(many.json.matches(r#""last":1"#).count(), 120);
}

#[test]
fn nodes_that_lead_everywhere_are_read_for_so_many_steps() {
    // Every node leads to two others and none is read twice inside itself:
    // there are more ways through them than can be gone through.
    let parsers = parsers(GRAPH);
    let file: Vec<u8> = (0..=255u32).map(|at| (at * 167 + 13) as u8 | 8).collect();
    let data = data(&parsers, &file);
    let whys: Vec<String> = counted(&data).into_iter().map(|(what, _)| what).collect();
    assert!(
        whys.iter().any(|why| why.ends_with("too many steps")),
        "{whys:?}"
    );
    assert!(data.json.len() > 1 << 20);
}

/// What reads a type, and is made after the parser that asks for it.
type Late = Box<dyn Fn(&[Arg<'_>]) -> Result<Box<dyn Reader>, String> + Send + Sync>;

/// Two descriptions that each read the other's type, through every engine:
/// the parser of the first.
fn two(one: &str, other: &str, engine: Engine) -> Parser {
    let made = |source: &str, name: &str, ty: Late| {
        let functions = Functions::new().with_type(name, ty);
        let library = Library::alone(import(source).unwrap());
        let parser = Parser::new_with(&library, &[], engine, &functions).unwrap();
        assert_eq!(parser.unread(), Vec::<String>::new());
        parser
    };
    let late: Arc<OnceLock<Late>> = Arc::default();
    let first = Arc::clone(&late);
    let other = made(
        other,
        "one",
        Box::new(move |args| first.get().unwrap()(args)),
    );
    let other = Arc::new(other.into_type());
    let again = Arc::clone(&other);
    let inner = made(one, "other", Box::new(move |args| again(args)));
    assert!(late.set(Box::new(inner.into_type())).is_ok());
    made(one, "other", Box::new(move |args| other(args)))
}

const ONE: &str = "
meta: {id: one, ks-opaque-types: true}
seq: [{id: a, type: u1}]
instances: {b: {pos: 0, type: other}}
";
const OTHER: &str = "
meta: {id: other, ks-opaque-types: true}
seq: [{id: c, type: u1}]
instances: {d: {pos: 0, type: one}}
";

#[test]
fn a_type_that_reads_itself_through_another_description_ends_with_the_run() {
    // What another parser reads is not in the plan: that it is what is
    // being read is not known. It nests with the run that asks, and what
    // would go too deep is left out where it is.
    let mut all = Engine::ALL.iter().map(|&engine| {
        let parser = two(ONE, OTHER, engine);
        let data = parser.data(&[7]).unwrap().expect("no match");
        assert_eq!(parser.check(&[7]), Ok(Some(1)));
        // What another parser leaves out is its own, and is not told.
        assert_eq!(told(&data), Vec::<String>::new());
        data.json
    });
    let first = all.next().unwrap();
    all.for_each(|other| assert_eq!(other, first));
    let (ones, others) = (first.matches(r#""a":7"#), first.matches(r#""c":7"#));
    assert_eq!((ones.count(), others.count()), (22, 21), "{first}");

    // Each reads the other twice: there are more of them than steps, which
    // are those of the first run, for all of them. It is read without them.
    let twice = |source: &str, one: &str, other: &str| {
        let what = &source[source.find(one).unwrap() + 1..source.len() - 2];
        source.replace(what, &format!("{what}, {other}{what}"))
    };
    let (one, other) = (twice(ONE, "{b:", "b"), twice(OTHER, "{d:", "d"));
    for engine in Engine::ALL {
        let data = two(&one, &other, engine).data(&[7]).unwrap();
        let data = data.expect("no match");
        assert_eq!(data.json, r#"{"a":7}"#);
        let why =
            |name: &str| format!("left out: {name} (one/{name}): reading it takes too many steps");
        assert_eq!(told(&data), [why("b"), why("bb")]);
    }
}

#[test]
fn a_type_of_another_description_that_gives_up_is_left_out() {
    // It goes deeper than a run does in what it needs.
    let deep = "
meta: {id: deep}
seq: [{id: a, type: u1}, {id: next, type: deep, if: a == 1}]
";
    let source = "
meta: {id: t, ks-opaque-types: true}
seq: [{id: n, type: u1}]
instances: {far: {pos: 1, type: deep}, byte: {pos: 1, type: u1}}
";
    let parsers = Engine::ALL.map(|engine| {
        let library = |source: &str| Library::alone(import(source).unwrap());
        let deep = Parser::new(&library(deep), engine).unwrap().into_type();
        let functions = Functions::new().with_type("deep", deep);
        Parser::new_with(&library(source), &[], engine, &functions).unwrap()
    });
    let few = data(&parsers, &[9, 1, 0]);
    let json = r#"{"n":9,"far":{"a":1,"next":{"a":0}},"byte":1}"#;
    assert_eq!((told(&few), few.json.as_str()), (vec![], json));
    let many = data(&parsers, &[1; 3000]);
    assert_eq!(many.json, r#"{"n":1,"byte":1}"#);
    let why = "left out: far (t/far): what reads its type gave up";
    assert_eq!(told(&many), [why]);
}

/// Nodes that lead to the next one in many ways: at once, through another
/// structure, in a list, in bytes of their own, in decoded bytes, or by a
/// type that the file chooses. What each holds besides nests too.
const WAYS: &str = "
meta: {id: ways, endian: le}
seq: [{id: node, type: node}]
types:
  node:
    seq:
      - {id: kind, type: u1}
      - {id: at_once, type: link, if: kind == 0}
      - {id: held, type: held, if: kind == 1}
      - {id: list, type: link, repeat: expr, repeat-expr: 2, if: kind == 2}
      - {id: sized, type: held, size: 2, if: kind == 3}
      - {id: hidden, type: link, size: 2, process: xor(1), if: kind == 4}
      - {id: chosen, type: {switch-on: kind, cases: {5: link, 6: held, _: beside}}}
  link:
    seq: [{id: at, type: u2}]
    instances: {to: {io: _root._io, pos: at, type: node, if: at != 0}}
  held: {seq: [{id: beside, type: beside}, {id: link, type: link}]}
  beside: {seq: [{id: a, type: one}, {id: b, type: nothing}]}
  one: {seq: [{id: two, type: two}]}
  two: {seq: [{id: three, type: three}]}
  three: {seq: [{id: four, type: four}]}
  four: {seq: [{id: nothing, type: nothing}]}
  nothing: {seq: [{id: c, size: 0}]}
";

#[test]
fn both_plans_leave_out_the_same_whatever_lies_between() {
    let parsers = parsers(WAYS);
    let mut state = 0x7761_7973_0000_0001_u64;
    let mut below = |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) % bound
    };
    let mut lengths = Vec::new();
    for _ in 0..60 {
        let nodes = 200;
        let mut file = Vec::new();
        for node in 1..=nodes {
            let kind = below(7) as u8;
            let next: u16 = if node == nodes { 0 } else { 5 * node };
            // Where it is hidden it is xored with one.
            let next = next.to_le_bytes().map(|byte| byte ^ u8::from(kind == 4));
            file.extend([kind, next[0], next[1], 0, 0]);
        }
        // `data` holds what each engine and each plan leaves out together.
        let data = data(&parsers, &file);
        let [left] = &data.left_out[..] else {
            panic!("one is too deep: {:?}", told(&data));
        };
        assert_eq!(
            (left.name.as_str(), left.why),
            ("ways::link/to", Missing::TooDeep)
        );
        lengths.push(left.path.matches("/to").count());
    }
    let (least, most) = (lengths.iter().min(), lengths.iter().max());
    assert!(least > Some(&50) && least < most, "{lengths:?}");

    // What the first type itself tries, and holds nothing that could be
    // left out: as many structures inside one another as the file says,
    // from more or less deep.
    let source = "
meta: {id: t}
seq: [{id: kind, type: u1}]
instances:
  far: {pos: 1, type: deep, if: kind == 0}
  sized: {pos: 1, type: deep, size-eos: true, if: kind == 1}
  list: {pos: 1, type: deep, repeat: expr, repeat-expr: 1, if: kind == 2}
  held: {pos: 1, type: held, if: kind == 3}
  both: {pos: 1, type: held, size-eos: true, if: kind == 4}
  all: {pos: 1, type: held, repeat: expr, repeat-expr: 1, if: kind == 5}
types:
  held: {seq: [{id: deep, type: deep}]}
  deep: {seq: [{id: more, type: u1}, {id: next, type: deep, if: more == 1}]}
";
    let parsers = self::parsers(source);
    for kind in 0..6 {
        let whole = |deep: &usize| {
            let input = [vec![kind], vec![1; *deep], vec![0]].concat();
            let data = self::data(&parsers, &input);
            let whys: Vec<Missing> = data.left_out.iter().map(|left| left.why).collect();
            assert!(matches!(whys[..], [] | [Missing::TooDeep]), "{whys:?}");
            whys.is_empty()
        };
        let whole = (150..350).filter(whole).count();
        assert!(whole > 0 && whole < 200, "{kind}: {whole}");
    }
}
