//! Sizes known before anything is read: of a type, of a field, and of what
//! `sizeof` names.
//!
//! There are two of them ([`Counted`]), for a field that may not be there.
//!
//! What a description asks for, with `_sizeof` and `sizeof<>`, is a size of
//! the description itself. The guide of Kaitai says nothing of it. Its test
//! suite gives the size of a number, of bytes of a constant size, of a
//! structure whose fields all have one, and of a field with a `size`, which
//! is that size. Its compiler settles that every field counts, whether it
//! is there or not, that the bits are added up with nothing between, and
//! that a size in bytes is rounded up, once: `b4`, `u1` and `b4` are two
//! bytes, though reading them takes three. One reading is added: what is
//! asked of an instance read like a field is what its description says, as
//! for a field of the sequence. The descriptions of the gallery ask for it.
//!
//! What a plan needs, to find an element of an array without reading those
//! before it, is how many bytes are taken in any file. What is not bits
//! then starts on a byte. A field under a condition has such a size when it
//! takes no byte where it is there: it takes none either way.

use std::cell::OnceCell;
use std::collections::HashMap;

use crate::expr::{self, Env, EvalError, Expr, Value};
use crate::model::{Attr, Extent, Library, Number, Repeat, Size, Switch, What};
use crate::plan::Num;
use crate::plan::build::num;
use crate::prim::{Prim, bits_named};

use super::cases::{as_it_stands, may_stand};
use super::casts::seen;
use super::scope::Scope;
use super::unplaced::Moved;
use super::{Lowerer, Source};

/// Through how many types inside one another a size is worked out.
const SIZED: usize = 64;

/// An expression that names nothing is a constant.
struct Nothing;

impl Env for Nothing {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.to_string()))
    }
}

/// What a size counts.
#[derive(Clone, Copy, PartialEq)]
enum Counted {
    /// What `_sizeof` says: every field, as if it were there.
    Said,
    /// What is taken in any file.
    Taken,
}

/// The types that a size is worked out through.
#[derive(Default)]
struct Through {
    /// How many stand around the one that is looked at.
    above: usize,
    /// Those whose size was found, with how many types inside one another
    /// each is. What several fields read is worked out once.
    known: HashMap<usize, (u64, usize)>,
}

/// How many bytes these bits take: a byte that is begun is one.
pub(crate) fn bytes_for(bits: u64) -> u64 {
    bits.div_ceil(8)
}

/// What is known of the types of a library before anything is read, for
/// whoever works a value out without a plan: their sizes, in bits, and
/// whether their streams are moved.
pub(crate) struct Sizes<'a> {
    lowerer: Lowerer<'a>,
    moved: OnceCell<Moved>,
    bits: OnceCell<bool>,
}

impl<'a> Sizes<'a> {
    pub(crate) fn new(library: &'a Library) -> Sizes<'a> {
        let again = None;
        Sizes {
            lowerer: Lowerer::new(Source { library, again }),
            moved: OnceCell::new(),
            bits: OnceCell::new(),
        }
    }

    /// That of a type, by its place in [`crate::model::tree::Tree`].
    pub(crate) fn of_type(&self, ty: usize) -> Option<u64> {
        self.lowerer.bits_of_type(ty)
    }

    /// That of what an expression names, from the type it stands in.
    /// `it` is the field that `_` stands for there.
    pub(crate) fn of(&self, from: usize, it: Option<&'a Attr>, named: &Expr) -> Option<u64> {
        self.lowerer.bits_of(from, it, named)
    }

    /// Whether an instance with no position may leave the stream that a type
    /// is read in somewhere else than where the sequence ended.
    pub(crate) fn is_moved(&self, ty: usize) -> bool {
        self.moved.get_or_init(|| self.lowerer.moved()).has(ty)
    }

    /// The instances with no position of a type that move its stream, when
    /// nothing else that is read there does.
    pub(crate) fn moved_by(&self, ty: usize) -> Option<Vec<usize>> {
        let moved = self.moved.get_or_init(|| self.lowerer.moved());
        (!moved.below(ty)).then(|| self.lowerer.that_take(ty))
    }

    /// Whether a type of the library reads bit fields.
    pub(crate) fn has_bits(&self) -> bool {
        *self.bits.get_or_init(|| self.lowerer.has_bits())
    }

    /// Whether a type starts by reading whole bytes, whatever happens.
    pub(crate) fn starts_whole(&self, ty: usize) -> bool {
        self.lowerer.starts_whole(ty)
    }

    /// That of what `sizeof<name>` names.
    pub(crate) fn of_name(&self, from: usize, name: &str) -> Option<u64> {
        self.lowerer.bits_of_name(from, name)
    }
}

impl<'a> Lowerer<'a> {
    /// How many bits `_sizeof` says that the sequence of a type takes, when
    /// that is known without reading anything: every field has a size of
    /// its own. One more than [`SIZED`] types down has no such size, and so
    /// a type inside itself has none.
    pub(super) fn bits_of_type(&self, ty: usize) -> Option<u64> {
        let through = &mut Through::default();
        Some(self.bits_through(ty, Counted::Said, through)?.0)
    }

