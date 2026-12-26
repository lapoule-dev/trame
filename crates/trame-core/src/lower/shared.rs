//! Computed instances that what a structure reads may be the first to ask
//! for.
//!
//! ```text
//! seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: j == 1}]
//! instances: {j: {value: x.size}}
//! types:
//!   p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: a > 9 and _parent.j == 1}]}
//! ```
//!
//! Kaitai works `j` out for the first element that asks for it, and keeps
//! it. Which one that is, the file says: the rule of an element does not
//! know whether one before it asked, and the rule that reads the array does
//! not know whether an element did, nor where the stream stood then.
//!
//! So they hand it to each other. The type of the elements has the instance
//! as one of its own, that is worked out where it is first asked for
//! (`reached`), as any other that depends on where the stream is: a slot
//! says whether it was, and another holds it. Its rule is handed both before
//! it reads anything, and gives both back; the rule that calls it does the
//! same with its own.
//!
//! A value of an element at a written place is shared in the same way:
//! `_parent.x[0].m`, where `m` is `_parent.x.size` or `_io.pos`, is what it
//! was when the first of them asked. The type that has the array is given an
//! instance for it.
//!
//! That is done of a value that nothing else asks for in another way: all
//! that names it is in the sequence of the type that is read, at a place
//! that is reached wherever the field is read, or in the type that reads it.
//! It has no `if`, and it is a whole number. The type is read by the
//! sequence of the other alone, and not as one of several.

use std::collections::BTreeSet;

use crate::expr::{BinOp, Expr};
use crate::model::check;
use crate::model::{Attr, Instance, InstanceBody, Type, What};
use crate::plan::build::{set, slot};
use crate::plan::{Num, Op};

use super::awaited::where_it_is;
use super::floats::Nature;
use super::reached::known_as;
use super::scope::{It, Scope};
use super::simpler::to_copy;
use super::text::read;
use super::unplaced::{Said, said};
use super::values::Sort;
use super::{Lowerer, Rewritten, Source};

/// How the name ends of an instance of a type that is one of the structure
/// that reads it. No description can write it, nor the next two.
const SHARED: &str = " of what reads it";

/// How the name ends of the number that a rule keeps of one.
const NUMBER: &str = ", as it is kept";

/// How the name ends of what says whether there is one.
const KNOWN: &str = ", once it is known";

/// The most values of a library that are looked at: for each, everything
/// that the library says is gone through.
pub const MAX_SHARED: usize = 16;

/// A value that a type and one that it reads both ask for.
struct Shared {
    /// The type that has it, and the one that it reads.
    holder: usize,
    reader: usize,
    named: Named,
    /// What it is, as each of the two writes it.
    values: [Expr; 2],
}

/// How a value is named where the first of the two types writes it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Named {
    /// An instance of its own.
    Own(String),
    /// An instance of the element of an array at a written place.
    Of(String, i128, String),
}

impl Named {
    /// The name of the member that is asked for.
    fn member(&self) -> &str {
        match self {
            Named::Own(name) | Named::Of(_, _, name) => name,
        }
    }

    /// The name of the instance that the first of the two types has for it.
    fn id(&self) -> String {
        match self {
            Named::Own(name) => name.clone(),
            Named::Of(array, at, name) => format!("{array}[{at}].{name}"),
        }
    }
}

/// The library with each such value written as an instance of both types.
/// Nothing when there is none.
pub(super) fn written_out(source: Source) -> Option<Rewritten> {
    if source.again.is_some() {
        return None;
    }
    to_copy(source)?;
    let mut known = Lowerer::new(source);
    let all = |reader| {
        known
            .asked_of_the_holder(reader)
            .into_iter()
            .map(move |named| (reader, named))
    };
    let asked: Vec<_> = (0..known.nodes.len()).flat_map(all).collect();
    if asked.len() > MAX_SHARED {
        return None;
    }
    let shared = asked
        .into_iter()
        .filter_map(|(reader, named)| known.shared(reader, named));
    let found: Vec<Shared> = shared.collect();
    if found.is_empty() {
        return None;
    }
    let mut written = Rewritten::of(source);
    written.each_type(&mut |ty, one| {
        for shared in &found {
            let id = shared.named.id();
            let (from, id, value) = match ty {
                Some(ty) if ty == shared.reader => (
                    known.above_names(ty),
                    format!("{id}{SHARED}"),
                    &shared.values[1],
                ),
                Some(ty) if ty == shared.holder => (known.itself(ty), id, &shared.values[0]),
                _ => continue,
            };
            super::given::each(one, &mut |expr| {
                expr.put(&|part| {
                    (from.names(part).as_ref() == Some(&shared.named))
                        .then(|| Expr::Name(id.clone()))
                });
            });
            if one.instances.iter().all(|one| one.id != id) {
                one.instances.push(Instance {
                    id,
                    body: InstanceBody::Value {
                        value: value.clone(),
                        enum_name: None,
                        cond: None,
                        evidence: None,
                    },
                });
            }
        }
    });
    Some(written)
}

