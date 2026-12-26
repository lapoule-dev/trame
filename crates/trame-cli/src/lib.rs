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
//! A first type that has parameters is given a value for each when its
//! parser is made ([`Parser::with_params`]), by name; without them there is
//! no parser, and the error says what each takes.
//!
//! A description that means nothing somewhere gives no parser either: a
//! condition that is a number, a field that is not there. The error says all
//! that is wrong and where ([`Error::Faults`]). What is only unusual, as the
//! name of an encoding that nobody else writes so, is told by
//! [`Parser::warnings`].
//!
//! One parser is shared by as many threads as there are:
//! [`batch::in_order`] reads many files side by side, and tells what each
//! holds in their order.
//!
//! A file that is not what the description says is explained by
//! [`Parser::explain`]: where the reference engine stopped, in which field
//! and why.
//!
//! An instance read at a position that cannot be read in a file, and that
//! nothing the file needs asks for, is not in the data of the file, and
//! the file is still what the description says. [`Parser::data`] and
//! [`Parser::check_told`] say which those are, for this file: where each
//! would be in the data, its name and why. They are not the instances
//! that no file has, [`Parser::unread`], which the plan cannot read yet.
//!
//! What the description computes (`value`) is in the data too, worked out
//! once the fields are found ([`trame_core::computed`]): no engine has a
//! part in it. An instance that cannot be worked out is not in the data,
//! and [`Data::uncomputed`] says which, where and why. Checking a file
//! computes nothing.
//!
//! A description may decode bytes with a function that it names and does
//! not define (`process: nested.custom_fx(7)`). It is written in Rust and
//! given to the parser by that name, with [`Parser::new_with`] or
//! [`Parser::load_with`]: no program is started for it and no code is
//! loaded. A parser that is not given one that its description names is
//! not made, and the error says which and where it is used.
//!
//! ```
//! use trame_cli::{Arg, Engine, Functions, Parser};
//! # use trame_core::model::Library;
//! # let source = "
//! # meta: {id: t}
//! # seq:
//! #   - {id: key, type: u1}
//! #   - {id: word, size: 4, process: 'my.shift(key, true)'}
//! # ";
//! # let library = Library {
//! #     roots: vec![trame_ksy::import::import(source).unwrap()],
//! #     imports: vec![Vec::new()],
//! # };
//! // - {id: key, type: u1}
//! // - {id: word, size: 4, process: 'my.shift(key, true)'}
//! let functions = Functions::new().with("my.shift", |args| match *args {
//!     [Arg::Int(by), Arg::Bool(_)] => Ok(Box::new(move |bytes: &[u8]| {
//!         Ok(bytes.iter().map(|byte| byte.wrapping_add(by as u8)).collect())
//!     })),
//!     _ => Err("it takes a number and a boolean".into()),
//! });
//! let parser = Parser::new_with(&library, &[], Engine::Tiered, &functions).unwrap();
//! let (_, data) = parser.parse(b"\x01v`qo").unwrap().unwrap();
//! assert_eq!(data, r#"{"key":1,"word":"77617270"}"#);
//! ```
//!
//! A description that says `ks-opaque-types: true` may name types that it
//! does not define. What reads one is given the same way, by the name of the
//! type ([`Functions::with_type`]): it is written in Rust ([`Reader`]), or is
//! the parser of another description ([`Parser::into_type`],
//! [`Parser::type_of`]).
//!
//! A program may carry formats that are ready: their descriptions are lowered
//! and compiled when it is built ([`formats`]). [`Parser::known`] gives the
//! parser of one by its name.

#![forbid(unsafe_code)]

pub mod batch;
pub mod corpus;
pub mod each;
pub mod formats;
pub mod given;
mod marks;
pub mod parquet;
mod relations;
mod scribe;
mod told;
mod types;
mod why;
mod write;

pub use relations::{Chosen, NotSo, Relations, Unheld};
pub use scribe::Wrote;
pub use told::Told;
pub use trame_core::computed::{TooMuch, Uncomputed};
pub use trame_core::contents::{Column, Contents, Event, Item, Kind};
pub use trame_core::found::Found;
pub use trame_core::lower::{LeftOut, Misfit, Missing, Unexplained, Unfit, Value};
pub use trame_core::plan::{Arg, BothWays, Function, Functions, Left, NotRead, Reader};
use trame_core::write::Kept;
pub use trame_core::write::{Among, Change, Comes, Dropped, Other, Put, Rest, Unsaid};
pub use trame_ksy::check::Fault;
pub use why::{Tried, Why};
pub use write::{Edit, Made, Making, NotWritten, Rewritten};

