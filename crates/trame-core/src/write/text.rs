//! A text made from what it is worth: its description, followed backwards.
//!
//! What reads a text goes along its bytes and finds values. Here the values
//! are there, and each piece of the description takes what it can of them
//! and gives bytes: a piece that means a list takes a list, one that means a
//! text takes its characters, a class of bytes takes as many as it has. What
//! means nothing is written as short as it may be: no space where none is
//! asked for.
//!
//! A choice takes the first alternative that writes what is left. For a value
//! that holds no other, it is the one that writes it in the fewest bytes, so
//! that a text of YAML has quotes only where it needs some.
//!
//! What was written has to be read as it was meant. A reader takes the first
//! alternative that reads and the longest run, and looks ahead: each time
//! something is written that rests on what follows, that waits until there is
//! enough of it to tell ([`Wait`]). What turns out not to go with what was
//! before it is written in another way. When it has none, the choice that led
//! there takes another alternative, and what came after it is written again.
//!
//! That is what the [`Printer`] does, which writes any description that has a
//! way, or says which value has none. Most texts ask for less: they are
//! written straight on first ([`straight`]), and the printer writes those
//! that are not.
//!
//! Nothing here is about one syntax: JSON, YAML and lines are descriptions
//! among others ([`crate::model::known`]).

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use super::given::DEEPEST;
use super::make::join;
use super::{Put, Refused, leaf};
use crate::expr::{EvalError, Expr, Value, eval};
use crate::model::tree::Tree;
use crate::model::{Attr, Constant, InstanceBody, Library, Meaning, Repeat, Text, What};
use crate::plan::ByteSet;

mod ahead;
mod straight;
mod types;
mod waits;
mod worth;

use ahead::Ahead;
use waits::{Wait, Waits};
use worth::Is;

pub(super) use types::{Given, Types};

/// How many types may be written one inside the other: a value takes a few of
/// them.
const TYPES: usize = 8 * DEEPEST;

/// How many types and choices may be, one inside the other: a type may have
/// choices in its choices.
const LEVELS: usize = 4 * TYPES;

/// The room for that, on a stack of its own.
const STACK: usize = 128 << 20;

/// How many pieces are looked at for a value or a byte of the values, and for
/// a text that has none.
const WORK: (u64, u64) = (2_000, 200_000);

/// How many pieces may be looked at for this.
fn work(data: Option<&Put>) -> u64 {
    let count = data.map_or(0, worth::count);
    WORK.1.saturating_add(WORK.0.saturating_mul(count))
}

/// How many times as many are looked at ahead: what rests on what follows is
/// looked at again each time that there is more.
const LOOKS: u64 = 10;

/// How many bytes that are guessed are as much as one piece.
const LONG: u64 = 1024;

/// The types of a library of which a file is text and nothing else, so that
/// it can be written here.
pub(super) fn of_text(library: &Library) -> Option<Types<'_>> {
    let types = Types::new(library);
    let root = *types.tree.roots().first()?;
    types.is_text(Frame::new(root)).then_some(types)
}

/// Whether something in a library is text.
pub(super) fn has_text(library: &Library) -> bool {
    let tree = Tree::new(library);
    let mut attrs = tree.nodes().iter().flat_map(|node| {
        let read = node.ty.instances.iter().filter_map(|one| match &one.body {
            InstanceBody::Read { attr, .. } => Some(&**attr),
            InstanceBody::Value { .. } => None,
        });
        node.ty.seq.iter().chain(read)
    });
    attrs.any(|attr| match &attr.what {
        What::Text(_) => true,
        What::Switch(choice) => {
            (choice.cases.iter()).any(|(_, what)| matches!(what, What::Text(_)))
        }
        _ => false,
    })
}

/// The types that are not written by their structure alone: those that are text
/// and nothing else, all of them where a file is one, and those of a composite
/// that is given others.
pub(super) fn not_by_structure(library: &Library, tree: &Tree<'_>) -> Vec<bool> {
    let types = Types::new(library);
    let (is_text, has_text) = (of_text(library).is_some(), has_text(library));
    let all = 0..tree.nodes().len();
    all.map(|ty| {
        let alone = || has_text && types.is_text(Frame::new(ty));
        is_text || types.is_given(ty) || alone()
    })
    .collect()
}

/// What is to be written.
pub(super) enum Of<'a> {
    /// All that a type reads.
    Type(Frame<'a>),
    /// A field of a type, or an element of it.
    Field(Frame<'a>, &'a Attr),
}

/// The text of a file that is worth this.
pub(super) fn write(types: &Types, data: &Put) -> Result<Vec<u8>, Refused> {
    let root = types.tree.roots()[0];
    text(types, Of::Type(Frame::new(root)), Some(data))
}

/// A text that is worth this, or the shortest one when nothing says what it
/// is worth.
pub(super) fn text<'a>(
    types: &Types<'a>,
    of: Of<'a>,
    data: Option<&Put>,
) -> Result<Vec<u8>, Refused> {
    let write = || {
        let straight = types.straight(&of, data.is_some());
        let written = straight.and_then(|straight| straight.write(types, &of, data));
        written.map_or_else(|| Printer::new(types, data).whole(of, data), Ok)
    };
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK);
        match thread.spawn_scoped(scope, write) {
            Ok(thread) => thread
                .join()
                .unwrap_or_else(|why| std::panic::resume_unwind(why)),
            Err(_) => refused("", "there is no room to write it"),
        }
    })
}

pub(super) use types::Fields;
pub(super) use worth::{other, printed};

fn refused<T>(path: &str, why: &str) -> Result<T, Refused> {
    let (path, why) = (path.into(), why.into());
    Err(Refused::Given { path, why })
}