/// How a type names the members of one: its own, or those of the structure
/// that reads it.
#[derive(Clone, Copy)]
struct From {
    /// Whether they are its own.
    own: bool,
    /// Whether `_root` is the structure that they are of.
    root: bool,
}

impl From {
    /// The name of a member.
    fn member(self, expr: &Expr) -> Option<&str> {
        match expr {
            Expr::Name(name) if self.own => Some(name),
            Expr::Member(of, name) => match &**of {
                Expr::Name(of) if of == "_root" && self.root => Some(name),
                Expr::Name(of) if of == "_parent" && !self.own => Some(name),
                _ => None,
            },
            _ => None,
        }
    }

    /// The value that an expression is, when it may be one that is shared.
    fn names(self, expr: &Expr) -> Option<Named> {
        let of = |array: &Expr, at, name: &String| {
            let array = self.member(array)?.to_string();
            Some(Named::Of(array, at, name.clone()))
        };
        if let Some(name) = self.member(expr) {
            return Some(Named::Own(name.to_string()));
        }
        let Expr::Member(one, name) = expr else {
            return None;
        };
        match &**one {
            Expr::Index(array, at) => match **at {
                Expr::Int(at @ 0..) => of(array, at, name),
                _ => None,
            },
            Expr::Member(array, first) if first == "first" => of(array, 0, name),
            _ => None,
        }
    }
}

impl<'a> Lowerer<'a> {
    fn above_names(&self, ty: usize) -> From {
        From {
            own: false,
            root: self.above[ty] == Some(self.top(ty)),
        }
    }

    fn itself(&self, ty: usize) -> From {
        From {
            own: true,
            root: self.nodes[ty].parent.is_none(),
        }
    }

    /// What the sequence of a type asks of the structure that reads it, and
    /// may be shared, by how it is named there.
    fn asked_of_the_holder(&self, reader: usize) -> BTreeSet<Named> {
        let mut found = BTreeSet::new();
        let Some(holder) = self.above[reader].filter(|holder| *holder != reader) else {
            return found;
        };
        let from = self.above_names(reader);
        for expr in sure_keys(self.nodes[reader].ty) {
            let mut left = vec![expr];
            while let Some(expr) = left.pop() {
                let named = from.names(expr);
                found.extend(
                    named.filter(|named| self.value_shared(holder, reader, named).is_some()),
                );
                left.extend(expr.parts());
            }
        }
        found
    }