use scribe::Scribe;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use trame_core::computed::Known;
use trame_core::contents::{
    self, Filled, Json, Malformed, Pass, Shown, Unwritten, contents, with_computed,
};
use trame_core::lower::{Field, Given, Lowered, Reading, Unsupported, lower_given};
use trame_core::model::{Library, Meaning, tree::Tree};
use trame_core::plan::{self, Parsed, Plan, Ready, Span, Trees};
use trame_core::typing;
use trame_jit::tier::Tiered;
use trame_jit::{CompileError, Program, Units};
use trame_ksy::check::{self, Refused, check_from};
use trame_ksy::load::LoadError;
use trame_ksy::relations::table;

/// What runs the plan of a description, and makes files from their values.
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
    /// It means nothing somewhere.
    Faults {
        /// All that is wrong, each thing with its place.
        faults: Vec<Fault>,
        /// What the importer says of the first file that it does not take
        /// in, when it refuses one.
        load: Option<LoadError>,
    },
    /// Its first type has parameters, and the values given are not one
    /// that each takes: every name that does not fit, and why.
    Params {
        /// The name of the first type.
        ty: String,
        unfit: Vec<Unfit>,
    },
    /// It says things a plan cannot say yet: each of them.
    Refused(Vec<Unsupported>),
    /// Its plan could not be compiled.
    Compile(CompileError),
    /// It decodes with functions, or names types that it does not define,
    /// which the parser was not given: each, at every place that needs it,
    /// those that only an instance needs included. The functions come first.
    NotGiven(Vec<NotGiven>),
    /// The program carries no format of this name ([`formats`]).
    NotKnown(String),
    /// What the program carries of a format cannot be read.
    Carried(formats::Damaged),
}

/// What a function that a description names is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// It decodes the bytes of a field (`process`).
    Decodes,
    /// It reads a type that the description does not define.
    Reads,
}

/// A function that a description names and that a parser was not given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotGiven {
    pub does: Does,
    /// The name that `process` gives it, or that of the type, as they are
    /// written.
    pub function: String,
    /// The field that it decodes or reads, as `type/field`.
    pub at: String,
}

impl fmt::Display for NotGiven {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.function)
    }
}

/// What is wrong in a library that comes from no file: a description is
/// named by its first type.
fn faults(library: &Library) -> Vec<Fault> {
    let fault = |file: usize, at: String, warning: bool, said: String| Fault {
        file: PathBuf::from(&library.roots[file].id),
        line: 0,
        column: 0,
        at: Some(at),
        warning,
        said,
    };
    let types = typing::faults(library).into_iter();
    let types = types.map(|one| {
        fault(
            one.file,
            one.path(),
            one.is_warning(),
            one.wrong.to_string(),
        )
    });
    let tree = Tree::new(library);
    let relations = trame_ksy::relations::faults(&tree);
    let relations = relations.map(|one| fault(one.file, one.path(), false, one.said));
    types.chain(relations).collect()
}

fn checked<D: AsRef<Path>>(description: &Path, dirs: &[D]) -> Result<check::Checked, Error> {
    check_from(description, dirs).map_err(|refused| match refused {
        Refused::Load { error, .. } => Error::Load(error),
        Refused::Faults { faults, load } => Error::Faults { faults, load },
    })
}

/// Every plan that a parser of a description may run: the one that finds the
/// fields, then those that check.
fn plans(lowered: &Lowered) -> Vec<Plan> {
    let mut plans = vec![lowered.plan.clone()];
    if !lowered.plan.hands_trees() {
        plans.push(marks::marks(lowered));
        plans.push(lowered.plan.bare());
    }
    plans
}

/// The functions that a plan calls and that are not among those given.
fn not_given(plan: &Plan, functions: &Functions) -> Vec<NotGiven> {
    let decode = plan.functions().into_iter();
    let decode = decode.filter(|called| !functions.has(called.function));
    let read = plan.types().into_iter();
    let read = read.filter(|called| !functions.has_type(called.function));
    let decode = decode.map(|called| (Does::Decodes, called));
    let missing = decode.chain(read.map(|called| (Does::Reads, called)));
    let told = missing.map(|(does, called)| NotGiven {
        does,
        function: called.function.into(),
        at: match called.field {
            Some(field) => plan.fields[field as usize].clone(),
            None => plan.rules[called.rule].name.clone(),
        },
    });
    told.collect()
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Load(error) => write!(f, "{error}"),
            Error::Carried(error) => write!(f, "{error}"),
            Error::NotKnown(name) => write!(
                f,
                "not a format that this program knows: {name} (`trame formats` lists them)"
            ),
            Error::Faults { faults, .. } => {
                write!(f, "wrong in the description:")?;
                faults.iter().try_for_each(|one| write!(f, "\n  {one}"))
            }
            Error::Compile(error) => write!(f, "{error}"),
            Error::Params { ty, unfit } => {
                write!(f, "the parameters of {ty}:")?;
                unfit.iter().try_for_each(|one| write!(f, "\n  {one}"))
            }
            Error::Refused(constructs) => {
                write!(f, "not said by a plan yet:")?;
                constructs
                    .iter()
                    .try_for_each(|construct| write!(f, "\n  {construct}"))
            }
            Error::NotGiven(missing) => {
                let titles = [
                    (Does::Decodes, "functions of `process` that were not given:"),
                    (
                        Does::Reads,
                        "types that are not defined, and that nothing was given to read:",
                    ),
                ];
                let mut lines = Vec::new();
                for (does, title) in titles {
                    let mut of = missing.iter().filter(|one| one.does == does).peekable();
                    lines.extend(of.peek().map(|_| title.to_string()));
                    lines.extend(of.map(|one| format!("  {one}")));
                }
                f.write_str(&lines.join("\n"))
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
    /// A text that the description reads is worth nothing.
    NoValue(NoValue),
    /// What its description computes takes too many steps to work out.
    Computed(TooMuch),
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failed::Run(error) => write!(f, "{error}"),
            Failed::Fields(error) => write!(f, "{error}"),
            Failed::NoValue(error) => write!(f, "{error}"),
            Failed::Computed(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Failed {}

/// A text that a description reads and that is worth nothing it can be
/// given as: `1e999` where a number is meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoValue {
    /// The names that lead to it, joined by `/`.
    pub path: String,
    /// The first of its bytes: in the file, or in the stream that `path`
    /// was found in.
    pub at: u64,
    pub what: &'static str,
}

impl fmt::Display for NoValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, at byte {}: {}", self.path, self.at, self.what)
    }
}

