//! A parser from the description of a format.
//!
//! [`Parser`] is what the other crates give once put together: a
//! description read with what it imports (`trame-ksy`), lowered to a plan
//! (`trame_core::lower`), run by an engine, and what the engine found
//! written as data (`trame_core::json`). It adds nothing of its own, and
//! the `trame` command adds nothing to it but arguments and exit codes.
//!
//! The data of a file is the same whichever engine ran: an engine finds
//! the fields, and the data is written from the fields.
//!
//! A file that is not what the description says is explained by
//! [`Parser::explain`]: where the reference engine stopped, in which field
//! and why.

#![forbid(unsafe_code)]

mod why;

pub use why::{Tried, Why};

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use trame_core::json::{Malformed, json};
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Parsed, Plan};
use trame_jit::tier::Tiered;
use trame_jit::{CompileError, Program, Units};
use trame_ksy::load::{LoadError, load_from};

/// What runs the plan of a description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// The reference engine first, and compiled code once that is the
    /// shorter way: the default.
    Tiered,
    /// Compiled code from the first file.
    Compiled,
    /// The reference engine only.
    Reference,
}

impl Engine {
    pub const ALL: [Engine; 3] = [Engine::Tiered, Engine::Compiled, Engine::Reference];

    pub fn name(self) -> &'static str {
        match self {
            Engine::Tiered => "tiered",
            Engine::Compiled => "compiled",
            Engine::Reference => "reference",
        }
    }

    pub fn from_name(name: &str) -> Option<Engine> {
        Engine::ALL.into_iter().find(|engine| engine.name() == name)
    }
}

/// Why a description gives no parser.
#[derive(Debug)]
pub enum Error {
    /// It could not be read.
    Load(LoadError),
    /// It says things a plan cannot say yet: each of them.
    Refused(Vec<Unsupported>),
    /// Its plan could not be compiled.
    Compile(CompileError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Load(error) => write!(f, "{error}"),
            Error::Compile(error) => write!(f, "{error}"),
            Error::Refused(constructs) => {
                write!(f, "not said by a plan yet:")?;
                constructs
                    .iter()
                    .try_for_each(|construct| write!(f, "\n  {construct}"))
            }
        }
    }
}

impl std::error::Error for Error {}