    /// What such a value is, where it is a computed instance without an `if`.
    fn value_shared(&self, holder: usize, reader: usize, named: &Named) -> Option<&'a Expr> {
        let (ty, id) = match named {
            Named::Own(id) => (holder, id),
            Named::Of(array, _, id) => {
                let mut seq = self.nodes[holder].ty.seq.iter();
                let attr = seq.find(|attr| attr.id.as_ref() == Some(array))?;
                let read = self.type_of(holder, &attr.what) == Some(reader);
                attr.repeat.as_ref().filter(|_| read)?;
                (reader, id)
            }
        };
        let one = self.nodes[ty]
            .ty
            .instances
            .iter()
            .find(|one| one.id == *id)?;
        match &one.body {
            InstanceBody::Value {
                value,
                cond: None,
                enum_name: None,
                ..
            } => Some(value),
            _ => None,
        }
    }

    /// The value, when nothing asks for it in another way.
    fn shared(&mut self, reader: usize, named: Named) -> Option<Shared> {
        let holder = self.above[reader].filter(|holder| self.top(*holder) == self.top(reader))?;
        let same_stream = self.is_read_by(holder, reader)?;
        let value = self.value_shared(holder, reader, &named)?;
        if !self.is_all_that_asks(holder, reader, &named) {
            return None;
        }
        let ty = match named {
            Named::Own(_) => holder,
            Named::Of(..) => reader,
        };
        if !matches!(self.nature_in(ty, value), Nature::Integer(span) if span.signed()) {
            return None;
        }
        let of = |way| {
            let told = Told {
                way,
                same_stream,
                fields: &self.nodes[reader].ty.seq,
            };
            told.of(value)
        };
        let values = match &named {
            Named::Own(_) => [value.clone(), of(Way::Down)?],
            Named::Of(array, at, _) => {
                // There has to be such an element.
                let there = |array: &Expr| {
                    let size = Expr::Member(Box::new(array.clone()), "size".into());
                    Expr::Binary(BinOp::Gt, Box::new(size), Box::new(Expr::Int(*at)))
                };
                let (own, above) = (Expr::Name(array.clone()), member("_parent", array));
                [
                    where_it_is(of(Way::Up(&own, *at))?, &there(&own)),
                    where_it_is(of(Way::Beside(&above, *at))?, &there(&above)),
                ]
            }
        };
        Some(Shared {
            holder,
            reader,
            named,
            values,
        })
    }

    /// Whether the sequence of a type is all that reads another, straight:
    /// then whether that is always in the same stream.
    fn is_read_by(&self, holder: usize, reader: usize) -> Option<bool> {
        let of = |ty: usize, what: &What| self.type_of(ty, what) == Some(reader);
        let all = self.nodes.iter().enumerate();
        let all = all.map(|(ty, node)| {
            read(node.ty)
                .iter()
                .filter(|(what, _)| of(ty, what))
                .count()
        });
        let seq = self.nodes[holder].ty.seq.iter();
        let straight =
            |attr: &&Attr| matches!(attr.what, What::User { .. }) && of(holder, &attr.what);
        let fields: Vec<&Attr> = seq.filter(straight).collect();
        let whole = |attr: &&Attr| attr.extent.is_none() && attr.process.is_none();
        (all.sum::<usize>() == fields.len()).then(|| fields.iter().all(whole))
    }

    /// Whether nothing asks for a value but the sequence of the type that is
    /// read, where that is reached wherever a field is read, and the type
    /// that reads it.
    fn is_all_that_asks(&self, holder: usize, reader: usize, named: &Named) -> bool {
        let owner = match named {
            Named::Own(_) => holder,
            Named::Of(..) => reader,
        };
        let another =
            |ty, of: &Expr| matches!(self.sort_in_type(ty, of), Sort::Structure(of) if of != owner);
        let is = |ty, expr: &Expr| match expr {
            Expr::Member(of, name) => name == named.member() && !another(ty, of),
            _ => false,
        };
        let own = |expr: &Expr| matches!(expr, Expr::Name(name) if name == named.member());
        let mut asked = 0;
        for (ty, node) in self.nodes.iter().enumerate() {
            let Some(exprs) = check::expressions(node.ty) else {
                return false;
            };
            for part in exprs.into_iter().flat_map(parts) {
                asked += usize::from(is(ty, part));
                let known = ty == holder && self.itself(ty).names(part).as_ref() == Some(named);
                asked -= usize::from(is(ty, part) && known);
                // By the element itself, whichever it is.
                if ty == reader && matches!(named, Named::Of(..)) && own(part) {
                    return false;
                }
            }
        }
        let from = self.above_names(reader);
        let known = sure_keys(self.nodes[reader].ty).into_iter().flat_map(parts);
        let known =
            known.filter(|part| is(reader, part) && from.names(part).as_ref() == Some(named));
        asked == known.count()
    }

    /// The names of the instances of a type that are also of the structure
    /// that reads it, there.
    fn has_shared(&self, ty: usize) -> Vec<&'a str> {
        let instances = self.nodes[ty].ty.instances.iter();
        instances
            .filter_map(|one| one.id.strip_suffix(SHARED))
            .collect()
    }

    /// The slot that such a name is, of a value that is shared.
    pub(super) fn shared_slot(&self, scope: &mut Scope, name: &str) -> Option<Num> {
        let known = name.strip_suffix(KNOWN).map(known_as);
        let id = known.or_else(|| name.strip_suffix(NUMBER).map(str::to_string))?;
        Some(slot(scope.hold(Some(&id))))
    }

    /// What the structure that reads this one knows of what they share, kept
    /// before anything is read.
    pub(super) fn shared_before(&mut self, scope: &mut Scope) -> Vec<Op> {
        let shares = self.has_shared(scope.ty);
        let from = |id: &str| (format!("{id}{SHARED}"), "_parent", id.to_string());
        self.handed_over(scope, shares.into_iter().map(from).collect())
    }

    /// What a structure that was just read knows of what is shared with it.
    pub(super) fn shared_after(&mut self, scope: &mut Scope, attr: &Attr) -> Vec<Op> {
        let read = self.type_of(scope.ty, &attr.what);
        let shares = read.map_or(Vec::new(), |ty| self.has_shared(ty));
        let from = |id: &str| (id.to_string(), "_", format!("{id}{SHARED}"));
        let it = std::mem::replace(&mut scope.it, It::Other("a structure"));
        let ops = self.handed_over(scope, shares.into_iter().map(from).collect());
        scope.it = it;
        ops
    }

    /// Keeps, for each of these instances, what the other type has of it.
    fn handed_over(&mut self, scope: &mut Scope, all: Vec<(String, &str, String)>) -> Vec<Op> {
        let mut ops = Vec::new();
        for (id, other, there) in all {
            let number = self.num(scope, &member(other, &format!("{there}{NUMBER}")));
            let known = self.num(scope, &member(other, &format!("{there}{KNOWN}")));
            scope.flush(&mut ops);
            ops.push(set(scope.hold(Some(&id)), number));
            ops.push(set(scope.hold(Some(&known_as(&id))), known));
        }
        ops
    }
}