impl std::error::Error for NoValue {}

/// What runs one plan.
enum Runner {
    Tiered(Box<Tiered>),
    Compiled(Program),
    Reference(Box<Ready>, Functions),
}

impl Runner {
    /// Code compiled for one plan serves the other where they are the same.
    fn new(
        plan: Plan,
        engine: Engine,
        units: &Arc<Units>,
        functions: &Functions,
    ) -> Result<Runner, CompileError> {
        let functions = functions.clone();
        Ok(match engine {
            Engine::Reference => {
                let ready = Ready::new(plan).map_err(CompileError::Plan)?;
                Runner::Reference(Box::new(ready), functions)
            }
            Engine::Compiled => Runner::Compiled(units.compile(&plan)?.with_functions(functions)),
            Engine::Tiered => {
                let tiered = Tiered::new(plan, Arc::clone(units))?;
                Runner::Tiered(Box::new(tiered.with_functions(functions)))
            }
        })
    }

    /// See [`Parser::expect`].
    fn expect(&self, bytes: u64) {
        if let Runner::Tiered(tiered) = self {
            tiered.expect(bytes);
        }
    }

    fn run(&self, input: &[u8]) -> Result<Option<Parsed>, plan::Error> {
        match self {
            Runner::Tiered(tiered) => tiered.run(input),
            Runner::Compiled(program) => program.run(input),
            Runner::Reference(plan, functions) => {
                let most = plan::most_steps(input.len());
                plan.run_with(input, most, functions).0
            }
        }
    }

    /// Runs the plan inside another run, within what is left of it.
    fn run_inside(&self, input: &[u8], left: &mut Left) -> Result<Option<Parsed>, plan::Error> {
        match self {
            Runner::Tiered(tiered) => tiered.run_inside(input, left),
            Runner::Compiled(program) => program.run_inside(input, left),
            Runner::Reference(plan, functions) => plan.run_inside(input, functions, left).0,
        }
    }
}

/// What a file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    /// How many bytes of the file the description reads.
    pub end: usize,
    /// Where the last byte that is read ends: past `end` when instances are
    /// read at positions that are.
    pub furthest: usize,
    /// The data, as JSON.
    pub json: String,
    /// The instances that are not in the data: they could not be read in
    /// this file, and nothing asked for them. In the order of the data.
    pub left_out: Vec<LeftOut>,
    /// The computed instances that are not in the data: they could not be
    /// worked out for this file.
    pub uncomputed: Vec<Uncomputed>,
    /// The bytes that the description says nothing explains. They are in the
    /// data as any bytes are.
    pub unexplained: Vec<Unexplained>,
}

/// What a file holds, in memory.
#[derive(Clone, Debug, PartialEq)]
pub struct Values<'a> {
    pub contents: Contents<'a>,
    /// As in [`Data`].
    pub left_out: Vec<LeftOut>,
    /// As in [`Data`].
    pub uncomputed: Vec<Uncomputed>,
}

/// What checking a file gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// How many bytes of the file the description reads.
    pub end: usize,
    /// The instances left out of the file, in the order of its data. Or
    /// why they are not told: the fields that say where they are make a
    /// plan deeper, the engine gave up on it, and the plan with no field
    /// says that the file matches.
    pub left_out: Result<Vec<LeftOut>, plan::Error>,
}

