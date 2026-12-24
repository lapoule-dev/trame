//! A parser as what reads a type of another description: one that it names
//! and does not define (`ks-opaque-types`).
//!
//! The parser runs inside the run that asks for the type. It is shown the
//! bytes from where the type stands to the end of what it stands in, and
//! what is read after the type is read after the last byte that its own
//! sequence read. What it finds is a member of the data as if the type were
//! defined where it is named, what it computes included.
//!
//! Its description stays its own: `_root` is its first type, and a type that
//! is the first of its description has no `_parent`.
//!
//! It is bounded with the run that asks. Its steps are taken from those of
//! that run, those of what it computes included, and it nests as if what it
//! reads were read there: past either, or for any other error of its own,
//! that run ends with an error, or leaves out the instance that asks when
//! nothing the file needs does. What the data does not hold, an instance
//! left out or one that cannot be computed, is not told by the parser of the
//! other description: it is not one of its instances.
//!
//! Two descriptions may each read the type of the other. That such a type is
//! what is being read is not known, as it is in one description: it goes on
//! as deep as a run does.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::panic::resume_unwind;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;

use trame_core::found::Found;
use trame_core::json::{Unwritten, found};
use trame_core::lower::{Given, Misfit, Unfit, Value};
use trame_core::model::{Library, Param, ValueType};
use trame_core::plan::{
    self, Arg, Functions, Left, MAX_DEPTH, NotRead, Parsed, Reader, Ready, most_steps,
};

use super::{Engine, Error, Parser, Why};

/// What reads a type with the arguments that a description hands it, or why
/// nothing does.
type Asked = Result<Box<dyn Reader>, String>;

/// The steps that a run takes for each parser that is made for a list of
/// arguments: the file may say what they are, and how many there are. The
/// shortest file may ask for 256, which take a tenth of a second for a
/// description of ordinary size.
const MAKING: u64 = 1 << 10;

/// How many parsers of a type are kept from one run to the next, one for
/// each list of arguments. The others serve the run that asks for them, and
/// are those of the reference engine, which has nothing to compile.
const KEPT: usize = 64;

/// How many levels stand between a run and one inside it: more than what
/// calls the second from the first takes of the stack.
const BETWEEN: usize = 16;

/// How deep a run may be where a type is read on the same stack: what the
/// type computes is worked out there, once it is read, and needs what a run
/// needs for half as many levels again as are left then. Deeper, the type
/// is read on a stack of its own.
const SHARED: usize = MAX_DEPTH / 4;

/// The steps that a stack of its own is counted for.
const APART: u64 = 1 << 10;

/// How many steps of what is computed are one step of a run: as many as
/// there are for one where a file is read by itself.
const COMPUTED: u64 = 16;

/// What reads the first type of a description.
enum Type {
    /// It takes no argument, or was given the values of its parameters.
    Alone(Arc<Made>),
    /// It takes some.
    Handed(Arc<Handed>),
}

/// What makes the parsers of a type, one for each list of arguments.
struct Handed {
    library: Library,
    engine: Engine,
    functions: Functions,
    /// By the arguments, as they are written.
    kept: Mutex<HashMap<String, Arc<Made>>>,
}

/// A parser that reads the type, whichever run asks.
struct Made {
    parser: Parser,
    /// Its plan, to say why bytes are not what it reads: made when some are
    /// not.
    plan: OnceLock<Ready>,
}

/// What reads the type with one list of arguments.
enum Reads {
    Alone(Arc<Made>),
    Handed {
        ty: Arc<Handed>,
        /// The arguments, as they are written.
        args: String,
        /// What each parameter is given.
        given: Vec<(String, Value)>,
        /// Their parser, once it was asked for.
        made: OnceCell<Result<Arc<Made>, NotRead>>,
    },
}

