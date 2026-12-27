//! A text's description as what writes it follows it: each piece has a
//! number, the types it names are found, and so are the names that its
//! expressions ask for. It is made once, whatever is written after.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::super::types::Reads;
use super::super::{Frame, LEVELS, Of, Sort, Types, filler};
use super::ahead::{Known, Readers};
use super::choices::{self, Choice, Facts, LONGEST, Least};
use super::costs::{Cost, Costs};
use crate::expr::{BinOp, EvalError, Expr, UnOp, Value, eval};
use crate::model::{Attr, Meaning, Repeat, Text, What as Said};
use crate::plan::ByteSet;

/// How many types a text may have to be made into steps, and how many pieces:
/// they are followed one inside the other.
const MOST: (usize, usize) = (1000, LEVELS);

/// A piece or a type, by its number.
pub(super) type Id = usize;

/// What the innermost of the values that are written is, as far as the
/// description says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Inside {
    /// Values one after the other, or none.
    Values,
    /// The bytes of a text.
    Bytes,
    /// The fields of a structure, by their names.
    Names,
}

impl Inside {
    fn of(sort: Sort) -> Inside {
        match sort {
            Sort::Names => Inside::Names,
            Sort::Value => Inside::Values,
            Sort::Bytes => Inside::Bytes,
        }
    }
}

pub(super) struct Program<'a> {
    pub bodies: Vec<Body>,
    pub pieces: Vec<Piece<'a>>,
    /// What reads the pieces.
    pub readers: Readers,
    pub costs: Costs,
    arounds: Vec<Around<'a>>,
    /// The name of every field, with its number.
    names: Vec<(&'a str, usize)>,
    /// Where writing starts, and what is there.
    pub start: Start,
    pub sort: Sort,
}

#[derive(Clone, Copy)]
pub(super) enum Start {
    Body(Id),
    Piece(Id),
}

/// A type that is text.
pub(super) struct Body {
    pub pieces: Vec<Id>,
    pub inside: Inside,
    pub facts: Facts,
    /// Whether it may name itself before anything is taken.
    pub is_circle: bool,
}

/// A field, an alternative, or what is looked for ahead.
pub(super) struct Piece<'a> {
    pub cond: Option<Term<'a>>,
    pub name: Option<Name<'a>>,
    pub means: Option<&'a Meaning>,
    pub often: Often<'a>,
    pub what: What<'a>,
    /// What is written around it, and in it.
    pub inside: Inside,
    pub written: Inside,
    /// What a field that has a name in a structure is given as.
    pub named: Option<Sort>,
    /// Whether it is a field of a type, and not an alternative.
    pub is_field: bool,
    /// The bytes that it always is, each time.
    pub always: Option<Vec<u8>>,
    /// Whether what it reads is the same wherever it is: no expression in it
    /// asks for something around it.
    pub is_fixed: bool,
    /// What it may do, each time that it is repeated and as a whole.
    pub element: Facts,
    pub facts: Facts,
    pub least: Least,
    /// What it reads as, once and as a whole.
    pub known: [Known; 2],
}

impl<'a> Piece<'a> {
    /// A piece that is there once, and of which nothing more is said.
    fn new(what: What<'a>) -> Piece<'a> {
        Piece {
            cond: None,
            name: None,
            means: None,
            often: Often::Once,
            what,
            inside: Inside::Values,
            written: Inside::Values,
            named: None,
            is_field: false,
            always: None,
            is_fixed: false,
            element: Facts::default(),
            facts: Facts::default(),
            least: Least::NEVER,
            known: Default::default(),
        }
    }

    /// Whether it is there, once, and worth nothing of its own.
    pub fn is_alone(&self) -> bool {
        let is_once = matches!(self.often, Often::Once) && self.cond.is_none();
        is_once && self.means.is_none() && self.named.is_none()
    }

    /// Whether what it reads ahead is asked for by its name: it is not known
    /// when it is written.
    pub fn is_guess(&self) -> bool {
        self.is_field && self.name.is_some() && matches!(self.what, What::Ahead(_))
    }
}

/// The name of a field.
#[derive(Clone, Copy)]
pub(super) struct Name<'a> {
    pub is: &'a str,
    pub id: usize,
    /// Whether an expression of its type asks for it.
    pub is_asked: bool,
}