/// What a field is, where the description says it whatever the file is.
enum Always<'a> {
    Bytes(&'a [u8]),
    Worth(&'a Constant),
}

fn constant(attr: &Attr) -> Option<Always<'_>> {
    match (&attr.means, &attr.what) {
        (Some(Meaning::Is(constant)), _) => Some(Always::Worth(constant)),
        (None, What::Magic(bytes)) => Some(Always::Bytes(bytes)),
        _ => None,
    }
}

impl Always<'_> {
    fn is(&self, is: &Is) -> bool {
        match self {
            Always::Bytes(bytes) => is.text().is_some_and(|is| is[..] == **bytes),
            Always::Worth(constant) => is.is(constant),
        }
    }

    /// The value of the field.
    fn put(&self) -> Put {
        let text = |bytes: &[u8]| match std::str::from_utf8(bytes) {
            Ok(text) => Put::Str(text.into()),
            Err(_) => Put::Bytes(bytes.into()),
        };
        match self {
            Always::Bytes(bytes) => text(bytes),
            Always::Worth(constant) => match constant {
                Constant::Null => Put::Null,
                Constant::Bool(truth) => Put::Bool(*truth),
                Constant::Str(is) => Put::Str(is.clone()),
                Constant::Infinite { negative: false } => Put::Float(f64::INFINITY),
                Constant::Infinite { negative: true } => Put::Float(f64::NEG_INFINITY),
                Constant::NotANumber => Put::Float(f64::NAN),
            },
        }
    }

    /// Why it is nothing else.
    fn always(&self) -> String {
        let is = match self {
            Always::Bytes(bytes) => return leaf::always(bytes),
            Always::Worth(constant) => constant,
        };
        let is = match is {
            Constant::Null => "null",
            Constant::Bool(true) => "true",
            Constant::Bool(false) => "false",
            Constant::Str(text) => return leaf::always(text.as_bytes()),
            Constant::Infinite { negative: false } => "infinite",
            Constant::Infinite { negative: true } => "infinite, and negative",
            Constant::NotANumber => "no number",
        };
        format!("it is always {is}")
    }
}

/// What is left to write of a value.
#[derive(Clone)]
struct Level<'v> {
    holds: Holds<'v>,
    /// How many of them are written: values, bytes, or of a structure all
    /// that its names have.
    done: usize,
    /// For a structure, how many of those of each name.
    each: Rc<[usize]>,
    /// The place of the name that is being written, and whether it has
    /// several values.
    name: Option<(usize, bool)>,
}

#[derive(Clone)]
enum Holds<'v> {
    /// No value says what is written: spaces, punctuation, quotes.
    Nothing,
    /// One value.
    One(Is<'v>),
    /// The elements of a list.
    List(Rc<[Is<'v>]>),
    /// The names and the values of a map, in turn.
    Map(Rc<[Is<'v>]>),
    /// The bytes of a text.
    Bytes(Rc<[u8]>),
    /// The fields of a structure, by their names.
    Names(Rc<Named<'v>>),
}

/// Names, each with what it is worth.
type Named<'v> = [(&'v str, &'v Put)];

/// The names of a structure.
fn names<'v>(is: &Is<'v>) -> Option<Rc<Named<'v>>> {
    let Is::Map(_, items) = is else {
        return None;
    };
    Some(
        items
            .iter()
            .map(|(name, value)| (&name[..], value))
            .collect(),
    )
}

impl<'v> Level<'v> {
    fn new(holds: Holds<'v>) -> Level<'v> {
        let names = match &holds {
            Holds::Names(all) => all.len(),
            _ => 0,
        };
        Level {
            holds,
            done: 0,
            each: vec![0; names].into(),
            name: None,
        }
    }

    fn all(&self) -> usize {
        match &self.holds {
            Holds::Nothing => 0,
            Holds::One(_) => 1,
            Holds::List(all) | Holds::Map(all) => all.len(),
            Holds::Bytes(all) => all.len(),
            Holds::Names(all) => all.iter().map(|(_, value)| worth::taken_of(value)).sum(),
        }
    }

    fn is_whole(&self) -> bool {
        self.done == self.all()
    }

    /// The value to write next.
    fn next(&self) -> Option<&Is<'v>> {
        match &self.holds {
            Holds::One(one) if self.done == 0 => Some(one),
            Holds::List(all) | Holds::Map(all) => all.get(self.done),
            _ => None,
        }
    }
}

/// What the expressions of a type may ask for, and what its composite is
/// given.
#[derive(Clone)]
pub(super) struct Frame<'a> {
    pub ty: usize,
    pub params: Vec<(String, i128)>,
    pub given: Arc<[Given<'a>]>,
    found: Vec<(String, Found)>,
}

/// What was found of a field that has a name, as far as it can be asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Found {
    /// A run of so many bytes.
    Run(usize),
    Fields(Vec<(String, Found)>),
    Other,
}

/// What expressions are worked out in.
struct Names<'f> {
    frame: &'f Frame<'f>,
    handed: RefCell<Vec<&'f Found>>,
}

impl<'f> Names<'f> {
    fn value(&self, found: &'f Found) -> Value {
        match found {
            Found::Run(long) => Value::Bytes(vec![0; *long]),
            found => {
                let mut handed = self.handed.borrow_mut();
                handed.push(found);
                Value::Obj(handed.len() as u64 - 1)
            }
        }
    }
}

impl crate::expr::Env for Names<'_> {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        let param = self.frame.params.iter().find(|(one, _)| one == name);
        let found = self.frame.found.iter().rev().find(|(one, _)| one == name);
        match (param, found) {
            (_, Some((_, found))) => Ok(self.value(found)),
            (Some((_, value)), None) => Ok(Value::Int(*value)),
            (None, None) => Err(EvalError::UnknownName(name.into())),
        }
    }

    fn member(&self, obj: u64, name: &str) -> Result<Value, EvalError> {
        let held = self.handed.borrow()[obj as usize];
        let found = match held {
            Found::Fields(all) => all.iter().find(|(one, _)| one == name),
            _ => None,
        };
        let unknown = || EvalError::UnknownMember {
            on: "field",
            name: name.into(),
        };
        found
            .map(|(_, found)| self.value(found))
            .ok_or_else(unknown)
    }
}