impl Parser {
    /// This parser, as what reads a type of another description that takes
    /// no argument: see [`Functions::with_type`]. It reads with the engine,
    /// the functions and the values of parameters that it was given.
    ///
    /// ```
    /// use trame_cli::{Engine, Functions, Parser};
    /// # use trame_core::model::Library;
    /// # let library = |source: &str| Library {
    /// #     roots: vec![trame_ksy::import::import(source).unwrap()],
    /// #     imports: vec![Vec::new()],
    /// # };
    /// let point = library(
    ///     "{meta: {id: point}, seq: [{id: x, type: u1}, {id: y, type: u1}]}",
    /// );
    /// let point = Parser::new(&point, Engine::Tiered).unwrap();
    /// let functions = Functions::new().with_type("point", point.into_type());
    /// let line = library(
    ///     "{meta: {id: line, ks-opaque-types: true}, seq: [{id: ends, type: point, repeat: eos}]}",
    /// );
    /// let line = Parser::new_with(&line, &[], Engine::Tiered, &functions).unwrap();
    /// let (_, data) = line.parse(&[1, 2, 3, 4]).unwrap().unwrap();
    /// assert_eq!(data, r#"{"ends":[{"x":1,"y":2},{"x":3,"y":4}]}"#);
    /// ```
    pub fn into_type(self) -> impl Fn(&[Arg<'_>]) -> Asked + Send + Sync + 'static {
        let ty = Type::Alone(Arc::new(Made::of(self)));
        move |args| ty.reader(args)
    }

    /// What reads the first type of a library for another description. When
    /// it has parameters, a parser is made for each list of arguments that
    /// the other description hands it, whose values are its constants, as
    /// [`Parser::with_params`] makes one.
    ///
    /// That a description gives no parser is an error here when its first
    /// type has no parameter, and so is a parameter that no argument can be:
    /// a structure, or a stream. What else is wrong with one that has some
    /// is known with their values, and ends the run that asks for the type.
    pub fn type_of(
        library: &Library,
        engine: Engine,
        functions: &Functions,
    ) -> Result<impl Fn(&[Arg<'_>]) -> Asked + Send + Sync + 'static, Error> {
        let ty = match library.roots.first() {
            Some(first) if !first.params.is_empty() => {
                if let Err(unfit) = Given::of(library, &[]) {
                    let never = |one: &Unfit| !matches!(one.why, Misfit::Missing { .. });
                    let unfit: Vec<Unfit> = unfit.into_iter().filter(never).collect();
                    if !unfit.is_empty() {
                        let ty = first.id.clone();
                        return Err(Error::Params { ty, unfit });
                    }
                }
                Type::Handed(Arc::new(Handed {
                    library: library.clone(),
                    engine,
                    functions: functions.clone(),
                    kept: Mutex::default(),
                }))
            }
            _ => {
                let parser = Parser::new_with(library, &[], engine, functions)?;
                Type::Alone(Arc::new(Made::of(parser)))
            }
        };
        Ok(move |args: &[Arg<'_>]| ty.reader(args))
    }
}

impl Type {
    fn reader(&self, args: &[Arg<'_>]) -> Asked {
        let params = match self {
            Type::Alone(_) => &[][..],
            Type::Handed(ty) => &ty.library.roots[0].params,
        };
        if params.len() != args.len() {
            let (takes, given) = (params.len(), args.len());
            let s = if takes == 1 { "" } else { "s" };
            return Err(format!(
                "it takes {takes} argument{s} and is handed {given}"
            ));
        }
        let given = params.iter().zip(args).map(|(param, arg)| {
            let not = || format!("{}: {arg:?} is not something that it takes", param.id);
            Ok((param.id.clone(), value(param, arg).ok_or_else(not)?))
        });
        let given = given.collect::<Result<_, String>>()?;
        Ok(Box::new(match self {
            Type::Alone(made) => Reads::Alone(Arc::clone(made)),
            Type::Handed(ty) => Reads::Handed {
                ty: Arc::clone(ty),
                args: format!("{args:?}"),
                given,
                made: OnceCell::new(),
            },
        }))
    }
}

impl Handed {
    /// Those that are kept. A thread that panicked while it held them left
    /// them whole.
    fn kept(&self) -> MutexGuard<'_, HashMap<String, Arc<Made>>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The parser for these arguments.
    fn made(&self, args: &str, given: &[(String, Value)]) -> Result<Arc<Made>, NotRead> {
        let (known, room) = {
            let kept = self.kept();
            (kept.get(args).cloned(), kept.len() < KEPT)
        };
        if let Some(made) = known {
            return Ok(made);
        }
        let engine = if room { self.engine } else { Engine::Reference };
        let make = || Parser::new_with(&self.library, given, engine, &self.functions);
        match on_its_own_stack(make) {
            Ok(parser) => {
                let made = Arc::new(Made::of(parser));
                if room {
                    self.kept().insert(args.into(), Arc::clone(&made));
                }
                Ok(made)
            }
            // The file may say the values: what it says is then not one that
            // the type takes.
            Err(Error::Params { unfit, .. }) => {
                let unfit: Vec<String> = unfit.iter().map(ToString::to_string).collect();
                Err(NotRead::No(unfit.join("; ")))
            }
            Err(error) => Err(gave_up(error)),
        }
    }
}

/// Does this on another thread, which has all of its stack for it.
fn on_its_own_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    let done = thread::scope(|scope| scope.spawn(work).join());
    done.unwrap_or_else(|panicked| resume_unwind(panicked))
}

/// An argument as a value of a parameter: text is text, not the writing of
/// a number, and a boolean that a plan could not know for one is 0 or 1.
fn value(param: &Param, arg: &Arg<'_>) -> Option<Value> {
    Some(match (arg, &param.ty) {
        (Arg::Int(bit @ 0..=1), Some(ValueType::Bool)) => Value::Bool(*bit == 1),
        (Arg::Int(value), _) => Value::Int((*value).into()),
        (Arg::Float(value), _) => Value::Float(*value),
        (Arg::Bool(value), _) => Value::Bool(*value),
        (Arg::Bytes(bytes), _) => Value::Bytes((*bytes).into()),
        (Arg::Str(text), Some(ValueType::Str)) => Value::Text((*text).into()),
        (Arg::Str(_), _) => return None,
        (Arg::List(_) | Arg::Stream { .. }, _) => return None,
    })
}

impl Made {
    fn of(parser: Parser) -> Made {
        Made {
            parser,
            plan: OnceLock::new(),
        }
    }

    /// Reads the type, within what is left.
    fn read(&self, bytes: &[u8], left: &mut Left) -> Result<(usize, Found), NotRead> {
        let parsed = match self.parser.fields.run_inside(bytes, left) {
            Ok(Some(parsed)) => parsed,
            Ok(None) => return Err(NotRead::No(self.why(bytes, left))),
            Err(error) => return Err(gave_up(error)),
        };
        match self.found(&parsed, bytes, left) {
            Ok(found) => Ok((parsed.end, found)),
            Err(Unwritten::NoValue(error)) => {
                let error = self.parser.no_value(&parsed, error);
                Err(gave_up(format!("from where it starts, {error}")))
            }
            Err(error) => Err(gave_up(error)),
        }
    }

    /// What was found, whose steps are taken from those that are left.
    fn found(&self, parsed: &Parsed, bytes: &[u8], left: &mut Left) -> Result<Found, Unwritten> {
        let parser = &self.parser;
        let known = parser.known();
        let computed = known.map(|known| (&parser.library, known));
        let most = left.steps.saturating_mul(COMPUTED);
        let mut steps = most;
        let found = found(computed, &parser.lowered, parsed, bytes, &mut steps);
        let taken = (most - steps).div_ceil(COMPUTED);
        left.steps = left.steps.saturating_sub(taken);
        found
    }

    /// Why bytes are not what it reads. It takes the steps of reading them
    /// again, and says less when they are not there.
    fn why(&self, bytes: &[u8], left: &mut Left) -> String {
        let functions = &self.parser.functions;
        let ready = || {
            let plan = self.parser.lowered.plan.clone();
            Ready::new(plan).expect("the parser runs it")
        };
        let plan = self.plan.get_or_init(ready);
        let mut again = *left;
        let (_, stopped) = plan.run_explained_inside(bytes, functions, &mut again);
        match stopped {
            Some(stopped) => {
                left.steps = again.steps;
                let why = Why::new(&self.parser.lowered, &stopped, bytes);
                format!("from where it starts, {why}")
            }
            None => "they are not what its description says".into(),
        }
    }
}

impl Reads {
    fn made(&self) -> Result<Arc<Made>, NotRead> {
        match self {
            Reads::Alone(made) => Ok(Arc::clone(made)),
            Reads::Handed {
                ty,
                args,
                given,
                made,
            } => made.get_or_init(|| ty.made(args, given)).clone(),
        }
    }

    /// Reads the type, as deep as this.
    fn at(
        made: &Made,
        deep: usize,
        bytes: &[u8],
        steps: &mut u64,
    ) -> Result<(usize, Found), NotRead> {
        let mut left = Left {
            steps: *steps,
            levels: MAX_DEPTH - deep,
        };
        let read = made.read(bytes, &mut left);
        *steps = left.steps;
        read
    }
}

impl Reader for Reads {
    fn read(&self, bytes: &[u8]) -> Result<(usize, Found), String> {
        let mut left = Left {
            steps: most_steps(bytes.len()),
            levels: MAX_DEPTH,
        };
        self.read_within(bytes, &mut left).map_err(|not| match not {
            NotRead::No(why) | NotRead::GaveUp(why) => why,
        })
    }

    fn read_within(&self, bytes: &[u8], left: &mut Left) -> Result<(usize, Found), NotRead> {
        let made = self.made()?;
        let deep = MAX_DEPTH.saturating_sub(left.levels) + BETWEEN;
        if deep <= SHARED {
            return Reads::at(&made, deep, bytes, &mut left.steps);
        }
        if deep > MAX_DEPTH {
            return Err(gave_up(plan::Error::TooDeep));
        }
        let Some(steps) = left.steps.checked_sub(APART) else {
            left.steps = 0;
            return Err(gave_up("no step is left for a stack of its own"));
        };
        left.steps = steps;
        on_its_own_stack(|| Reads::at(&made, deep, bytes, &mut left.steps))
    }

    fn making(&self) -> u64 {
        match self {
            Reads::Alone(_) => 0,
            Reads::Handed { .. } => MAKING,
        }
    }
}

fn gave_up(why: impl ToString) -> NotRead {
    NotRead::GaveUp(why.to_string())
}