/// How many times a piece is there.
pub(super) enum Often<'a> {
    Once,
    Times(Term<'a>),
    ToEnd,
    /// As many as there are, so many at least.
    Many(u64),
    Until,
}

pub(super) enum What<'a> {
    Lit(&'a [u8]),
    Run(Run),
    Choice(Choice),
    Ahead(Id),
    Not(Id),
    Type(Call<'a>),
    /// A type that is not known.
    Unknown,
    /// No text.
    Other,
}

/// A run of bytes of a class.
pub(super) struct Run {
    pub set: ByteSet,
    pub min: usize,
    pub max: usize,
    /// A byte of it, to stand where any would do.
    pub filler: Option<u8>,
}

/// Where a type is named.
pub(super) struct Call<'a> {
    pub body: Id,
    /// Who hands it its numbers, when a composite was given it: which of what
    /// it is given, then which of what that one is given.
    by: Vec<usize>,
    args: Vec<Term<'a>>,
    is_whole: bool,
    /// How many types a composite is given here. Any other type has those of
    /// what names it.
    gives: Option<usize>,
    /// Whether no type is given to who names it.
    is_closed: bool,
    /// Whether what is around it is what is around who names it.
    pub is_same: bool,
}

impl Call<'_> {
    /// Whether it is handed nothing.
    pub fn is_closed(&self) -> bool {
        self.is_whole && self.args.is_empty() && self.is_closed && self.gives.is_none()
    }

    /// Whether what it is handed is always known.
    pub fn is_sure(&self) -> bool {
        let is_sure = |arg: &Term| arg.sure == Some(Sure::Number);
        self.is_whole && self.args.iter().all(is_sure)
    }

    /// The greatest number that it is handed: see [`Term::most`].
    pub fn most(&self) -> Option<(u64, u64)> {
        let mut all = self.args.iter().map(Term::most);
        let most = all.try_fold((0, 0), |(by, more), one| {
            let one = one?;
            Some((by.max(one.0), more.max(one.1)))
        });
        most.filter(|(by, _)| *by == 0 || self.by.is_empty())
    }
}

/// What an expression may ask for.
struct Around<'a> {
    params: Vec<&'a str>,
    fields: Vec<(&'a str, usize)>,
}

/// What the expressions of a type have at hand: what it is handed, and what
/// was found of its fields.
#[derive(Clone, Default)]
pub(super) struct Scope {
    params: Params,
    /// Those of who gave each type that a composite is given.
    given: Vec<Rc<Scope>>,
    pub found: Vec<(usize, Found)>,
}

/// The numbers that a type is handed. Most are handed one or none.
#[derive(Clone)]
enum Params {
    One(Option<i128>),
    All(Vec<Option<i128>>),
}

impl Default for Params {
    fn default() -> Params {
        Params::One(None)
    }
}

impl Params {
    fn all(&self) -> &[Option<i128>] {
        match self {
            Params::One(one) => std::slice::from_ref(one),
            Params::All(all) => all,
        }
    }
}

impl Scope {
    /// The greatest of the numbers that it is handed.
    pub fn most(&self) -> Option<i128> {
        self.params.all().iter().flatten().max().copied()
    }

    /// How far from zero one of them is.
    pub fn widest(&self) -> u64 {
        let wide = |one: &i128| u64::try_from(one.unsigned_abs()).unwrap_or(u64::MAX);
        self.params
            .all()
            .iter()
            .flatten()
            .map(wide)
            .max()
            .unwrap_or(0)
    }

    /// What a type has around it, for who writes it from outside.
    pub fn of(types: &Types, frame: &Frame) -> Scope {
        let params = types.ty(frame.ty).params.iter();
        let is = |id: &str| frame.params.iter().find(|(one, _)| one == id);
        let given = frame.given.iter();
        Scope {
            params: Params::All(params.map(|one| Some(is(&one.id)?.1)).collect()),
            given: given
                .map(|given| Rc::new(Scope::of(types, &given.by)))
                .collect(),
            found: Vec::new(),
        }
    }
}

/// What was found of a field that has a name, as far as it can be asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// A run of so many bytes.
    Run(usize),
    Fields(Vec<(usize, Found)>),
    Other,
}