    /// How many bits a field takes in any file, all its elements together,
    /// when that is known without reading anything. A field under a
    /// condition takes as many whether it is there or not only when it
    /// takes none.
    pub(super) fn bits_taken(&self, ty: usize, attr: &Attr) -> Option<u64> {
        let through = &mut Through::default();
        Some(self.bits_of_field(ty, attr, Counted::Taken, through)?.0)
    }

    /// The bits of the sequence of a type, and how many types inside one
    /// another it is: one when it reads no other.
    fn bits_through(
        &self,
        ty: usize,
        counted: Counted,
        through: &mut Through,
    ) -> Option<(u64, usize)> {
        let above = through.above;
        if let Some(&(bits, types)) = through.known.get(&ty) {
            return (above + types <= SIZED).then_some((bits, types));
        }
        if above >= SIZED || self.is_opaque(ty) {
            return None;
        }
        // An instance with no position may be read between two fields.
        if counted == Counted::Taken && self.takes_unplaced(ty) {
            return None;
        }
        through.above += 1;
        let mut fields = self.nodes[ty].ty.seq.iter();
        let total = fields.try_fold((0u64, 1), |(total, types), attr| {
            // What is not bits is read from the start of a byte, which is
            // not in what is said of the type.
            let start = match (&attr.what, counted) {
                (What::Bits { .. }, _) | (_, Counted::Said) => total,
                // A structure may go on from the middle of one, and takes
                // then another number of bits.
                (What::User { path, .. }, _)
                    if attr.extent.is_none()
                        && !total.is_multiple_of(8)
                        && !self.starts_whole(self.find_type(ty, path)?) =>
                {
                    return None;
                }
                (_, Counted::Taken) => total.next_multiple_of(8),
            };
            // A field that may not be there, and takes nothing where it
            // is, still ends a byte that bits began: only where it is.
            if attr.cond.is_some() && counted == Counted::Taken && start != total {
                return None;
            }
            let (bits, below) = self.bits_of_field(ty, attr, counted, through)?;
            Some((start.checked_add(bits)?, types.max(1 + below)))
        });
        through.above -= 1;
        through.known.insert(ty, total?);
        total
    }

    /// The bits of a field, all its elements together, and how many types
    /// inside one another it reads.
    fn bits_of_field(
        &self,
        ty: usize,
        attr: &Attr,
        counted: Counted,
        through: &mut Through,
    ) -> Option<(u64, usize)> {
        let fixed = |count: &Expr| match (self.constant(ty, count), expr::eval(count, &Nothing)) {
            (Some(count), _) => u64::try_from(count).ok(),
            (None, Ok(Value::Int(count))) => u64::try_from(count).ok(),
            _ => None,
        };
        let count = match &attr.repeat {
            Some(Repeat::ToEnd | Repeat::Until(_) | Repeat::Many { .. }) => return None,
            Some(Repeat::Times(count)) => fixed(count)?,
            None => 1,
        };
        let mut types = 0;
        let one = match (&attr.extent, &attr.what) {
            // A number that it may be has a size of its own.
            (Some(_), What::Switch(_)) if may_stand(attr) => return None,
            (Some(Extent::Sized { size, .. }), _) => match size {
                Size::Bytes(len) => fixed(len)?.checked_mul(8)?,
                Size::ToEnd => return None,
            },
            (Some(Extent::Terminated(_)), _) => return None,
            (None, What::Magic(fixed)) => 8 * fixed.len() as u64,
            (None, What::Number(Number::Exact(prim))) => 8 * prim.size() as u64,
            (None, What::Number(Number::Default { bytes, .. })) => 8 * *bytes as u64,
            (None, What::Bits { width, .. }) => u64::from(*width),
            (None, What::User { path, .. }) => {
                let callee = self.find_type(ty, path)?;
                let (bits, below) = self.bits_through(callee, counted, through)?;
                types = below;
                bits
            }
            (None, What::Bytes | What::Str { .. } | What::Switch(_)) => return None,
            (None, What::Opaque | What::Text(_) | What::Composite { .. }) => return None,
            (None, What::TypeParam(_)) => return None,
        };
        // Structures that end inside a byte do not all take as much.
        let alike = matches!(attr.what, What::Bits { .. }) || count == 1;
        if counted == Counted::Taken && !alike && !one.is_multiple_of(8) {
            return None;
        }
        let bits = count.checked_mul(one)?;
        let there = attr.cond.is_none() || counted == Counted::Said || bits == 0;
        there.then_some((bits, types))
    }