/// Where a value is written from where it was.
#[derive(Clone, Copy)]
enum Way<'e> {
    /// From a structure to one that it reads.
    Down,
    /// From the element of an array to the structure that has it, and to
    /// another element: how each names the array, and which one it is.
    Up(&'e Expr, i128),
    Beside(&'e Expr, i128),
}

/// A value as another structure writes it.
struct Told<'e> {
    way: Way<'e>,
    /// Whether what is read reads the same stream.
    same_stream: bool,
    /// The fields of what is read.
    fields: &'e [Attr],
}

impl Told<'_> {
    fn of(&self, expr: &Expr) -> Option<Expr> {
        let field = |array: &Expr, at: i128, name: &str| {
            let is = |attr: &&Attr| attr.id.as_deref() == Some(name) && attr.cond.is_none();
            self.fields.iter().find(is)?;
            let one = Expr::Index(Box::new(array.clone()), Box::new(Expr::Int(at)));
            Some(Expr::Member(Box::new(one), name.into()))
        };
        match (expr, self.way) {
            (Expr::Int(_) | Expr::Bool(_), _) => Some(expr.clone()),
            (Expr::Name(name), way) => match (name.as_str(), way) {
                ("_root", _) => Some(expr.clone()),
                ("_io", _) => self.same_stream.then(|| expr.clone()),
                ("_parent", Way::Down) => Some(member("_parent", "_parent")),
                ("_parent", Way::Beside(..)) => Some(expr.clone()),
                (name, _) if name.starts_with('_') => None,
                (name, Way::Down) => Some(member("_parent", name)),
                (name, Way::Up(array, at) | Way::Beside(array, at)) => field(array, at, name),
            },
            (Expr::Member(of, name), Way::Up(..)) if **of == Expr::Name("_parent".into()) => {
                Some(Expr::Name(name.clone()))
            }
            (
                Expr::Unary(..)
                | Expr::Binary(..)
                | Expr::Ternary(..)
                | Expr::Member(..)
                | Expr::Index(..)
                | Expr::Call(..),
                _,
            ) => {
                let mut told = expr.clone();
                for (part, of) in told.parts_mut().into_iter().zip(expr.parts()) {
                    *part = self.of(of)?;
                }
                Some(told)
            }
            _ => None,
        }
    }
}

fn member(of: &str, name: &str) -> Expr {
    Expr::Member(Box::new(Expr::Name(of.into())), name.into())
}

/// The keys of the sequence of a type that are worked out wherever the field
/// is read, and where they are reached.
fn sure_keys(ty: &Type) -> Vec<&Expr> {
    let sure = |when| !matches!(when, Said::Args | Said::Later);
    let all = ty.seq.iter().flat_map(said);
    all.filter(|&(when, _)| sure(when))
        .map(|(_, expr)| expr)
        .collect()
}

/// An expression and all that it is made of.
pub(super) fn parts(expr: &Expr) -> Vec<&Expr> {
    let mut found = vec![expr];
    let mut next = 0;
    while let Some(expr) = found.get(next) {
        next += 1;
        found.extend(expr.parts());
    }
    found
}