/// An expression.
pub(super) struct Term<'a> {
    expr: &'a Expr,
    around: usize,
    quick: Option<Quick>,
    /// What it is always worth, when it is always worth something.
    pub sure: Option<Sure>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sure {
    Number,
    Truth,
}

impl Term<'_> {
    /// The greatest number that it is worth, when that is known: so much for
    /// each of the greatest one that its type is handed, and so much more.
    pub fn most(&self) -> Option<(u64, u64)> {
        self.quick.as_ref()?.most()
    }

    /// Whether it asks for nothing.
    fn is_fixed(&self) -> bool {
        self.quick.as_ref().is_some_and(Quick::is_fixed)
    }
}

/// The expressions that most descriptions have, ready to be worked out.
enum Quick {
    Number(i128),
    Truth(bool),
    Param(usize),
    /// The length of a run, by the names that lead to it.
    Long(Vec<usize>),
    Not(Box<Quick>),
    Two(BinOp, Box<Quick>, Box<Quick>),
}

#[derive(Clone, Copy, PartialEq)]
enum Worth {
    Number(i128),
    Truth(bool),
}

impl Quick {
    fn is_fixed(&self) -> bool {
        match self {
            Quick::Number(_) | Quick::Truth(_) => true,
            Quick::Param(_) | Quick::Long(_) => false,
            Quick::Not(of) => of.is_fixed(),
            Quick::Two(_, a, b) => a.is_fixed() && b.is_fixed(),
        }
    }

    fn most(&self) -> Option<(u64, u64)> {
        match self {
            Quick::Number(one) => Some((0, u64::try_from(one.unsigned_abs()).ok()?)),
            Quick::Param(_) => Some((1, 0)),
            // It is guessed, no longer than that.
            Quick::Long(_) => Some((1, 2)),
            Quick::Two(BinOp::Add | BinOp::Sub, a, b) => {
                let (a, b) = (a.most()?, b.most()?);
                Some((a.0.checked_add(b.0)?, a.1.checked_add(b.1)?))
            }
            Quick::Truth(_) | Quick::Not(_) | Quick::Two(..) => None,
        }
    }

    /// What it is worth, when that needs no more than what is here.
    fn worth(&self, scope: &Scope) -> Option<Worth> {
        Some(match self {
            Quick::Number(number) => Worth::Number(*number),
            Quick::Truth(is) => Worth::Truth(*is),
            Quick::Param(param) => Worth::Number((*scope.params.all().get(*param)?)?),
            Quick::Long(path) => {
                let (first, rest) = path.split_first()?;
                // Of a field that is there twice the last one counts, and the
                // first one in what was found of another.
                let mut named = scope.found.iter().rev();
                let mut found = &named.find(|(one, _)| one == first)?.1;
                for name in rest {
                    let Found::Fields(all) = found else {
                        return None;
                    };
                    found = &all.iter().find(|(one, _)| one == name)?.1;
                }
                match found {
                    Found::Run(long) => Worth::Number(*long as i128),
                    _ => return None,
                }
            }
            Quick::Not(of) => match of.worth(scope)? {
                Worth::Truth(is) => Worth::Truth(!is),
                Worth::Number(_) => return None,
            },
            Quick::Two(op @ (BinOp::And | BinOp::Or), a, b) => {
                let Worth::Truth(is) = a.worth(scope)? else {
                    return None;
                };
                match is == (*op == BinOp::And) {
                    true => match b.worth(scope)? {
                        Worth::Truth(is) => Worth::Truth(is),
                        Worth::Number(_) => return None,
                    },
                    false => Worth::Truth(is),
                }
            }
            Quick::Two(op, a, b) => {
                let (Worth::Number(a), Worth::Number(b)) = (a.worth(scope)?, b.worth(scope)?)
                else {
                    return None;
                };
                match op {
                    BinOp::Add => Worth::Number(a.checked_add(b)?),
                    BinOp::Sub => Worth::Number(a.checked_sub(b)?),
                    BinOp::Eq => Worth::Truth(a == b),
                    BinOp::Ne => Worth::Truth(a != b),
                    BinOp::Lt => Worth::Truth(a < b),
                    BinOp::Le => Worth::Truth(a <= b),
                    BinOp::Gt => Worth::Truth(a > b),
                    BinOp::Ge => Worth::Truth(a >= b),
                    _ => return None,
                }
            }
        })
    }
}