impl<'a> Frame<'a> {
    pub fn new(ty: usize) -> Frame<'a> {
        Frame {
            ty,
            params: Vec::new(),
            given: Arc::new([]),
            found: Vec::new(),
        }
    }

    /// Which type it is, and which it is given.
    fn marks(&self, to: &mut Vec<(usize, usize)>) {
        to.push((self.ty, self.given.len()));
        for given in self.given.iter() {
            to.push((std::ptr::from_ref(given.what) as usize, 0));
            given.by.marks(to);
        }
    }

    fn eval(&self, expr: &Expr) -> Option<Value> {
        let names = Names {
            frame: self,
            handed: RefCell::new(Vec::new()),
        };
        eval(expr, &names).ok()
    }

    fn number(&self, expr: &Expr) -> Option<i128> {
        match self.eval(expr)? {
            Value::Int(number) => Some(number),
            _ => None,
        }
    }

    /// Whether what a field asks for holds.
    fn holds(&self, attr: &Attr) -> Option<bool> {
        match &attr.cond {
            None => Some(true),
            Some(cond) => match self.eval(cond)? {
                Value::Bool(holds) => Some(holds),
                _ => None,
            },
        }
    }
}

/// An alternative that a choice took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Taken {
    /// The number of the choice, among all those that were made.
    choice: u64,
    at: Place,
    alternative: usize,
}

/// Where a choice was made: how many bytes were written, which one of the
/// description it is, and how many types are around it.
type Place = (usize, *const Attr, usize);

/// The alternatives that turned out wrong. A long text has many, and each
/// choice asks for its own.
#[derive(Default)]
struct Banned {
    all: HashSet<(Place, usize)>,
    /// The same, each one once, as they came.
    order: Vec<(Place, usize)>,
}

impl Banned {
    fn add(&mut self, one: (Place, usize)) {
        if self.all.insert(one) {
            self.order.push(one);
        }
    }

    /// Forgets those that came after so many.
    fn back_to(&mut self, long: usize) {
        for one in self.order.drain(long..) {
            self.all.remove(&one);
        }
    }
}