    /// The field that names lead to from a type, each a field of the
    /// structure before it, and the type it stands in. A name may be that
    /// of an instance read like a field: its size is what its description
    /// says, wherever it is read.
    pub(super) fn attr_named(&self, mut ty: usize, names: &[&str]) -> Option<(usize, &'a Attr)> {
        let (last, through) = names.split_last()?;
        let place = |ty: usize, name: &str| {
            let mut fields = self.nodes[ty].ty.seq.iter();
            let field = fields.position(|attr| attr.id.as_deref() == Some(name));
            field.or_else(|| self.instance_at(ty, name))
        };
        let mut through = through.iter();
        while let Some(name) = through.next() {
            let at = place(ty, name)?;
            let next = through.as_slice().first().and_then(|name| seen(name));
            ty = match (next, &self.attr_at(ty, at).what) {
                (Some(cast), _) => {
                    through.next();
                    Some(cast).filter(|cast| self.reads(ty, at, *cast))?
                }
                (None, what) => self.type_of(ty, what)?,
            };
        }
        Some((ty, self.attr_at(ty, place(ty, last)?)))
    }

    /// The type that names start from, written in the type `from`, and
    /// the names that are left: `_root` and `_parent` are taken.
    pub(super) fn named_from<'n>(
        &self,
        from: usize,
        mut names: &'n [&'n str],
    ) -> Option<(usize, &'n [&'n str])> {
        let mut ty = from;
        while let [first @ ("_root" | "_parent"), rest @ ..] = names {
            ty = match *first {
                "_root" => self.top(ty),
                _ => self.above[ty]?,
            };
            names = rest;
        }
        Some((ty, names))
    }

    /// How many bits a field takes as `_sizeof` says it, all its elements
    /// together.
    pub(super) fn bits_said(&self, ty: usize, attr: &Attr) -> Option<u64> {
        if let What::Switch(choice) = &attr.what {
            return self.bits_of_choice(ty, attr, choice);
        }
        let through = &mut Through::default();
        Some(self.bits_of_field(ty, attr, Counted::Said, through)?.0)
    }

    /// How many bits a choice takes, as `_sizeof` says it, when that is the
    /// same whatever type is read. It is asked of the field alone: Kaitai's
    /// compiler gives no size to a type that holds a choice.
    fn bits_of_choice(&self, ty: usize, attr: &Attr, choice: &Switch<What>) -> Option<u64> {
        let mut cases = choice.cases.iter().map(|(_, case)| {
            let read = Attr {
                what: case.clone(),
                extent: attr.extent.clone().filter(|_| !as_it_stands(attr, case)),
                ..attr.clone()
            };
            let through = &mut Through::default();
            Some(self.bits_of_field(ty, &read, Counted::Said, through)?.0)
        });
        let first = cases.next()??;
        cases.all(|case| case == Some(first)).then_some(first)
    }

    /// How many bits a type takes, by the name `sizeof` gives it: a
    /// number, bits, or a type of the description.
    pub(super) fn bits_of_name(&self, from: usize, name: &str) -> Option<u64> {
        let number = |order: &str| Prim::from_name(&format!("{name}{order}"));
        if let Some(prim) = number("").or_else(|| number("le")) {
            return Some(8 * prim.size() as u64);
        }
        if let Some(width) = bits_named(name) {
            return (1..=64).contains(&width).then_some(width);
        }
        let path: Vec<String> = name.split("::").map(str::to_string).collect();
        self.bits_of_type(self.find_type(from, &path)?)
    }

    /// A size in bytes as a number of the plan, or the refusal of what has
    /// none: `construct` says how it was asked for.
    pub(super) fn sized(&mut self, scope: &Scope, bits: Option<u64>, construct: &str) -> Num {
        match bits.and_then(|bits| i64::try_from(bytes_for(bits)).ok()) {
            Some(bytes) => num(bytes),
            None => self.bad(scope, format!("expr/{construct} of what has no fixed size")),
        }
    }
}