/// The parser of one description. What it compiles, it compiles on as many
/// threads as there are cores: files wait for it.
pub struct Parser {
    lowered: Arc<Lowered>,
    /// The description as it was given.
    library: Arc<Library>,
    /// The same as it is stored, when `library` may be empty because
    /// nothing is computed with it.
    stored: Option<&'static [u8]>,
    /// The description, read from there when something first needs it.
    described: OnceLock<Option<Library>>,
    /// What is known of it, for all the files that are written.
    writes: OnceLock<Arc<Kept>>,
    /// What each parameter of its first type was given, and by what name.
    given: Vec<trame_core::expr::Value>,
    params: Vec<(String, Value)>,
    warnings: Vec<Fault>,
    /// What is known of what the description computes, with what each
    /// parameter of its first type was: it gives the data of a structure
    /// too while a file is read, to the functions that are handed one.
    shown: Arc<Shown>,
    /// What tells the values of a file from its fields, when they say them.
    pass: Option<Pass>,
    /// Whether an instance may be left out of a file.
    leaves: bool,
    /// Runs the plan of the description.
    fields: Runner,
    /// Runs the same plan with only the fields that say which instances
    /// were left out and where: checking records nothing else, however
    /// many fields a file has. Made when a file is first checked.
    marks: OnceLock<Option<Runner>>,
    /// Runs it with no field at all, for a file on which the one above
    /// gave up: made when one first does.
    bare: OnceLock<Option<Runner>>,
    /// How many bytes will be read in all, as far as is known.
    expected: AtomicU64,
    engine: Engine,
    units: Arc<Units>,
    /// Makes files from their values.
    scribe: Scribe,
    /// Those that the description names, and any other it was given.
    functions: Functions,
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
        Parser::load_with_params(description, dirs, &[], engine)
    }

    /// As [`Parser::load_from`], with a value for each parameter of the
    /// first type: see [`Parser::with_params`].
    pub fn load_with_params<D: AsRef<Path>>(
        description: &Path,
        dirs: &[D],
        params: &[(String, Value)],
        engine: Engine,
    ) -> Result<Parser, Error> {
        Parser::load_with(description, dirs, params, engine, &Functions::new())
    }

    /// As [`Parser::load_from`], with all that a description may need from
    /// outside: see [`Parser::new_with`].
    pub fn load_with<D: AsRef<Path>>(
        description: &Path,
        dirs: &[D],
        params: &[(String, Value)],
        engine: Engine,
        functions: &Functions,
    ) -> Result<Parser, Error> {
        let checked = checked(description, dirs)?;
        Parser::made(checked.library, checked.warnings, params, engine, functions)
    }

    /// As [`Parser::load_from`], for a description that is at the path of a
    /// format in one of these directories, as those that it imports may be:
    /// with what trame knows of it and that it does not say
    /// ([`trame_ksy::relations::table`]), as the formats that a program
    /// carries.
    pub fn load_format<D: AsRef<Path>>(
        description: &Path,
        dirs: &[D],
        engine: Engine,
    ) -> Result<Parser, Error> {
        let mut checked = checked(description, dirs)?;
        table::known()
            .and_then(|known| {
                let formats = table::formats(&checked.files, dirs);
                table::give(&mut checked.library, &formats, &known)
            })
            .map_err(Error::Load)?;
        let functions = &Functions::new();
        Parser::made(checked.library, checked.warnings, &[], engine, functions)
    }

    /// The parser of the first description of a library.
    pub fn new(library: &Library, engine: Engine) -> Result<Parser, Error> {
        Parser::with_params(library, &[], engine)
    }

    /// The parser of the first description of a library, with a value for
    /// each parameter of its first type, by name: exactly one for each. The
    /// values are constants of the parser, which reads every file with
    /// them.
    pub fn with_params(
        library: &Library,
        params: &[(String, Value)],
        engine: Engine,
    ) -> Result<Parser, Error> {
        Parser::new_with(library, params, engine, &Functions::new())
    }

    /// As [`Parser::with_params`], with the functions that `process` names,
    /// and those that read the types which are not defined. One that is given
    /// and that no description names is passed over.
    pub fn new_with(
        library: &Library,
        params: &[(String, Value)],
        engine: Engine,
        functions: &Functions,
    ) -> Result<Parser, Error> {
        let (warnings, faults): (Vec<_>, _) =
            faults(library).into_iter().partition(|one| one.warning);
        if !faults.is_empty() {
            return Err(Error::Faults { faults, load: None });
        }
        Parser::made(library.clone(), warnings, params, engine, functions)
    }

    /// The parser of a library that means something.
    fn made(
        library: Library,
        warnings: Vec<Fault>,
        params: &[(String, Value)],
        engine: Engine,
        functions: &Functions,
    ) -> Result<Parser, Error> {
        let given = Given::of(&library, params).map_err(|unfit| {
            let first = library.roots.first();
            Error::Params {
                ty: first.map_or_else(String::new, |first| first.id.clone()),
                unfit,
            }
        })?;
        let lowered = lower_given(&given).map_err(Error::Refused)?;
        let missing = not_given(&lowered.plan, functions);
        if !missing.is_empty() {
            return Err(Error::NotGiven(missing));
        }
        let given = given.values().to_vec();
        let units = Units::new().side_by_side(batch::cores());
        let mut parser = Parser::start((library, lowered), given, engine, functions, units)?;
        parser.warnings = warnings;
        parser.params = params.to_vec();
        Ok(parser)
    }

    /// What each field of the plan is, in the order of its fields.
    pub fn lowered(&self) -> &Lowered {
        &self.lowered
    }

    /// The description that the parser was made of, with those it imports.
    /// Nothing when the program carries it and it cannot be read.
    ///
    /// ```
    /// use trame_cli::{Engine, Parser};
    /// # use trame_core::model::Library;
    /// # let source = "
    /// # meta: {id: t}
    /// # seq: [{id: size, type: u1}]
    /// # ";
    /// # let library = Library::alone(trame_ksy::import::import(source).unwrap());
    /// let parser = Parser::new(&library, Engine::Reference).unwrap();
    /// assert_eq!(parser.library(), Some(&library));
    /// ```
    pub fn library(&self) -> Option<&Library> {
        self.described().ok()
    }

    /// The parser of a library that was lowered with these values for the
    /// parameters of its first type, whose code is shared through `units`.
    /// The library is asked for nothing when nothing is computed with it.
    fn start(
        (library, lowered): (Library, Lowered),
        given: Vec<trame_core::expr::Value>,
        engine: Engine,
        functions: &Functions,
        units: Units,
    ) -> Result<Parser, Error> {
        let (library, lowered) = (Arc::new(library), Arc::new(lowered));
        let shown = Shown::new(Arc::clone(&library), Arc::clone(&lowered), given.clone());
        let shown = Arc::new(shown);
        let trees = lowered.plan.hands_trees();
        let functions = match trees {
            true => functions
                .clone()
                .telling(Arc::clone(&shown) as Arc<dyn Trees>),
            false => functions.clone(),
        };
        let units = Arc::new(units);
        let fields = Runner::new(lowered.plan.clone(), engine, &units, &functions);
        let fields = fields.map_err(Error::Compile)?;
        let mark = |field: &Field| matches!(field.reading, Reading::LeftOut(_));
        Ok(Parser {
            library,
            stored: None,
            described: OnceLock::new(),
            writes: OnceLock::new(),
            given,
            params: Vec::new(),
            warnings: Vec::new(),
            pass: Pass::of(&lowered, shown.known().map(|known| &**known)),
            shown,
            leaves: lowered.fields.iter().any(mark),
            lowered,
            fields,
            marks: OnceLock::new(),
            bare: OnceLock::new(),
            expected: AtomicU64::new(0),
            engine,
            scribe: Scribe::new(engine, Arc::clone(&units)),
            units,
            functions,
        })
    }

    /// What is unusual in the description, and refuses nothing.
    pub fn warnings(&self) -> &[Fault] {
        &self.warnings
    }

    /// Instances read at a position, as `type/instance`: the parser does
    /// not read them, in any file.
    pub fn unread(&self) -> &[String] {
        &self.lowered.unread
    }

    /// Whether a field is a text that may hold fields: they are what stands
    /// for something else in it, and the field is one value.
    pub fn is_one_text(&self, field: u32) -> bool {
        let field = self.lowered.fields.get(field as usize);
        field.is_some_and(|field| field.reading == Reading::Means(Meaning::Text))
    }

    /// The instances left out of a file by a run that gave these fields
    /// ([`Parser::fields`]): those that could not be read in it, and that
    /// nothing asked for.
    pub fn left_out(&self, parsed: &Parsed) -> Vec<LeftOut> {
        match self.leaves {
            true => self.lowered.left_out(parsed),
            false => Vec::new(),
        }
    }

    /// The bytes of a file that its description says nothing explains, by a
    /// run that gave these fields ([`Parser::fields`]).
    pub fn unexplained(&self, parsed: &Parsed) -> Vec<Unexplained> {
        self.lowered.unexplained(parsed)
    }

    /// Says how many bytes the parser will read in all, for the engine that
    /// decides when compiling pays.
    pub fn expect(&self, bytes: u64) {
        self.expected.store(bytes, Ordering::Relaxed);
        let made = [&self.marks, &self.bare].map(|made| made.get().and_then(Option::as_ref));
        for runner in made.into_iter().flatten().chain([&self.fields]) {
            runner.expect(bytes);
        }
    }

    /// What runs another plan of the same description: made once, unless it
    /// cannot be.
    fn other<'a>(
        &self,
        made: &'a OnceLock<Option<Runner>>,
        plan: impl FnOnce() -> Plan,
    ) -> Option<&'a Runner> {
        let runner = || {
            let runner = Runner::new(plan(), self.engine, &self.units, &self.functions).ok()?;
            runner.expect(self.expected.load(Ordering::Relaxed));
            Some(runner)
        };
        made.get_or_init(runner).as_ref()
    }

    /// Whether the fields of files are now found by machine code.
    pub fn compiled(&self) -> bool {
        match &self.fields {
            Runner::Tiered(tiered) => tiered.compiled(),
            Runner::Compiled(_) => true,
            Runner::Reference(..) => false,
        }
    }

    /// The fields of a file, or nothing when the file is not what the
    /// description says.
    pub fn fields(&self, input: &[u8]) -> Result<Option<Parsed>, plan::Error> {
        self.fields.run(input)
    }

    /// Whether a file is what the description says: how many of its bytes
    /// the description reads, or nothing. See [`Parser::check_told`].
    pub fn check(&self, input: &[u8]) -> Result<Option<usize>, plan::Error> {
        Ok(self.check_told(input)?.map(|checked| checked.end))
    }

    /// Whether a file is what the description says: how many of its bytes
    /// the description reads and the instances left out of it, or nothing.
    ///
    /// The only fields recorded are those that say which instances were
    /// left out and where: the marks, the structures that may hold one,
    /// and the elements of an array that such a structure is in. A
    /// description none of whose instances may be left out records
    /// nothing, however many fields a file has. It runs a plan that is
    /// less deep than the one that records every field: at the bound on
    /// depth, a file may be checked and not parsed. What is left out for a
    /// bound of the run is the same for both.
    ///
    /// A field is one level of nesting. Where the engine gives up on the
    /// plan that keeps those few, the file is checked by the plan that
    /// keeps none, as deep as a file ever was: the answer is the same, and
    /// what was left out is not told.
    pub fn check_told(&self, input: &[u8]) -> Result<Option<Checked>, plan::Error> {
        let gave_up = match self.marks().run(input) {
            Ok(parsed) => {
                return Ok(parsed.map(|parsed| Checked {
                    end: parsed.end,
                    left_out: Ok(self.left_out(&parsed)),
                }));
            }
            // The other plan would call the function again.
            Err(error @ plan::Error::Function(_)) => return Err(error),
            Err(error) => error,
        };
        let Some(bare) = self.bare() else {
            return Err(gave_up);
        };
        Ok(bare.run(input)?.map(|parsed| Checked {
            end: parsed.end,
            left_out: Err(gave_up),
        }))
    }

    /// What runs the plan that checks. A function that is handed what was
    /// read is handed all of it: every field is then recorded.
    fn marks(&self) -> &Runner {
        if self.lowered.plan.hands_trees() {
            return &self.fields;
        }
        let marks = self.other(&self.marks, || marks::marks(&self.lowered));
        // It holds less than the plan that was made at first: if it cannot
        // be made all the same, that one gives the same answer.
        marks.unwrap_or(&self.fields)
    }

    /// What runs the plan with no field at all, when that is not the plan
    /// that checks.
    fn bare(&self) -> Option<&Runner> {
        if !self.leaves || self.lowered.plan.hands_trees() {
            return None;
        }
        self.other(&self.bare, || self.lowered.plan.bare())
    }

    /// Why a file is not what the description says: how far it was read
    /// and what stopped there. Nothing when it is. The reference engine
    /// tells it, whichever engine the parser runs: they agree. It records
    /// the fields, as parsing does, so it may give up where checking does
    /// not.
    pub fn explain(&self, input: &[u8]) -> Result<Option<Why>, plan::Error> {
        let plan = &self.lowered.plan;
        let (answer, stopped) = plan::run_explained_with(plan, input, &self.functions);
        answer?;
        Ok(stopped.map(|stopped| Why::new(&self.lowered, &stopped, input)))
    }

    /// The last field read by a run that gave these fields
    /// ([`Parser::fields`]), as a path, and where it ends in the file; see
    /// [`Parsed::last`] and [`Parsed::end_of`]. Nothing when no field was
    /// read.
    pub fn last_read(&self, parsed: &Parsed) -> Option<(String, u64)> {
        // The mark of an instance left out is no field of the data, and what
        // was worked out was not read. A file that has none is looked at as
        // it is.
        let last = match parsed.spans.iter().any(|span| self.is_unread(span)) {
            true => {
                let (read, places) = self.unmarked(parsed);
                places[read.last()?]
            }
            false => parsed.last()?,
        };
        let path = why::path(&self.lowered, &parsed.path(last));
        Some((path, parsed.end_of(last)))
    }

    /// Where the last byte of the file that a field holds ends.
    fn furthest(&self, input: &[u8], parsed: &Parsed) -> usize {
        let spans = parsed.spans.iter().enumerate();
        let read = spans.filter(|(_, span)| !self.is_unread(span));
        let ends = read.filter_map(|(at, _)| usize::try_from(parsed.end_of(at)).ok());
        // Those of bytes that were made are past the file.
        let ends = ends.filter(|end| *end <= input.len());
        ends.fold(parsed.end, usize::max)
    }

    /// Whether a field found is of no bytes: the mark of an instance left
    /// out, or a number that was worked out.
    fn is_unread(&self, span: &Span) -> bool {
        let field = self.lowered.fields.get(span.field as usize);
        let unread =
            |field: &Field| matches!(field.reading, Reading::LeftOut(_) | Reading::Worth(_));
        field.is_some_and(unread)
    }

    /// The fields that were read, without the marks of the instances left out
    /// and the numbers worked out, and the place each had among them all.
    fn unmarked(&self, parsed: &Parsed) -> (Parsed, Vec<usize>) {
        let mark = |span: &Span| self.is_unread(span);
        // How many marks stand before each place.
        let mut before = Vec::with_capacity(parsed.spans.len() + 1);
        before.push(0u32);
        for span in &parsed.spans {
            before.push(before[before.len() - 1] + u32::from(mark(span)));
        }
        let (mut spans, mut places) = (Vec::new(), Vec::new());
        for (index, span) in parsed.spans.iter().enumerate() {
            if mark(span) {
                continue;
            }
            let end = (index + 1 + span.inside as usize).min(parsed.spans.len());
            spans.push(Span {
                inside: span.inside - (before[end] - before[index + 1]),
                ..*span
            });
            places.push(index);
        }
        // A field found in decoded bytes ends, in the file, where the bytes
        // they were decoded from end: the streams say where that is.
        let unmarked = Parsed {
            end: parsed.end,
            spans,
            streams: parsed.streams.clone(),
        };
        (unmarked, places)
    }

    /// What is known of what the description computes, when it computes
    /// something.
    fn computed(&self) -> Option<&Arc<Known>> {
        self.shown.known()
    }

    /// Where a text is that is worth nothing.
    fn no_value(&self, fields: &Parsed, error: contents::NoValue) -> NoValue {
        NoValue {
            path: why::path(&self.lowered, &fields.path(error.span)),
            at: fields.spans[error.span].start,
            what: error.what,
        }
    }

    /// What a file holds, in memory, from the fields that were found in it
    /// ([`Parser::fields`]): the values themselves, and the instances that
    /// are not among them. [`Parser::data`] writes the same as JSON.
    ///
    /// Text and bytes that need no change are those of `input`, or of what
    /// its bytes were decoded to and of what a function found in them, which
    /// `fields` holds.
    pub fn values<'a>(&'a self, input: &'a [u8], fields: &'a Parsed) -> Result<Values<'a>, Failed> {
        let filled = match self.computed() {
            Some(known) => {
                // The library as the fields of the plan were read from it.
                let described = (self.shown.library(), known);
                with_computed(described, &self.lowered, fields, input)
            }
            None => contents(&self.lowered, fields, input).map(|contents| Filled {
                contents,
                uncomputed: Vec::new(),
            }),
        };
        let filled = filled.map_err(|why| match why {
            Unwritten::Malformed(error) => Failed::Fields(error),
            Unwritten::NoValue(error) => Failed::NoValue(self.no_value(fields, error)),
            Unwritten::TooMuch(error) => Failed::Computed(error),
        })?;
        Ok(Values {
            contents: filled.contents,
            left_out: self.left_out(fields),
            uncomputed: filled.uncomputed,
        })
    }

    /// The same values, told one after the other ([`Told::each`]). It is the
    /// quickest way to them all: where each is a field that was found, nothing
    /// is made of them before they are told.
    ///
    /// ```
    /// use trame_cli::{Engine, Event, Kind, Parser};
    /// # use trame_core::model::Library;
    /// # let source = "
    /// # meta: {id: t, encoding: ASCII}
    /// # seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// # ";
    /// # let library = Library::alone(trame_ksy::import::import(source).unwrap());
    /// // seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// let parser = Parser::new(&library, Engine::Tiered).unwrap();
    /// let file = b"\x05trame";
    /// let fields = parser.fields(file).unwrap().expect("a match");
    /// let mut texts = Vec::new();
    /// let told = parser.told(file, &fields);
    /// told.each(|event| {
    ///     if let Event::Value(Kind::Str(text)) = event {
    ///         texts.push(text);
    ///     }
    /// })
    /// .unwrap();
    /// assert_eq!(texts, ["trame"]);
    /// ```
    pub fn told<'a>(&'a self, input: &'a [u8], fields: &'a Parsed) -> Told<'a> {
        Told::new(self, input, fields)
    }

    /// What a file holds: how many of its bytes the description reads and
    /// its data as JSON, or nothing when the file is not what the
    /// description says. See [`Parser::data`].
    pub fn parse(&self, input: &[u8]) -> Result<Option<(usize, String)>, Failed> {
        Ok(self.data(input)?.map(|data| (data.end, data.json)))
    }

    /// What a file holds, with the instances that are not in its data, or
    /// nothing when the file is not what the description says.
    pub fn data(&self, input: &[u8]) -> Result<Option<Data>, Failed> {
        let Some(parsed) = self.fields(input).map_err(Failed::Run)? else {
            return Ok(None);
        };
        let mut json = Json::default();
        let told = self.told(input, &parsed);
        let uncomputed = told.each(|event| json.write(event))?.to_vec();
        Ok(Some(Data {
            end: parsed.end,
            furthest: self.furthest(input, &parsed),
            json: json.finish(),
            left_out: self.left_out(&parsed),
            uncomputed,
            unexplained: self.unexplained(&parsed),
        }))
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
        let cases: [(&str, &[u8], &[&str]); 12] = [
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
            (
                "seq:\n  - id: n\n    type: u8\n  - id: all\n    type: u2\n\
                 \x20   repeat: expr\n    repeat-expr: n\n",
                b"\x03\0\0\0\0\0\0\0abcd",
                &["at byte 8, in all: 3 elements are asked for and 4 bytes are left"],
            ),
            (
                "seq:\n  - id: n\n    type: u8\n  - id: all\n    type: u2\n\
                 \x20   repeat: expr\n    repeat-expr: n\n",
                b"\0\0\0\0\0\0\0\x40abcd",
                &["at byte 8, in all: more elements are asked for than there are bytes"],
            ),
            (
                "seq:\n  - id: all\n    type: u2\n    repeat: eos\n",
                b"abcde",
                &["at byte 4, in all: the end comes too soon: 2 bytes wanted, 1 left"],
            ),
            // One that a number ends: none does.
            (
                "seq:\n  - id: all\n    type: u1\n    repeat: until\n    repeat-until: _ == 0\n",
                b"ab",
                &["at byte 2, in all: the end comes too soon: 1 byte wanted, 0 left"],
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
    fn the_plan_that_checks_is_compiled_for_the_first_file_that_is_checked() {
        let input = mixed();
        let parser = parser(MIXED, Engine::Compiled);
        let compiled = || parser.units.counts().compiled;
        let fields = compiled();
        assert_eq!(fields, parser.units.len() as u64);
        parser.parse(&input).unwrap().expect("no match");
        assert_eq!(compiled(), fields);
        assert_eq!(parser.check(&input), Ok(Some(input.len())));
        let both = compiled();
        assert!(both > fields);
        assert_eq!(parser.check(&input), Ok(Some(input.len())));
        parser.parse(&input).unwrap().expect("no match");
        assert_eq!(compiled(), both);
    }

    #[test]
    fn what_is_expected_is_known_to_a_plan_made_before_or_after() {
        let input = mixed();
        for told_first in [true, false] {
            let parser = parser(MIXED, Engine::Tiered);
            let check = || assert_eq!(parser.check(&input), Ok(Some(input.len())));
            if told_first {
                parser.expect(1 << 40);
            }
            // The first file tells what reading costs: it is never compiled.
            check();
            assert!(parser.units.is_empty());
            if !told_first {
                parser.expect(1 << 40);
            }
            check();
            assert!(!parser.units.is_empty());
        }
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
            let without =
                expected.replace(r#"{"at":5,"len":3,"body":"616263","#, r#"{"at":9,"len":3,"#);
            let left_out = vec![LeftOut {
                path: "entries/0/body".into(),
                name: "t::entry/body".into(),
                why: Missing::NoMatch,
            }];
            let data = parser.data(&past).unwrap().expect("no match");
            assert_eq!((data.end, data.json), (9, without), "{engine:?}");
            assert_eq!(data.left_out, left_out, "{engine:?}");
            let checked = Checked {
                end: 9,
                left_out: Ok(left_out),
            };
            assert_eq!(parser.check_told(&past), Ok(Some(checked)), "{engine:?}");
        }
    }

    #[test]
    fn a_list_that_points_back_at_itself_is_read_once() {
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
            let itself = r#"{"node":{"next":1,"then":{"next":1,"then":{"path":"node/then"}}}}"#;
            let two = concat!(
                r#"{"node":{"next":1,"then":{"next":2,"then":{"next":1,"#,
                r#""then":{"path":"node/then"}}}}}"#
            );
            for (input, expected) in [(&[1, 1][..], itself), (&[1, 2, 1], two)] {
                let data = parser.parse(input).unwrap();
                assert_eq!(data, Some((1, expected.to_string())), "{engine:?}");
                assert_eq!(parser.check(input), Ok(Some(1)));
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
    encoding: KOI8-U
  - id: body
    type:
      switch-on: kind.to_i
      cases:
        'kind == kind ? 1 : 2': u1
instances:
  far:
    pos: 0
    size: 1
    process: mine([])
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
  t/body: encoding/KOI8-U
  t/body: encoding/KOI8-U for a string that is measured";
            assert_eq!(error.to_string(), expected);
            assert!(matches!(error, Error::Refused(constructs) if constructs.len() == 2));
        }
        // An instance that a plan cannot read is left unread, and said to
        // be.
        let source = source
            .replace("'kind == kind ? 1 : 2'", "1")
            .replace("kind.to_i", "kind")
            .replace("type: str", "type: u1");
        let source = source.replace("    size: 1\n    encoding: KOI8-U\n", "");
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