/// Why a file was not read.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// The engine gave up.
    Run(plan::Error),
    /// The fields the engine found are not those of a run of the plan.
    Fields(Malformed),
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failed::Run(error) => write!(f, "{error}"),
            Failed::Fields(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Failed {}

/// What runs one plan.
enum Runner {
    Tiered(Tiered),
    Compiled(Program),
    Reference(Plan),
}

impl Runner {
    /// Code compiled for one plan serves the other where they are the same.
    fn new(plan: Plan, engine: Engine, units: &Arc<Units>) -> Result<Runner, CompileError> {
        Ok(match engine {
            Engine::Reference => Runner::Reference(plan),
            Engine::Compiled => Runner::Compiled(units.compile(&plan)?),
            Engine::Tiered => Runner::Tiered(Tiered::new(plan, Arc::clone(units))?),
        })
    }

    fn run(&self, input: &[u8]) -> Result<Option<Parsed>, plan::Error> {
        match self {
            Runner::Tiered(tiered) => tiered.run(input),
            Runner::Compiled(program) => program.run(input),
            Runner::Reference(plan) => plan::run(plan, input),
        }
    }
}

/// The parser of one description.
pub struct Parser {
    lowered: Lowered,
    /// Runs the plan of the description.
    fields: Runner,
    /// Runs the same plan without its fields: checking records nothing,
    /// however many fields a file has.
    bare: Runner,
}

impl Parser {
    /// The parser of the description in this file. What it imports with a
    /// path that starts with `/` is read from `root`.
    pub fn load(description: &Path, root: &Path, engine: Engine) -> Result<Parser, Error> {
        Parser::load_from(description, &[root], engine)
    }

    /// The parser of the description in this file. What it imports with a
    /// path that starts with `/` is looked for in each of these
    /// directories, in the order given, and no import leaves them.
    pub fn load_from<D: AsRef<Path>>(
        description: &Path,
        dirs: &[D],
        engine: Engine,
    ) -> Result<Parser, Error> {
        let library = load_from(description, dirs).map_err(Error::Load)?;
        Parser::new(&library, engine)
    }

    /// The parser of the first description of a library.
    pub fn new(library: &Library, engine: Engine) -> Result<Parser, Error> {
        let lowered = lower(library).map_err(Error::Refused)?;
        let units = Arc::new(Units::new());
        let runner = |plan| Runner::new(plan, engine, &units).map_err(Error::Compile);
        let fields = runner(lowered.plan.clone())?;
        let bare = runner(lowered.plan.bare())?;
        Ok(Parser {
            lowered,
            fields,
            bare,
        })
    }

    /// Instances read at a position, as `type/instance`: the parser does
    /// not read them.
    pub fn unread(&self) -> &[String] {
        &self.lowered.unread
    }

    /// Says how many bytes the parser will read in all, for the engine that
    /// decides when compiling pays.
    pub fn expect(&self, bytes: u64) {
        for runner in [&self.fields, &self.bare] {
            if let Runner::Tiered(tiered) = runner {
                tiered.expect(bytes);
            }
        }
    }

    /// Whether the fields of files are now found by machine code.
    pub fn compiled(&self) -> bool {
        match &self.fields {
            Runner::Tiered(tiered) => tiered.compiled(),
            Runner::Compiled(_) => true,
            Runner::Reference(_) => false,
        }
    }

    /// The fields of a file, or nothing when the file is not what the
    /// description says.
    pub fn fields(&self, input: &[u8]) -> Result<Option<Parsed>, plan::Error> {
        self.fields.run(input)
    }

    /// Whether a file is what the description says: how many of its bytes
    /// the description reads, or nothing. No field is recorded, so this
    /// takes no more memory for a file with many fields. It runs a plan
    /// that is less deep than the one that records fields: at the bound
    /// on depth, a file may be checked and not parsed.
    pub fn check(&self, input: &[u8]) -> Result<Option<usize>, plan::Error> {
        Ok(self.bare.run(input)?.map(|parsed| parsed.end))
    }

    /// Why a file is not what the description says: how far it was read
    /// and what stopped there. Nothing when it is. The reference engine
    /// tells it, whichever engine the parser runs: they agree. It records
    /// the fields, as parsing does, so it may give up where checking does
    /// not.
    pub fn explain(&self, input: &[u8]) -> Result<Option<Why>, plan::Error> {
        let (answer, stopped) = plan::run_explained(&self.lowered.plan, input);
        answer?;
        Ok(stopped.map(|stopped| Why::new(&self.lowered, &stopped, input)))
    }

    /// The last field read by a run that gave these fields
    /// ([`Parser::fields`]), as a path, and where it ends; see
    /// [`Parsed::last`]. Nothing when no field was read.
    pub fn last_read(&self, parsed: &Parsed) -> Option<(String, u64)> {
        let last = parsed.last()?;
        let path = why::path(&self.lowered, &parsed.path(last));
        Some((path, parsed.spans[last].end))
    }

    /// What a file holds: how many of its bytes the description reads and
    /// its data as JSON, or nothing when the file is not what the
    /// description says.
    pub fn parse(&self, input: &[u8]) -> Result<Option<(usize, String)>, Failed> {
        let Some(parsed) = self.fields(input).map_err(Failed::Run)? else {
            return Ok(None);
        };
        let data = json(&self.lowered, &parsed, input).map_err(Failed::Fields)?;
        Ok(Some((parsed.end, data)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_ksy::import::import;

    fn parser(source: &str, engine: Engine) -> Parser {
        let library = Library {
            roots: vec![import(source).unwrap()],
            imports: vec![Vec::new()],
        };
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}"))
    }

    fn sample(name: &str) -> Vec<u8> {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../trame-core/tests/data");
        std::fs::read(format!("{data}/{name}")).unwrap()
    }

    const PNG: &str = include_str!("../tests/data/png.ksy");
    const RIFF: &str = include_str!("../tests/data/riff.ksy");
    const MIXED: &str = include_str!("../tests/data/mixed.ksy");

    /// A file of the format of `mixed.ksy`: every way a field is read.
    fn mixed() -> Vec<u8> {
        let mut input = b"MIX\x02".to_vec();
        // One bit set, then 101, then 0110.
        input.push(0b1101_0110);
        input.extend(b"\x05ab   ");
        input.extend("\u{e9}t\u{e9}\0".as_bytes());
        input.extend(1.5f32.to_le_bytes());
        input.extend([3, 1, 7, 2, 0xfe, 0xff, 3, 9, 10]);
        input.extend([0x00, 0xff]);
        input
    }

    const MIXED_DATA: &str = concat!(
        r#"{"magic":"4d4958","version":2,"#,
        r#""flags":{"compressed":true,"level":{"name":"high","value":5},"spare":6},"#,
        r#""head":{"name_size":5},"name":"ab","title":"été","ratio":1.5,"count":3,"#,
        r#""records":[{"kind":{"name":"small","value":1},"value":7},"#,
        r#"{"kind":{"name":"wide","value":2},"value":-2},"#,
        r#"{"kind":{"name":"pair","value":3},"value":{"left":9,"right":10}}],"#,
        r#""rest":"00ff"}"#
    );

    #[test]
    fn the_data_of_a_file_is_the_same_whichever_engine_ran() {
        let files = [
            (MIXED, mixed()),
            (PNG, sample("tiny.png")),
            (RIFF, sample("tiny.wav")),
        ];
        for (description, input) in &files {
            let data = |engine| parser(description, engine).parse(input).unwrap();
            let reference = data(Engine::Reference).expect("no match");
            assert_eq!(reference.0, input.len());
            assert!(reference.1.len() > 100, "{}", reference.1);
            for engine in Engine::ALL {
                assert_eq!(data(engine), Some(reference.clone()), "{engine:?}");
            }
        }
        let data = parser(MIXED, Engine::Compiled).parse(&mixed()).unwrap();
        assert_eq!(data, Some((mixed().len(), MIXED_DATA.to_string())));
    }

    #[test]
    fn a_file_that_is_not_what_the_description_says_gives_nothing() {
        for engine in Engine::ALL {
            let parser = parser(PNG, engine);
            assert_eq!(parser.parse(&sample("tiny.wav")), Ok(None), "{engine:?}");
            assert_eq!(parser.check(&sample("tiny.wav")), Ok(None), "{engine:?}");
            assert_eq!(
                parser.check(&sample("tiny.png")),
                Ok(Some(85)),
                "{engine:?}"
            );
            assert_eq!(parser.fields(&sample("tiny.png")).unwrap().unwrap().end, 85);
            assert!(parser.unread().is_empty());
        }
    }

    /// Why a file is not what a description says, one line for each thing
    /// that could not go on.
    fn explained(source: &str, input: &[u8]) -> Vec<String> {
        let parser = parser(source, Engine::Reference);
        assert_eq!(parser.check(input), Ok(None), "{source}");
        parser.explain(input).unwrap().expect("a reason").lines()
    }

    /// A description with these fields and types.
    fn described(rest: &str) -> String {
        format!("meta:\n  id: t\n  endian: le\n{rest}")
    }

    #[test]
    fn each_reason_is_told_from_a_description() {
        let cases: [(&str, &[u8], &[&str]); 9] = [
            (
                "seq:\n  - id: magic\n    contents: AB\n",
                b"AC",
                &["at byte 0, in magic: expected the bytes 41 42 (\"AB\"), found 41 43 (\"AC\")"],
            ),
            (
                "seq:\n  - id: a\n    type: u1\n  - id: n\n    type: u4\n",
                b"123",
                &["at byte 1, in n: the end comes too soon: 4 bytes wanted, 2 left"],
            ),
            (
                "seq:\n  - id: a\n    type: u1\n    valid: 7\n",
                b"\x08",
                &["at byte 1, after a: a check does not hold"],
            ),
            (
                "seq:\n  - id: a\n    type: u1\n    enum: e\n    valid:\n      in-enum: true\n\
                 enums:\n  e:\n    1: one\n",
                b"\x09",
                &["at byte 1, after a: 9 is not one of the values allowed"],
            ),
            (
                "seq:\n  - id: all\n    type: nothing\n    repeat: eos\n\
                 types:\n  nothing:\n    seq: []\n",
                b"x",
                &[
                    "at byte 0, in all: a repetition does not move: an element takes no byte",
                    "or at byte 0, in all: 1 byte left where the end should be",
                ],
            ),
            // An instance that the sequence asks for.
            (
                "seq:\n  - id: a\n    type: u1\n  - id: x\n    size: far\n\
                 instances:\n  far:\n    pos: a\n    type: u1\n",
                b"\x09",
                &["at byte 1, after a: far is read at byte 9, past the end of the file at byte 1"],
            ),
            (
                "seq:\n  - id: n\n    type: s1\n  - id: all\n    size: n\n",
                b"\xff",
                &["at byte 1, in all: a length or a count of -1"],
            ),
            (
                "seq:\n  - id: n\n    type: u1\n  - id: all\n    type: u1\n\
                 \x20   repeat: expr\n    repeat-expr: n\n",
                b"\x05ab",
                &["at byte 1, in all: 5 elements are asked for and 2 bytes are left"],
            ),
            // Where an instance is read, and in what.
            (
                "seq:\n  - id: a\n    type: u1\n  - id: x\n    size: far.n\n\
                 instances:\n  far:\n    pos: 1\n    type: pair\n\
                 types:\n  pair:\n    seq:\n      - id: m\n        contents: z\n\
                 \x20     - id: n\n        type: u1\n",
                b"abc",
                &["at byte 1, in far/m: expected the bytes 7a (\"z\"), found 62 (\"b\")"],
            ),
        ];
        for (rest, input, lines) in cases {
            assert_eq!(explained(&described(rest), input), lines, "{rest}");
        }
    }

    #[test]
    fn a_field_is_named_by_its_path() {
        let source = described(
            "\
seq:
  - id: boxes
    type: box
    repeat: eos
types:
  box:
    seq:
      - id: items
        type: item
        repeat: expr
        repeat-expr: 2
  item:
    seq:
      - id: mark
        contents: m
      - id: value
        type: u1
",
        );
        // The second item of the third box.
        let input = b"m1m2m3m4m5x6";
        assert_eq!(
            explained(&source, input),
            ["at byte 10, in boxes/2/items/1/mark: \
              expected the bytes 6d (\"m\"), found 78 (\"x\")"]
        );
        let parser = parser(&source, Engine::Reference);
        let why = parser.explain(input).unwrap().unwrap();
        assert_eq!(why.at, 10);
        assert_eq!(why.tries[0].field, "boxes/2/items/1/mark");
        assert_eq!(why.tries[0].after, None);
        assert_eq!(why.to_string(), why.lines().join("; "));
        // A file that matches has nothing to explain, and says its last
        // field.
        let input = b"m1m2m3m4";
        assert_eq!(parser.explain(input), Ok(None));
        let parsed = parser.fields(input).unwrap().unwrap();
        let last = Some(("boxes/1/items/1/value".to_string(), 8));
        assert_eq!(parser.last_read(&parsed), last);
    }

    #[test]
    fn compiled_code_takes_over_when_that_pays_and_the_data_stays() {
        let input = mixed();
        let always = parser(MIXED, Engine::Compiled);
        let never = parser(MIXED, Engine::Reference);
        let tiered = parser(MIXED, Engine::Tiered);
        assert!(always.compiled());
        assert!(!never.compiled());
        // One small file is read sooner by the reference engine.
        assert!(!tiered.compiled());
        let expected = Some((input.len(), MIXED_DATA.to_string()));
        assert_eq!(tiered.parse(&input).unwrap(), expected);
        assert!(!tiered.compiled());
        // Many more bytes to come: compiling pays. Saying so to the others
        // changes nothing.
        for parser in [&always, &never, &tiered] {
            parser.expect(1 << 40);
        }
        assert_eq!(tiered.parse(&input).unwrap(), expected);
        assert!(tiered.compiled());
        assert_eq!(tiered.parse(&input).unwrap(), expected);
        assert_eq!(never.parse(&input).unwrap(), expected);
        assert!(always.compiled());
        assert!(!never.compiled());

        // Checking runs another plan, with no field: however much of it
        // there is, the code that finds fields is not compiled for it.
        let checker = parser(MIXED, Engine::Tiered);
        checker.expect(1 << 40);
        for _ in 0..3 {
            assert_eq!(checker.check(&input), Ok(Some(input.len())));
        }
        assert!(!checker.compiled());
        // The first file tells what reading costs, the second is compiled.
        assert_eq!(checker.parse(&input).unwrap(), expected);
        assert_eq!(checker.parse(&input).unwrap(), expected);
        assert!(checker.compiled());
    }

    #[test]
    fn engines_have_names() {
        let names = Engine::ALL.map(Engine::name);
        assert_eq!(names, ["tiered", "compiled", "reference"]);
        for engine in Engine::ALL {
            assert_eq!(Engine::from_name(engine.name()), Some(engine));
        }
        assert_eq!(Engine::from_name("Tiered"), None);
        assert_eq!(Engine::from_name(""), None);
    }

    #[test]
    fn an_engine_that_gives_up_is_an_error_and_says_why() {
        // A structure inside itself, deeper than a run goes.
        let source = "
meta:
  id: deep
seq:
  - id: more
    type: u1
  - id: inner
    type: deep
    if: more == 1
";
        let input = vec![1; 5000];
        for engine in Engine::ALL {
            let parser = parser(source, engine);
            let error = parser.parse(&input).unwrap_err();
            assert_eq!(error, Failed::Run(plan::Error::TooDeep), "{engine:?}");
            assert_eq!(parser.check(&input), Err(plan::Error::TooDeep));
            assert_eq!(parser.explain(&input), Err(plan::Error::TooDeep));
            assert_eq!(error.to_string(), plan::Error::TooDeep.to_string());
            let data = parser.parse(&[1, 1, 0]).unwrap().unwrap();
            let expected = r#"{"more":1,"inner":{"more":1,"inner":{"more":0}}}"#;
            assert_eq!(data, (3, expected.to_string()));
        }
        let fields = Failed::Fields(Malformed {
            span: 2,
            what: "not bytes of the input",
        });
        assert_eq!(fields.to_string(), "field 2: not bytes of the input");
    }

    #[test]
    fn what_is_read_at_a_position_is_the_same_whichever_engine_ran() {
        let source = "
meta:
  id: t
  endian: le
seq:
  - id: count
    type: u1
  - id: entries
    type: entry
    repeat: expr
    repeat-expr: count
  - id: names
    type: names
    size: 4
instances:
  size:
    pos: _io.size - 2
    type: u2
types:
  names:
    seq:
      - id: first
        type: u1
  entry:
    seq:
      - id: at
        type: u1
      - id: len
        type: u1
    instances:
      body:
        pos: at
        size: len
        if: len != 0
      flag:
        io: _root._io
        pos: 0
        type: b1
";
        let input = [2, 5, 3, 9, 0, b'a', b'b', b'c', b'd', 1, 2];
        let expected = concat!(
            r#"{"count":2,"entries":[{"at":5,"len":3,"body":"616263","flag":false},"#,
            r#"{"at":9,"len":0,"flag":false}],"names":{"first":97},"size":513}"#
        );
        for engine in Engine::ALL {
            let parser = parser(source, engine);
            assert!(parser.unread().is_empty());
            let data = parser.parse(&input).unwrap();
            assert_eq!(data, Some((9, expected.to_string())), "{engine:?}");
            assert_eq!(parser.check(&input), Ok(Some(9)), "{engine:?}");
            // A body past the end of the file: nothing asks for it, and
            // the file is without it.
            let mut past = input;
            past[1] = 9;
            let with = r#"{"at":5,"len":3,"body":"616263","#;
            let without = expected.replace(with, r#"{"at":9,"len":3,"#);
            assert_eq!(parser.parse(&past), Ok(Some((9, without))), "{engine:?}");
            assert_eq!(parser.check(&past), Ok(Some(9)), "{engine:?}");
        }
    }

    #[test]
    fn a_list_that_points_back_at_itself_is_an_error_and_not_a_hang() {
        // Each node says where the next one is, and 0 ends the list.
        let source = "
meta:
  id: list
seq:
  - id: node
    type: node
types:
  node:
    seq:
      - id: next
        type: u1
    instances:
      then:
        pos: next
        type: node
        if: next != 0
";
        for engine in Engine::ALL {
            let parser = parser(source, engine);
            assert!(parser.unread().is_empty());
            // A node that is its own next, and two that are each other's.
            for input in [&[1, 1][..], &[1, 2, 1]] {
                let gave_up = Err(Failed::Run(plan::Error::TooDeep));
                assert_eq!(parser.parse(input), gave_up, "{engine:?}");
                assert_eq!(parser.check(input), Err(plan::Error::TooDeep));
            }
            let expected = r#"{"node":{"next":2,"then":{"next":1,"then":{"next":0}}}}"#;
            let data = parser.parse(&[2, 0, 1]).unwrap();
            assert_eq!(data, Some((1, expected.to_string())), "{engine:?}");
        }
    }

    #[test]
    fn a_description_that_gives_no_parser_says_why() {
        let source = "
meta:
  id: t
seq:
  - id: kind
    type: str
    size: 1
    encoding: ASCII
  - id: body
    type:
      switch-on: kind.to_i
      cases:
        kind: u1
instances:
  far:
    pos: 0
    size: 1
    process: zlib
";
        let library = Library {
            roots: vec![import(source).unwrap()],
            imports: vec![Vec::new()],
        };
        for engine in Engine::ALL {
            let Err(error) = Parser::new(&library, engine) else {
                panic!("a parser");
            };
            let expected = "\
not said by a plan yet:
  t/body: expr/string: to_i
  t/body: switch/case that is not a constant";
            assert_eq!(error.to_string(), expected);
            assert!(matches!(error, Error::Refused(constructs) if constructs.len() == 2));
        }
        // An instance that a plan cannot read is left unread, and said to
        // be.
        let source = source
            .replace("kind: u1", "1: u1")
            .replace("type: str", "type: u1");
        let source = source.replace("    size: 1\n    encoding: ASCII\n", "");
        let parser = parser(&source, Engine::Reference);
        assert_eq!(parser.unread(), ["t/far"]);
        assert_eq!(
            parser.parse(&[1, 2]).unwrap().unwrap().1,
            r#"{"kind":1,"body":2}"#
        );

        let missing = Path::new("/nowhere/at/all.ksy");
        let Err(error) = Parser::load(missing, Path::new("/"), Engine::Reference) else {
            panic!("a parser");
        };
        assert!(matches!(error, Error::Load(_)));
        assert!(
            error.to_string().starts_with("/nowhere/at/all.ksy: "),
            "{error}"
        );
    }
}