/// What has to be so of the bytes at a place.
#[derive(Clone)]
enum Has<'a> {
    /// The next one is none of these.
    NoneOf(ByteSet),
    Read(&'a What),
    /// The same, and this is found there.
    Found(&'a What, Found),
    NotRead(&'a What),
    /// The same for a field, with what it asks for.
    NoField(&'a Attr),
    /// The same for one that is repeated: it is not read once more.
    NoMore(&'a Attr),
}

/// Why something was not written.
enum Fail {
    /// It cannot be, where it stands.
    No,
    /// What is written here does not go with what was before it, which a
    /// choice led to: another way here is looked for first, and then another
    /// one there.
    Against(Taken),
    /// Nothing can be written.
    Never(&'static str),
}

type Done = Result<(), Fail>;

/// Of two choices that something went against, the last one: another way is
/// looked for there first.
fn last_of(one: Option<Taken>, other: Taken) -> Taken {
    match one {
        Some(one) if one.choice > other.choice => one,
        _ => other,
    }
}

const TOO_DEEP: &str = "its types nest too deep to be written";
const NO_WAY: &str = "the description has no way to write it";
const NOT_GIVEN: &str = "it is not given";

/// The alternative that was the best until now: how good it is, what it
/// wrote, and what was left then.
type Best<'a, 'v> = (Rank, Vec<u8>, (Level<'v>, Waits<'a>, usize));

/// Whether nothing was taken, whether it could be read as something else, how
/// many numbers have a base, and how many bytes there are: the least is best.
type Rank = (bool, bool, usize, usize);

/// Where to go back to.
#[derive(Clone)]
struct Save<'a, 'v> {
    /// The number of the last choice.
    made: u64,
    out: usize,
    levels: usize,
    top: Level<'v>,
    waits: Waits<'a>,
    based: usize,
}

/// How it is before a field of a type, or an element of one.
#[derive(Clone)]
struct Start<'a, 'v> {
    save: Save<'a, 'v>,
    frame: Rc<Frame<'a>>,
    /// Which guess it is at, when it is one.
    guess: usize,
    /// How many alternatives had turned out wrong.
    bans: usize,
}

struct Printer<'t, 'a, 'v> {
    types: &'t Types<'a>,
    out: Vec<u8>,
    /// Whether nothing follows what is written.
    ended: bool,
    levels: Vec<Level<'v>>,
    waits: Waits<'a>,
    /// The alternatives that turned out wrong.
    banned: Banned,
    /// The choices that are being made, one inside the other.
    taken: Vec<Taken>,
    /// How many were made.
    made: u64,
    /// How many types are being written, one inside the other.
    nested: usize,
    /// The same with the choices.
    deep: usize,
    /// How many numbers were written in a base other than ten.
    based: usize,
    /// How many pieces may still be written, and be looked at ahead.
    work: u64,
    looks: u64,
    /// The furthest that writing went before it could not go on: where, the
    /// path of the value, and why.
    stuck: Option<(usize, String, String)>,
}

impl<'t, 'a, 'v> Printer<'t, 'a, 'v> {
    fn new(types: &'t Types<'a>, data: Option<&Put>) -> Printer<'t, 'a, 'v> {
        Printer {
            types,
            out: Vec::new(),
            ended: false,
            levels: Vec::new(),
            waits: Waits::default(),
            banned: Banned::default(),
            taken: Vec::new(),
            made: 0,
            nested: 0,
            deep: 0,
            based: 0,
            work: work(data),
            looks: work(data).saturating_mul(LOOKS),
            stuck: None,
        }
    }

    fn whole(mut self, of: Of<'a>, data: Option<&'v Put>) -> Result<Vec<u8>, Refused> {
        let holds = match (&of, data) {
            (_, None) => Holds::Nothing,
            (Of::Field(..), Some(data)) => Holds::Names(Rc::new([("", data)])),
            (Of::Type(frame), Some(data)) => match self.types.sort(frame.clone()) {
                Sort::Value => Holds::One(Is::of(data)),
                Sort::Names => match names(&Is::of(data)) {
                    Some(names) => Holds::Names(names),
                    None => return refused("", "its fields are given by their names"),
                },
                Sort::Bytes => match Is::of(data).text() {
                    Some(bytes) => Holds::Bytes(bytes[..].into()),
                    None => return refused("", "a text is asked for"),
                },
            },
        };
        self.levels.push(Level::new(holds));
        let start = self.save();
        loop {
            let written = match (&of, data) {
                (Of::Type(frame), _) => self.fields(frame.clone()),
                (Of::Field(frame, attr), None) => self.once(attr, &mut Rc::new(frame.clone())),
                (Of::Field(frame, attr), Some(data)) => {
                    let mut frame = Rc::new(frame.clone());
                    self.of_name(attr, 0, (data, worth::taken_of(data)), &mut frame)
                }
            };
            let written = written.and_then(|()| {
                self.is_whole()?;
                self.ended = true;
                self.look()
            });
            if self.again(&written, start.made).is_some() {
                self.ended = false;
                self.back_to(&start);
                continue;
            }
            let (path, no) = match self.stuck {
                Some((_, path, why)) => (path, why),
                None => (String::new(), NO_WAY.into()),
            };
            return match written {
                Ok(()) => Ok(self.out),
                Err(Fail::Never(why)) => refused(&path, why),
                Err(_) => refused(&path, &no),
            };
        }
    }

    fn save(&self) -> Save<'a, 'v> {
        Save {
            made: self.made,
            out: self.out.len(),
            levels: self.levels.len(),
            top: self.top().clone(),
            waits: self.waits.clone(),
            based: self.based,
        }
    }

    /// Goes back, but for the alternatives that turned out wrong.
    fn back_to(&mut self, save: &Save<'a, 'v>) {
        self.out.truncate(save.out);
        self.levels.truncate(save.levels);
        *self.top_mut() = save.top.clone();
        self.waits.clone_from(&save.waits);
        self.based = save.based;
    }

    fn top(&self) -> &Level<'v> {
        self.levels.last().expect("the values of the file")
    }

    fn top_mut(&mut self) -> &mut Level<'v> {
        self.levels.last_mut().expect("the values of the file")
    }

    /// It cannot be written: the first time that it is not at so many bytes
    /// is what is told.
    fn no<T>(&mut self) -> Result<T, Fail> {
        self.no_for("", |_| NO_WAY.into())
    }

    /// The same for what has this name in the value that is written.
    fn no_for<T>(&mut self, name: &str, why: impl FnOnce(&Self) -> String) -> Result<T, Fail> {
        let is_further = |(at, ..): &(usize, String, String)| self.out.len() > *at;
        if self.stuck.as_ref().is_none_or(is_further) {
            let path = join(&self.path(), name);
            self.stuck = Some((self.out.len(), path, why(self)));
        }
        Err(Fail::No)
    }

    /// The names that lead to the value that is being written.
    fn path(&self) -> String {
        let mut path = String::new();
        for level in &self.levels {
            let last = level.done.saturating_sub(1);
            path = match &level.holds {
                Holds::List(all) if !all.is_empty() => join(&path, &format!("[{last}]")),
                Holds::Map(all) => match all.get(last & !1) {
                    Some(Is::Name(name)) => join(&path, name),
                    _ => path,
                },
                Holds::Names(all) => match level.name {
                    Some((place, true)) => {
                        let last = level.each[place].saturating_sub(1);
                        join(&join(&path, all[place].0), &format!("[{last}]"))
                    }
                    Some((place, false)) => join(&path, all[place].0),
                    None => path,
                },
                _ => path,
            };
        }
        path
    }

    fn is_whole(&mut self) -> Done {
        let top = self.top();
        if top.is_whole() {
            return Ok(());
        }
        let Holds::Names(all) = &top.holds else {
            return self.no();
        };
        let all = Rc::clone(all);
        let mut left = all.iter().zip(&top.each[..]);
        let left = left.find(|((_, value), done)| worth::taken_of(value) > **done);
        let name = left.map_or("", |((name, _), _)| name);
        self.no_for(name, |printer| {
            match printer.types.fields().contains_key(name) {
                true => NO_WAY.into(),
                false => "the description has no such field".into(),
            }
        })
    }

    /// Writes with other values on top, all of which have to be written.
    fn with(&mut self, holds: Holds<'v>, write: impl FnOnce(&mut Self) -> Done) -> Done {
        self.levels.push(Level::new(holds));
        write(self)?;
        self.is_whole()?;
        self.levels.pop();
        Ok(())
    }

    fn put(&mut self, bytes: &[u8]) -> Done {
        self.out.extend(bytes);
        match bytes.is_empty() {
            true => Ok(()),
            false => self.look(),
        }
    }

    /// Asks for something of what follows a place, unless it is known already.
    fn wait(&mut self, has: Has<'a>, frame: &Rc<Frame<'a>>, at: usize, doubt: bool) -> Done {
        let wait = Wait {
            at,
            has,
            frame: Rc::clone(frame),
            by: self.taken.last().copied(),
            doubt,
            made: self.made,
        };
        let ahead = Ahead::new(self.types, &self.out, self.ended);
        let is = ahead.is_so(&wait);
        self.looks = self.looks.saturating_sub(ahead.steps());
        match is {
            Some(true) => Ok(()),
            Some(false) => self.against(wait.by),
            None => {
                self.waits.push(wait);
                Ok(())
            }
        }
    }

    /// Looks at all that waits, now that there are more bytes, or no more to
    /// come.
    fn look(&mut self) -> Done {
        let ahead = Ahead::new(self.types, &self.out, self.ended);
        let mut wrong = None;
        self.waits.retain(|wait| {
            if wrong.is_some() {
                return true;
            }
            let is = ahead.is_so(wait);
            if is == Some(false) {
                wrong = Some(wait.by);
            }
            is.is_none()
        });
        self.looks = self.looks.saturating_sub(ahead.steps());
        match wrong {
            None => Ok(()),
            Some(by) => self.against(by),
        }
    }

    /// What turns out wrong is so because of a choice, when there is one.
    fn against(&mut self, by: Option<Taken>) -> Done {
        match by {
            None => self.no(),
            Some(taken) => Err(Fail::Against(taken)),
        }
    }

    /// The choice that has to be another, where what was written since so many
    /// can be written again. It will not take the same alternative.
    fn again(&mut self, written: &Done, since: u64) -> Option<u64> {
        match written {
            Err(Fail::Against(taken)) if taken.choice > since => {
                self.banned.add((taken.at, taken.alternative));
                Some(taken.choice)
            }
            _ => None,
        }
    }

    /// The fields of a type, in their order.
    fn fields(&mut self, frame: Frame<'a>) -> Done {
        if self.nested == TYPES {
            return Err(Fail::Never(TOO_DEEP));
        }
        self.nested += 1;
        let written = self.deeper(|printer| printer.sequence(frame));
        self.nested -= 1;
        written
    }

    /// Writes a type or a choice, which may hold others.
    fn deeper(&mut self, write: impl FnOnce(&mut Self) -> Done) -> Done {
        if self.deep == LEVELS {
            return Err(Fail::Never(TOO_DEEP));
        }
        self.deep += 1;
        let written = write(self);
        self.deep -= 1;
        written
    }

    fn sequence(&mut self, frame: Frame<'a>) -> Done {
        let seq: &'a [Attr] = &self.types.ty(frame.ty).seq;
        let mut frame = Rc::new(frame);
        let is_guess = |place: usize| {
            let what = &seq[place].what;
            seq[place].id.is_some() && matches!(what, What::Text(Text::Ahead(_)))
        };
        // Before each field.
        let mut starts: Vec<Start<'a, 'v>> = Vec::with_capacity(seq.len());
        let (mut place, mut guess) = (0, 0);
        let mut against = None;
        while let Some(attr) = seq.get(place) {
            starts.truncate(place);
            let is_wrong = |guess| {
                let at = (self.out.len(), std::ptr::from_ref(attr), self.nested);
                is_guess(place) && self.banned.all.contains(&(at, guess))
            };
            while is_wrong(guess) {
                guess += 1;
            }
            starts.push(Start {
                save: self.save(),
                frame: Rc::clone(&frame),
                guess,
                bans: self.banned.order.len(),
            });
            let written = match &attr.what {
                What::Text(Text::Ahead(what)) if attr.id.is_some() => {
                    self.guess(attr, what, &mut frame, guess)
                }
                _ => self.attr(attr, &mut frame),
            };
            let first = starts[0].save.made;
            let next = |start: &Start| start.guess + 1;
            let from = match self.again(&written, first) {
                Some(choice) => {
                    let from = starts.iter().rposition(|start| start.save.made < choice);
                    let from = from.expect("the first, at least");
                    let start = &starts[from];
                    // It may be what was guessed that is wrong.
                    match is_guess(from) && start.save.made + 1 == choice {
                        true => (from, next(start)),
                        false => (from, start.guess),
                    }
                }
                None => {
                    match written {
                        Ok(()) => {
                            (place, guess) = (place + 1, 0);
                            continue;
                        }
                        Err(Fail::Never(why)) => return Err(Fail::Never(why)),
                        Err(Fail::Against(before)) => against = Some(last_of(against, before)),
                        Err(Fail::No) => {}
                    }
                    // What was guessed last may have been something else.
                    let Some(last) = (0..place).rev().find(|place| is_guess(*place)) else {
                        return Err(against.map_or(Fail::No, Fail::Against));
                    };
                    // What was wrong after the one before may not be after it.
                    self.banned.back_to(starts[last].bans);
                    (last, next(&starts[last]))
                }
            };
            (place, guess) = from;
            let start = starts[place].clone();
            self.back_to(&start.save);
            frame = start.frame;
        }
        Ok(())
    }

    /// What is read ahead and asked for later: how long a run is that is not
    /// written yet. Each length is tried in turn, the even ones first, so
    /// that what is indented is by two.
    fn guess(
        &mut self,
        attr: &'a Attr,
        what: &'a What,
        frame: &mut Rc<Frame<'a>>,
        guess: usize,
    ) -> Done {
        let most = frame.params.iter().map(|(_, value)| *value).max();
        let most = usize::try_from(most.unwrap_or(0)).unwrap_or(0);
        let most = most.saturating_add(2);
        let even = most / 2 + 1;
        let long = match guess < even {
            true => 2 * guess,
            false => 2 * (guess - even) + 1,
        };
        if long > most {
            return self.no();
        }
        // An expression that asks for its length has all of it.
        self.work_on(long as u64 / LONG)?;
        let found = match self.found(what, long, frame, 0) {
            Some(found) => found,
            None => return Err(Fail::Never("what it reads ahead cannot be guessed")),
        };
        // It is a choice, of which each length is an alternative.
        self.made += 1;
        self.taken.push(Taken {
            choice: self.made,
            at: (self.out.len(), attr, self.nested),
            alternative: guess,
        });
        let has = Has::Found(what, found.clone());
        let waits = self.wait(has, frame, self.out.len(), true);
        self.taken.pop();
        self.name(attr, frame, found);
        waits
    }

    /// What is found where every run that has a name is so long.
    fn found(&self, what: &'a What, long: usize, frame: &Frame<'a>, deep: usize) -> Option<Found> {
        match what {
            What::Text(Text::Run { .. }) => Some(Found::Run(long)),
            What::User { .. } if deep < 8 => {
                let frame = self.types.of(frame, what)?;
                let named = self.types.ty(frame.ty).seq.iter();
                let named = named.filter_map(|attr| Some((attr.id.clone()?, &attr.what)));
                let found = |(name, what)| Some((name, self.found(what, long, &frame, deep + 1)?));
                Some(Found::Fields(named.map(found).collect::<Option<_>>()?))
            }
            _ => None,
        }
    }

    /// Keeps what was found of a field, for the expressions that name it.
    fn name(&self, attr: &Attr, frame: &mut Rc<Frame<'a>>, found: Found) {
        if let Some(id) = &attr.id {
            Rc::make_mut(frame).found.push((id.clone(), found));
        }
    }

    /// Counts what is written, which nothing else may bound.
    fn work_on(&mut self, work: u64) -> Done {
        match self.work.checked_sub(work) {
            Some(work) if self.looks > 0 => self.work = work,
            _ => return Err(Fail::Never("there are too many ways to write it")),
        }
        Ok(())
    }

    /// Writes a field of a sequence, or an alternative.
    fn attr(&mut self, attr: &'a Attr, frame: &mut Rc<Frame<'a>>) -> Done {
        self.work_on(1)?;
        match frame.holds(attr) {
            Some(true) => {}
            Some(false) => return Ok(()),
            None => return Err(Fail::Never("a condition of its text is not known")),
        }
        if let (Holds::Names(all), Some(id)) = (&self.top().holds, &attr.id) {
            let all = Rc::clone(all);
            return self.named(attr, &all, id, frame);
        }
        match &attr.means {
            Some(means) => self.means(attr, means, frame),
            None => self.often(attr, frame),
        }
    }

    /// Writes a field that has a name in a structure: all that is left of it
    /// when it is repeated.
    fn named(
        &mut self,
        attr: &'a Attr,
        all: &Rc<Named<'v>>,
        id: &str,
        frame: &mut Rc<Frame<'a>>,
    ) -> Done {
        let place = all.iter().position(|(name, _)| *name == id);
        let next = |printer: &Self| {
            let place = place?;
            let done = printer.top().each[place];
            let next = worth::next_of(all[place].1, done, attr.repeat.is_some())?;
            Some((place, next))
        };
        let Some(repeat) = &attr.repeat else {
            // What is always the same is so whether it is given or not.
            return match (next(self), constant(attr)) {
                (None | Some((_, (Put::Null, _))), Some(_)) => {
                    self.with(Holds::Nothing, |printer| printer.once(attr, frame))
                }
                (Some((_, (value, _))), Some(constant)) if !constant.is(&Is::of(value)) => {
                    self.no_for(id, |_| constant.always())
                }
                (Some((place, next)), _) => self.of_name(attr, place, next, frame),
                (None, None) => self.no_for(id, |_| NOT_GIVEN.into()),
            };
        };
        let times = match repeat {
            Repeat::Many { min } => Some(*min as usize),
            Repeat::ToEnd => Some(0),
            _ => None,
        };
        let Some(min) = times else {
            return Err(Fail::Never("its number of elements is not written yet"));
        };
        let mut count = 0;
        while let Some((place, next)) = next(self) {
            self.of_name(attr, place, next, frame)?;
            count += 1;
        }
        // That there are none is taken too.
        if let Some(place) = place.filter(|_| count == 0) {
            let top = self.top_mut();
            let taken = worth::taken_of(all[place].1) - top.each[place];
            top.done += taken;
            Rc::make_mut(&mut top.each)[place] += taken;
        }
        if count < min {
            return self.no();
        }
        self.wait(Has::NoMore(attr), &Rc::clone(frame), self.out.len(), false)
    }

    /// Writes one value of a field that has a name, which takes so much of
    /// what that has.
    fn of_name(
        &mut self,
        attr: &'a Attr,
        place: usize,
        (value, taken): (&'v Put, usize),
        frame: &mut Rc<Frame<'a>>,
    ) -> Done {
        let is = Is::of(value);
        let sort = match (&attr.means, &attr.what) {
            (Some(_), _) => Sort::Value,
            (None, What::User { .. } | What::Composite { .. } | What::TypeParam(_)) => {
                match self.types.of(frame, &attr.what) {
                    Some(of) => self.types.sort(of),
                    None => return Err(Fail::Never("a type of its text is not known")),
                }
            }
            (None, _) => Sort::Bytes,
        };
        let holds = match sort {
            Sort::Value => Some(Holds::One(is)),
            Sort::Names => names(&is).map(Holds::Names),
            Sort::Bytes => is.text().map(|bytes| Holds::Bytes(bytes[..].into())),
        };
        let top = self.top_mut();
        top.done += taken;
        top.name = Some((place, attr.repeat.is_some()));
        Rc::make_mut(&mut top.each)[place] += taken;
        let Some(holds) = holds else {
            return self.no_for("", |_| match is {
                Is::Null => NOT_GIVEN.into(),
                _ => NO_WAY.into(),
            });
        };
        let once = |printer: &mut Self| match &attr.means {
            Some(means) => printer.meant(attr, means, frame, Self::once),
            None => printer.once(attr, frame),
        };
        self.with(holds, once)?;
        self.top_mut().name = None;
        Ok(())
    }

    /// Writes a piece that is worth something: the next value.
    fn means(&mut self, attr: &'a Attr, means: &'a Meaning, frame: &mut Rc<Frame<'a>>) -> Done {
        self.meant(attr, means, frame, Self::often)
    }

    fn meant(
        &mut self,
        attr: &'a Attr,
        means: &'a Meaning,
        frame: &mut Rc<Frame<'a>>,
        write: fn(&mut Self, &'a Attr, &mut Rc<Frame<'a>>) -> Done,
    ) -> Done {
        // Inside a text, a piece stands for some of its characters.
        if let Holds::Bytes(all) = &self.top().holds {
            let left = &all[self.top().done..];
            let (long, holds) = match means {
                Meaning::Is(Constant::Str(text)) if !text.is_empty() => {
                    match left.starts_with(text.as_bytes()) {
                        true => (text.len(), Holds::Nothing),
                        false => return self.no(),
                    }
                }
                Meaning::Char => match worth::first(left) {
                    Some(first) => (first.len_utf8(), Holds::One(Is::Char(first.into()))),
                    None => return self.no(),
                },
                _ => return self.no(),
            };
            self.top_mut().done += long;
            return self.with(holds, |printer| write(printer, attr, frame));
        }
        let Some(is) = self.top().next().copied() else {
            return self.no();
        };
        self.top_mut().done += 1;
        let holds = match means {
            Meaning::Is(constant) => is.is(constant).then_some(Holds::Nothing),
            Meaning::Text => is.text().map(|bytes| Holds::Bytes(bytes[..].into())),
            Meaning::Char => is.text().and_then(|bytes| {
                let first = worth::first(&bytes)?;
                let is_all = first.len_utf8() == bytes.len();
                is_all.then_some(Holds::One(Is::Char(first.into())))
            }),
            Meaning::List => match is {
                Is::List(items) => Some(Holds::List(items.iter().map(Is::of).collect())),
                _ => None,
            },
            Meaning::Map => match is {
                Is::Map(_, items) => {
                    let pair = |(name, value): &'v (String, Put)| [Is::Name(name), Is::of(value)];
                    Some(Holds::Map(items.iter().flat_map(pair).collect()))
                }
                _ => None,
            },
            Meaning::Number { base } => {
                let is_value = !matches!(is, Is::Char(_));
                self.based += usize::from(*base != 10 && is_value);
                let (start, bans) = (self.save(), self.banned.order.len());
                let mut against = None;
                for rank in 0.. {
                    let mut digits = Vec::new();
                    if !worth::digits(&mut digits, &is, *base, rank) {
                        break;
                    }
                    let holds = Holds::Bytes(digits.into());
                    match self.with(holds, |printer| write(printer, attr, frame)) {
                        Err(Fail::No) => {}
                        Err(Fail::Against(before)) => against = Some(last_of(against, before)),
                        written => return written,
                    }
                    self.back_to(&start);
                    self.banned.back_to(bans);
                }
                if let Some(before) = against {
                    return Err(Fail::Against(before));
                }
                None
            }
        };
        match holds {
            Some(holds) => self.with(holds, |printer| write(printer, attr, frame)),
            None => self.no(),
        }
    }

    /// Writes a field as many times as it is repeated.
    fn often(&mut self, attr: &'a Attr, frame: &mut Rc<Frame<'a>>) -> Done {
        let min = match &attr.repeat {
            None => return self.once(attr, frame),
            Some(Repeat::Times(times)) => {
                let Some(times) = frame.number(times) else {
                    return Err(Fail::Never("its number of elements is not known"));
                };
                for _ in 0..times {
                    self.work_on(1)?;
                    self.once(attr, frame)?;
                }
                return Ok(());
            }
            Some(Repeat::Many { min }) => *min,
            Some(Repeat::ToEnd) => 0,
            Some(Repeat::Until(_)) => {
                return Err(Fail::Never("what ends its repetition is not written yet"));
            }
        };
        let mut starts: Vec<Save<'a, 'v>> = Vec::new();
        let mut count = 0;
        loop {
            let is_enough = count as u64 >= min;
            // What means nothing is written no more than it has to be.
            if is_enough && self.top().is_whole() {
                break;
            }
            self.work_on(1)?;
            starts.truncate(count);
            starts.push(self.save());
            let done = self.top().done;
            let written = self.once(attr, frame);
            let is_over = match &written {
                Ok(()) => is_enough && self.top().done == done,
                Err(Fail::No) => is_enough,
                Err(Fail::Against(before)) if before.choice <= starts[count].made => {
                    is_enough && !self.takes(attr, frame, &starts[count])?
                }
                Err(_) => false,
            };
            if is_over {
                self.back_to(&starts[count]);
                break;
            }
            if let Some(choice) = self.again(&written, starts[0].made) {
                let from = starts.iter().rposition(|save| save.made < choice);
                count = from.expect("the first, at least");
                self.back_to(&starts[count].clone());
                continue;
            }
            written?;
            count += 1;
        }
        self.wait(Has::NoMore(attr), &Rc::clone(frame), self.out.len(), false)
    }

    /// Whether a field takes something of what is left where nothing is before
    /// it. When it does not, it does not matter what it goes against.
    fn takes(
        &mut self,
        attr: &'a Attr,
        frame: &Rc<Frame<'a>>,
        start: &Save<'a, 'v>,
    ) -> Result<bool, Fail> {
        self.back_to(start);
        self.waits = Waits::default();
        let (done, bans) = (self.top().done, self.banned.order.len());
        let taken = std::mem::take(&mut self.taken);
        let written = self.once(attr, &mut Rc::clone(frame));
        let is_more = self.top().done > done;
        self.taken = taken;
        self.back_to(start);
        self.banned.back_to(bans);
        match written {
            Ok(()) => Ok(is_more),
            Err(Fail::Never(why)) => Err(Fail::Never(why)),
            Err(_) => Ok(false),
        }
    }

    /// Writes a field once.
    fn once(&mut self, attr: &'a Attr, frame: &mut Rc<Frame<'a>>) -> Done {
        match &attr.what {
            What::Magic(bytes) => {
                if let Holds::Bytes(all) = &self.top().holds {
                    if !all[self.top().done..].starts_with(bytes) {
                        return self.no();
                    }
                    self.top_mut().done += bytes.len();
                }
                self.put(bytes)
            }
            What::Text(Text::Run { set, min, max }) => {
                let long = self.run(*set, *min, *max, frame)?;
                self.name(attr, frame, Found::Run(long));
                Ok(())
            }
            What::Text(Text::Choice(all)) => self.deeper(|printer| printer.choice(all, frame)),
            What::Text(Text::Ahead(what)) => {
                self.wait(Has::Read(what), &Rc::clone(frame), self.out.len(), true)
            }
            What::Text(Text::Not(what)) => {
                self.wait(Has::NotRead(what), &Rc::clone(frame), self.out.len(), true)
            }
            What::User { .. } | What::Composite { .. } | What::TypeParam(_) => {
                match self.types.inside(frame, &attr.what) {
                    Some(inside) => self.fields(inside),
                    None => Err(Fail::Never("a type of its text is not known")),
                }
            }
            _ => Err(Fail::Never("something that is no text is in it")),
        }
    }

    /// Writes bytes of a class: those of the text that is written, or as few
    /// as may be.
    fn run(
        &mut self,
        set: ByteSet,
        min: u64,
        max: Option<u64>,
        frame: &Rc<Frame<'a>>,
    ) -> Result<usize, Fail> {
        let most = max.map_or(usize::MAX, |max| usize::try_from(max).unwrap_or(usize::MAX));
        let min = usize::try_from(min).unwrap_or(usize::MAX);
        let bytes: Vec<u8> = match &self.top().holds {
            Holds::Bytes(all) => {
                let left = all[self.top().done..].iter();
                left.take(most)
                    .take_while(|byte| set.has(**byte))
                    .copied()
                    .collect()
            }
            _ if min > 4096 => return Err(Fail::Never("a run of its text is too long")),
            _ => match filler(set) {
                Some(byte) => vec![byte; min],
                None if min == 0 => Vec::new(),
                None => return self.no(),
            },
        };
        if bytes.len() < min {
            return self.no();
        }
        if matches!(self.top().holds, Holds::Bytes(_)) {
            self.top_mut().done += bytes.len();
        }
        self.put(&bytes)?;
        if bytes.len() < most {
            self.wait(Has::NoneOf(set), frame, self.out.len(), false)?;
        }
        Ok(bytes.len())
    }

    /// Writes one of several.
    fn choice(&mut self, all: &'a [Attr], frame: &mut Rc<Frame<'a>>) -> Done {
        self.made += 1;
        let choice = self.made;
        let (start, bans) = (self.save(), self.banned.order.len());
        let place = (start.out, all.as_ptr(), self.nested);
        let is_whole = self.top().is_whole();
        // What holds others would be written once more at each level.
        let is_alone = match &self.top().holds {
            Holds::Bytes(_) => false,
            _ => self.top().next().is_none_or(|next| !next.holds_others()),
        };
        let mut best: Option<Best<'a, 'v>> = None;
        let mut against: Option<Taken> = None;
        for (alternative, attr) in all.iter().enumerate() {
            if self.banned.all.contains(&(place, alternative)) {
                continue;
            }
            let at = Taken {
                choice,
                at: place,
                alternative,
            };
            self.taken.push(at);
            // No expression names what an alternative holds.
            let written = self.alternative(all, attr, alternative, &mut Rc::clone(frame));
            self.taken.pop();
            match written {
                Ok(()) => {
                    let mut since = self.waits.iter().take_while(|wait| wait.made >= choice);
                    let is_idle = !is_whole && self.top().done == start.top.done;
                    let is_doubtful = since.any(|wait| wait.doubt);
                    let based = self.based - start.based;
                    let long = self.out.len() - start.out;
                    let rank = match is_alone || is_idle {
                        true => (is_idle, is_doubtful, based, long),
                        false => (is_idle, is_doubtful, 0, 0),
                    };
                    if !is_alone && !is_idle && !is_doubtful {
                        return Ok(());
                    }
                    if best.as_ref().is_none_or(|(least, ..)| rank < *least) {
                        let bytes = self.out[start.out..].to_vec();
                        let taken = (self.top().clone(), self.waits.clone(), self.based);
                        best = Some((rank, bytes, taken));
                    }
                }
                Err(Fail::Never(why)) => return Err(Fail::Never(why)),
                Err(Fail::Against(before)) if before.choice < choice => {
                    against = Some(last_of(against, before));
                }
                Err(Fail::No | Fail::Against(_)) => {}
            }
            self.back_to(&start);
            self.banned.back_to(bans);
        }
        let Some((_, bytes, (top, waits, based))) = best else {
            return match against {
                Some(before) => Err(Fail::Against(before)),
                None => self.no(),
            };
        };
        self.out.extend(bytes);
        *self.top_mut() = top;
        (self.waits, self.based) = (waits, based);
        Ok(())
    }

    /// Writes an alternative, which has to be the first that is read there.
    fn alternative(
        &mut self,
        all: &'a [Attr],
        attr: &'a Attr,
        alternative: usize,
        frame: &mut Rc<Frame<'a>>,
    ) -> Done {
        if frame.holds(attr) != Some(true) {
            return self.no();
        }
        let at = self.out.len();
        self.attr(attr, frame)?;
        let is_empty = self.out.len() == at;
        for before in &all[..alternative] {
            self.wait(Has::NoField(before), &Rc::clone(frame), at, !is_empty)?;
        }
        Ok(())
    }
}

/// What a type of a text is for who reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sort {
    /// A structure, which has names.
    Names,
    /// One value, or several one after the other.
    Value,
    /// The bytes that it reads.
    Bytes,
}

/// A byte of a class, to stand where any would do.
fn filler(set: ByteSet) -> Option<u8> {
    let mut all = b" ".iter().copied().chain(b'!'..=b'~').chain(0..=255);
    all.find(|byte| set.has(*byte))
}