/// What an expression is worked out in, when it is not a quick one.
struct Names<'s, 'a> {
    around: &'s Around<'a>,
    fields: &'s [(&'a str, usize)],
    scope: &'s Scope,
    handed: RefCell<Vec<&'s Found>>,
}

impl<'s> Names<'s, '_> {
    fn value(&self, found: &'s Found) -> Value {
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

impl crate::expr::Env for Names<'_, '_> {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        let id = self.around.fields.iter().find(|(one, _)| *one == name);
        let found = id.and_then(|(_, id)| {
            let mut all = self.scope.found.iter().rev();
            all.find(|(one, _)| one == id)
        });
        let param = self.around.params.iter().position(|one| *one == name);
        let param = param.and_then(|at| *self.scope.params.all().get(at)?);
        match (found, param) {
            (Some((_, found)), _) => Ok(self.value(found)),
            (None, Some(number)) => Ok(Value::Int(number)),
            (None, None) => Err(EvalError::UnknownName(name.into())),
        }
    }

    fn member(&self, obj: u64, name: &str) -> Result<Value, EvalError> {
        let held = self.handed.borrow()[obj as usize];
        let id = self.fields.iter().find(|(one, _)| *one == name);
        let found = match (held, id) {
            (Found::Fields(all), Some((_, id))) => all.iter().find(|(one, _)| one == id),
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

impl<'a> Program<'a> {
    fn eval(&self, term: &Term, scope: &Scope) -> Option<Value> {
        let names = Names {
            around: &self.arounds[term.around],
            fields: &self.names,
            scope,
            handed: RefCell::new(Vec::new()),
        };
        eval(term.expr, &names).ok()
    }

    /// What it costs to go into where writing starts.
    pub fn cost(&self) -> Cost {
        match self.start {
            Start::Body(body) => self.costs.bodies[body],
            Start::Piece(piece) => self.costs.own[piece],
        }
    }

    pub fn number(&self, term: &Term, scope: &Scope) -> Option<i128> {
        if let Some(Worth::Number(number)) = term.quick.as_ref().and_then(|of| of.worth(scope)) {
            return Some(number);
        }
        match self.eval(term, scope)? {
            Value::Int(number) => Some(number),
            _ => None,
        }
    }

    pub fn truth(&self, term: &Term, scope: &Scope) -> Option<bool> {
        if let Some(Worth::Truth(is)) = term.quick.as_ref().and_then(|of| of.worth(scope)) {
            return Some(is);
        }
        match self.eval(term, scope)? {
            Value::Bool(is) => Some(is),
            _ => None,
        }
    }

    /// Whether what a piece asks for holds.
    pub fn holds(&self, piece: &Piece, scope: &Scope) -> Option<bool> {
        match &piece.cond {
            None => Some(true),
            Some(cond) => self.truth(cond, scope),
        }
    }

    /// What a type has around it where it is named.
    pub fn inside(&self, call: &Call, by: &Scope) -> Option<Scope> {
        if call.is_same {
            return Some(by.clone());
        }
        let mut by = by;
        for given in &call.by {
            // Nothing is around what is looked at alone.
            by = by.given.get(*given)?;
        }
        if !call.is_whole {
            return None;
        }
        let mut numbers = call.args.iter().map(|arg| self.number(arg, by).map(Some));
        Some(Scope {
            params: match call.args.len() {
                0 => Params::default(),
                1 => Params::One(numbers.next()??),
                _ => Params::All(numbers.collect::<Option<_>>()?),
            },
            given: match call.gives {
                Some(count) => {
                    let by = Rc::new(by.clone());
                    (0..count).map(|_| Rc::clone(&by)).collect()
                }
                None => by.given.clone(),
            },
            found: Vec::new(),
        })
    }

    /// What is found where every run that has a name is so long.
    pub fn found(&self, of: Id, long: usize, deep: usize) -> Option<Found> {
        match &self.pieces[of].what {
            What::Run(_) => Some(Found::Run(long)),
            What::Type(call) if deep < 8 => {
                let pieces = self.bodies[call.body].pieces.iter();
                let named = pieces.filter_map(|one| Some((self.pieces[*one].name?.id, *one)));
                let found = |(name, one)| Some((name, self.found(one, long, deep + 1)?));
                Some(Found::Fields(named.map(found).collect::<Option<_>>()?))
            }
            _ => None,
        }
    }
}

/// Makes a program from the types of a text.
struct Maker<'t, 'a> {
    types: &'t Types<'a>,
    /// Whether a number that is handed may not be there.
    is_open: bool,
    bodies: Vec<Option<Body>>,
    pieces: Vec<Piece<'a>>,
    arounds: Vec<Around<'a>>,
    names: Vec<(&'a str, usize)>,
    ids: HashMap<&'a str, usize>,
    /// The number of each type, with what it is given and what is written
    /// in it.
    known: HashMap<(Marks, Inside), Id>,
    around: HashMap<usize, usize>,
    sorts: HashMap<Marks, Sort>,
    left: Vec<(Id, Frame<'a>, Inside)>,
    /// The fields of the type that is made now that are there whatever is
    /// written, with what is read ahead for them.
    seen: Vec<(&'a str, Option<&'a Said>)>,
    /// That type.
    from: Option<Frame<'a>>,
    /// The names that its expressions ask for.
    asked: HashSet<&'a str>,
}

impl<'a> Program<'a> {
    /// `is_worth`: whether there is a value to write. Nothing when there are
    /// more types or pieces than [`MOST`].
    pub fn new(types: &Types<'a>, of: &Of<'a>, is_worth: bool) -> Option<Program<'a>> {
        let (Of::Type(frame) | Of::Field(frame, _)) = of;
        let mut maker = Maker {
            types,
            is_open: !types.has_all_params(frame),
            bodies: Vec::new(),
            pieces: Vec::new(),
            arounds: Vec::new(),
            names: Vec::new(),
            ids: HashMap::new(),
            known: HashMap::new(),
            around: HashMap::new(),
            sorts: HashMap::new(),
            left: Vec::new(),
            seen: Vec::new(),
            from: None,
            asked: HashSet::new(),
        };
        let mut sort = Sort::Value;
        let start = match of {
            Of::Type(frame) => {
                let mut inside = Inside::Values;
                if is_worth {
                    sort = types.sort(frame.clone());
                    inside = Inside::of(sort);
                }
                Start::Body(maker.body(frame.clone(), inside))
            }
            Of::Field(frame, attr) => {
                let inside = Inside::Values;
                Start::Piece(maker.piece(frame, attr, inside, is_worth, false))
            }
        };
        while let Some((id, frame, inside)) = maker.left.pop() {
            maker.make(id, &frame, inside);
            if maker.bodies.len() > MOST.0 || maker.pieces.len() > MOST.1 {
                return None;
            }
        }
        let bodies = maker.bodies.into_iter().map(|body| body.expect("made"));
        let bodies: Vec<Body> = bodies.collect();
        let mut program = Program {
            readers: Readers::new(&maker.pieces, &bodies),
            costs: Costs::default(),
            bodies,
            pieces: maker.pieces,
            arounds: maker.arounds,
            names: maker.names,
            start,
            sort,
        };
        choices::settle(&mut program);
        program.costs = Costs::new(&program);
        Some(program)
    }
}

impl<'a> Maker<'_, 'a> {
    /// The number of a type, which is made later when it is not yet.
    fn body(&mut self, frame: Frame<'a>, inside: Inside) -> Id {
        let key = (marks(&frame), inside);
        if let Some(id) = self.known.get(&key) {
            return *id;
        }
        let id = self.bodies.len();
        self.bodies.push(None);
        self.known.insert(key, id);
        self.left.push((id, frame, inside));
        id
    }

    fn make(&mut self, id: Id, frame: &Frame<'a>, inside: Inside) {
        let seq = &self.types.ty(frame.ty).seq;
        self.seen.clear();
        self.from = Some(frame.clone());
        self.asked = HashSet::new();
        for attr in seq {
            asked(attr, &mut self.asked);
        }
        let mut pieces = Vec::with_capacity(seq.len());
        for attr in seq {
            let is_named = inside == Inside::Names && attr.id.is_some();
            pieces.push(self.piece(frame, attr, inside, is_named, true));
            let Some(name) = &attr.id else {
                continue;
            };
            match &attr.what {
                Said::Text(Text::Ahead(what)) => {
                    self.seen.push((name, Some(what)));
                }
                Said::Text(Text::Run { .. }) if attr.cond.is_none() && attr.repeat.is_none() => {
                    self.seen.push((name, None));
                }
                _ => {}
            }
        }
        self.bodies[id] = Some(Body {
            pieces,
            inside,
            facts: Facts::default(),
            is_circle: false,
        });
    }

    fn id(&mut self, name: &'a str) -> usize {
        let names = &mut self.names;
        *self.ids.entry(name).or_insert_with(|| {
            names.push((name, names.len()));
            names.len() - 1
        })
    }

    fn around(&mut self, ty: usize) -> usize {
        if let Some(around) = self.around.get(&ty) {
            return *around;
        }
        let of = self.types.ty(ty);
        let fields = of.seq.iter().filter_map(|attr| attr.id.as_deref());
        let fields = fields.map(|name| (name, self.id(name))).collect();
        self.arounds.push(Around {
            params: of.params.iter().map(|param| &param.id[..]).collect(),
            fields,
        });
        let around = self.arounds.len() - 1;
        self.around.insert(ty, around);
        around
    }

    /// `is_named`: whether it is given by its name in a structure. `is_field`:
    /// whether it is a field of a type, and not an alternative.
    fn piece(
        &mut self,
        frame: &Frame<'a>,
        attr: &'a Attr,
        inside: Inside,
        is_named: bool,
        is_field: bool,
    ) -> Id {
        let named = is_named.then(|| self.given_as(frame, attr));
        let written = match named {
            Some(sort) => Inside::of(sort),
            None => inside,
        };
        let written = match &attr.means {
            None => written,
            Some(Meaning::Text | Meaning::Number { .. }) => Inside::Bytes,
            Some(_) => Inside::Values,
        };
        let cond = attr.cond.as_ref().map(|cond| self.term(frame, cond, true));
        let often = match &attr.repeat {
            None => Often::Once,
            Some(Repeat::Times(times)) => Often::Times(self.term(frame, times, true)),
            Some(Repeat::ToEnd) => Often::ToEnd,
            Some(Repeat::Many { min }) => Often::Many(*min),
            Some(Repeat::Until(_)) => Often::Until,
        };
        let what = self.what(frame, &attr.what, written);
        let name = attr.id.as_deref().map(|is| Name {
            is,
            id: self.id(is),
            is_asked: is_field && self.asked.contains(is),
        });
        let is_fixed = cond.as_ref().is_none_or(Term::is_fixed)
            && !matches!(&often, Often::Times(times) if !times.is_fixed())
            && self.is_fixed(&what);
        // The same each time that it is written, and nobody asks how long.
        let always = match &what {
            _ if written == Inside::Bytes || name.is_some_and(|name| name.is_asked) => None,
            What::Lit(bytes) => Some(bytes.to_vec()),
            What::Run(run) if run.min == run.max && run.min <= LONGEST => {
                run.filler.map(|byte| vec![byte; run.min])
            }
            _ => None,
        };
        self.push(Piece {
            cond,
            name,
            means: attr.means.as_ref(),
            often,
            inside,
            written,
            named,
            is_field,
            always,
            is_fixed,
            ..Piece::new(what)
        })
    }

    fn push(&mut self, piece: Piece<'a>) -> Id {
        self.pieces.push(piece);
        self.pieces.len() - 1
    }

    /// What a field of a structure is, for who gives it.
    fn given_as(&mut self, frame: &Frame<'a>, attr: &'a Attr) -> Sort {
        match (&attr.means, &attr.what) {
            (Some(_), _) => Sort::Value,
            (None, Said::User { .. } | Said::Composite { .. } | Said::TypeParam(_)) => {
                match self.types.reads(frame, &attr.what) {
                    Some(reads) => {
                        let types = self.types;
                        let sort = || types.sort(reads.frame.clone());
                        *self.sorts.entry(marks(&reads.frame)).or_insert_with(sort)
                    }
                    // It is refused before it is written.
                    None => Sort::Bytes,
                }
            }
            (None, _) => Sort::Bytes,
        }
    }

    fn what(&mut self, frame: &Frame<'a>, what: &'a Said, inside: Inside) -> What<'a> {
        let as_size = |count: u64| usize::try_from(count).unwrap_or(usize::MAX);
        match what {
            Said::Magic(bytes) => What::Lit(bytes),
            Said::Text(Text::Run { set, min, max }) => What::Run(Run {
                set: *set,
                min: as_size(*min),
                max: max.map_or(usize::MAX, as_size),
                filler: filler(*set),
            }),
            Said::Text(Text::Choice(all)) => {
                let all = all.iter().map(|attr| {
                    let is_named = inside == Inside::Names && attr.id.is_some();
                    self.piece(frame, attr, inside, is_named, false)
                });
                What::Choice(Choice::new(all.collect()))
            }
            Said::Text(Text::Ahead(what)) => What::Ahead(self.ahead(frame, what)),
            Said::Text(Text::Not(what)) => What::Not(self.ahead(frame, what)),
            Said::User { .. } | Said::Composite { .. } | Said::TypeParam(_) => {
                match self.types.reads(frame, what) {
                    Some(reads) => What::Type(self.call(reads, inside)),
                    None => What::Unknown,
                }
            }
            _ => What::Other,
        }
    }

    /// What is only read, and not written.
    fn ahead(&mut self, frame: &Frame<'a>, of: &'a Said) -> Id {
        let what = self.what(frame, of, Inside::Values);
        let is_fixed = self.is_fixed(&what);
        self.push(Piece {
            is_fixed,
            ..Piece::new(what)
        })
    }

    fn call(&mut self, reads: Reads<'_, 'a>, inside: Inside) -> Call<'a> {
        let of = self.types.ty(reads.frame.ty);
        let mut names = HashSet::new();
        of.seq.iter().for_each(|attr| asked(attr, &mut names));
        // What was found of a field is around those of its type alone.
        let keeps = of.seq.iter().any(|attr| {
            let is_ahead = matches!(attr.what, Said::Text(Text::Ahead(_)));
            (attr.id.as_deref()).is_some_and(|name| is_ahead || names.contains(name))
        });
        let is_here = reads.by.is_empty();
        let args = reads.args.iter().take(of.params.len());
        let args: Vec<_> = args.map(|arg| self.term(reads.who, arg, is_here)).collect();
        let mut each = args.iter().enumerate();
        let is_same =
            |(at, arg): (_, &Term)| matches!(arg.quick, Some(Quick::Param(param)) if param == at);
        let is_whole = args.len() == of.params.len();
        Call {
            is_same: !keeps
                && is_whole
                && reads.gives.is_none_or(|gives| gives == 0)
                && match args.is_empty() {
                    true => reads.frame.given.is_empty(),
                    false => is_here && each.all(is_same),
                },
            is_closed: reads.frame.given.is_empty(),
            body: self.body(reads.frame, inside),
            by: reads.by,
            args,
            is_whole,
            gives: reads.gives,
        }
    }

    fn is_fixed(&self, what: &What) -> bool {
        match what {
            What::Lit(_) | What::Run(_) => true,
            What::Choice(choice) => choice.all.iter().all(|one| self.pieces[*one].is_fixed),
            What::Ahead(of) | What::Not(of) => self.pieces[*of].is_fixed,
            What::Type(call) => call.is_closed && call.args.iter().all(Term::is_fixed),
            What::Unknown | What::Other => false,
        }
    }

    /// `is_here`: whether it is worked out where it stands.
    fn term(&mut self, frame: &Frame<'a>, expr: &'a Expr, is_here: bool) -> Term<'a> {
        let around = self.around(frame.ty);
        let (quick, sure) = self.quick(around, expr, is_here).unzip();
        Term {
            expr,
            around,
            quick,
            sure: sure.flatten(),
        }
    }

    /// An expression ready to be worked out, and what it is always worth.
    fn quick(
        &mut self,
        around: usize,
        expr: &'a Expr,
        is_here: bool,
    ) -> Option<(Quick, Option<Sure>)> {
        let of = &self.arounds[around];
        let is_field = |name: &str| of.fields.iter().any(|(one, _)| *one == name);
        Some(match expr {
            Expr::Int(number) => (Quick::Number(*number), Some(Sure::Number)),
            Expr::Bool(is) => (Quick::Truth(*is), Some(Sure::Truth)),
            Expr::Name(name) if !is_field(name) => {
                let param = of.params.iter().position(|one| one == name)?;
                (Quick::Param(param), (!self.is_open).then_some(Sure::Number))
            }
            Expr::Unary(UnOp::Not, one) => {
                let (one, sure) = self.quick(around, one, is_here)?;
                let sure = sure.filter(|sure| *sure == Sure::Truth);
                (Quick::Not(one.into()), sure)
            }
            Expr::Binary(op, a, b) => {
                let (a, is_a) = self.quick(around, a, is_here)?;
                let (b, is_b) = self.quick(around, b, is_here)?;
                let are = |sure| is_a == Some(sure) && is_b == Some(sure);
                let sure = match op {
                    BinOp::Add | BinOp::Sub => are(Sure::Number).then_some(Sure::Number),
                    BinOp::And | BinOp::Or => are(Sure::Truth).then_some(Sure::Truth),
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        are(Sure::Number).then_some(Sure::Truth)
                    }
                    _ => return None,
                };
                (Quick::Two(*op, a.into(), b.into()), sure)
            }
            Expr::Member(run, name) if matches!(&name[..], "length" | "size") => {
                let mut names: Vec<&'a str> = Vec::new();
                let mut left = &**run;
                while let Expr::Member(base, name) = left {
                    names.push(name);
                    left = base;
                }
                let Expr::Name(first) = left else {
                    return None;
                };
                if !is_field(first) {
                    return None;
                }
                names.push(first);
                names.reverse();
                let is_run = is_here && self.is_run(&names);
                let path = names.iter().map(|name| self.id(name)).collect();
                (Quick::Long(path), is_run.then_some(Sure::Number))
            }
            _ => return None,
        })
    }

    /// Whether these names lead to a run that is always found.
    fn is_run(&self, names: &[&str]) -> bool {
        let mut seen = self.seen.iter().rev();
        let Some((_, ahead)) = seen.find(|(one, _)| *one == names[0]) else {
            return false;
        };
        let (Some(what), Some(from)) = (*ahead, &self.from) else {
            return ahead.is_none() && names.len() == 1;
        };
        let (mut what, mut frame) = (what, from.clone());
        for name in &names[1..] {
            let Some(reads) = self.types.reads(&frame, what) else {
                return false;
            };
            let seq = &self.types.ty(reads.frame.ty).seq;
            let Some(attr) = seq.iter().find(|attr| attr.id.as_deref() == Some(name)) else {
                return false;
            };
            (what, frame) = (&attr.what, reads.frame);
        }
        matches!(what, Said::Text(Text::Run { .. }))
    }
}

/// Types, each with how many it is given and what they are.
type Marks = Vec<(usize, usize)>;

fn marks(frame: &Frame) -> Marks {
    let mut marks = Vec::new();
    frame.marks(&mut marks);
    marks
}

/// The names that the expressions of a field ask for.
fn asked<'a>(attr: &'a Attr, names: &mut HashSet<&'a str>) {
    let mut exprs: Vec<&'a Expr> = attr.cond.iter().collect();
    if let Some(Repeat::Times(times)) = &attr.repeat {
        exprs.push(times);
    }
    let mut whats = vec![&attr.what];
    while let Some(what) = whats.pop() {
        match what {
            Said::Text(Text::Choice(all)) => all.iter().for_each(|attr| asked(attr, names)),
            Said::Text(Text::Ahead(what) | Text::Not(what)) => whats.push(what),
            Said::User { args, .. } => exprs.extend(args),
            Said::Composite { args, types, .. } => {
                exprs.extend(args);
                whats.extend(types);
            }
            _ => {}
        }
    }
    while let Some(expr) = exprs.pop() {
        match expr {
            Expr::Name(name) => {
                names.insert(name);
            }
            expr => exprs.extend(expr.parts()),
        }
    }
}
