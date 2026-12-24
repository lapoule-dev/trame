//! Types that the description names and does not define
//! (`ks-opaque-types`).
//!
//! Kaitai leaves such a type to a class that is written by hand, or made
//! from another description: it is made on the stream, where the type
//! stands. Here it is a function that whoever runs the plan gives, by the
//! name of the type as it is written ([`crate::plan::Reader`]): the plan
//! asks it to read ([`crate::plan::Decoder::Type`]), and goes on after the
//! bytes that it read. It is looked for last: a type that the description
//! defines or imports is the one meant.
//!
//! It stands wherever a type of the description does: with a size, a
//! terminator or a `process`, repeated, chosen among others, at a position,
//! with arguments. Nothing says what it takes, so its arguments are handed
//! as they are written, by the rules of the module `functions`; as in
//! Kaitai it is handed neither the structure that reads it nor the first.
//!
//! Nothing says what it holds either. An expression of the plan may ask for
//! a member of it, and for one of that and so on, as if it were known: the
//! function says when it reads. It has to be a whole number that 64 bits
//! with a sign hold, a boolean, or a number that is told of a list, of bytes
//! or of text, as how long it is ([`crate::found::Item::number`]): the rest
//! a plan does not keep. What is asked for and is not such a number is a
//! value that is not there, as an element past the end of an array is: there
//! is no match where Kaitai would look for it, and nothing is said where it
//! would not. A boolean that is handed on to a function is a number there,
//! 0 or 1: nothing says before the file is read that it is one. What is
//! asked for otherwise than by a name (an element by its number, its stream,
//! the structure above it, text to compare) is refused.
//!
//! What it holds is a value of the data ([`crate::found`]), in a field
//! ([`Reading::Opaque`]) that covers the bytes that it read. One field is
//! inside it, whose bytes say what the value is ([`Reading::Found`]).

use crate::expr::Expr;
use crate::model::Attr;
use crate::plan::build::{field, set, skip, slot, typed};
use crate::plan::{Given, MAX_ARGS, Num, Op};

use super::lists_handed::TREE;
use super::paths::{THERE, chain, there};
use super::scope::Scope;
use super::{Asked, Lowerer, Reading};

impl Lowerer<'_> {
    /// Whether a type is one that nothing defines.
    pub(super) fn is_opaque(&self, ty: usize) -> bool {
        // They stand one after the other, in the order of the names.
        let first = self.opaque.values().next();
        first.is_some_and(|&first| (first..first + self.opaque.len()).contains(&ty))
    }

    /// What the field of a type is.
    pub(super) fn holds(&self, ty: Option<usize>) -> Reading {
        match ty.is_some_and(|ty| self.is_opaque(ty)) {
            true => Reading::Opaque,
            false => Reading::Structure,
        }
    }

    /// Whether this is a member of a type that nothing defines: it may not
    /// be there, whatever it is.
    pub(super) fn may_not_have(&self, (callee, member): &Asked) -> bool {
        let place = matches!(member, Expr::Name(name) if name == TREE);
        self.is_opaque(*callee) && of_there(member).is_none() && !place
    }

    /// A type that nothing defines, in the field `id`.
    pub(super) fn outside_type(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        id: u32,
        callee: usize,
        args: &[Expr],
    ) -> Vec<Op> {
        if args.len() > MAX_ARGS {
            return vec![self.no(scope, "type/more arguments than a plan hands")];
        }
        // Its arguments are worked out once the bytes that it is shown are
        // read, as those of a type of the description are.
        let (early, needed) = (std::mem::take(&mut scope.early), scope.needed.take());
        let handed: Vec<Option<Given>> = args
            .iter()
            .map(|arg| self.function_arg(scope, arg, "type"))
            .collect();
        let mut before = Vec::new();
        scope.flush(&mut before);
        let first = std::mem::replace(&mut scope.early, early);
        scope.needed = needed;
        let mut given: Vec<Given> = handed.into_iter().flatten().collect();
        if attr.extent.is_some() {
            let given = given.iter_mut().flat_map(Given::nums_mut).collect();
            before = self.once_passed(scope, attr, (first, before), given);
        } else {
            scope.first(first);
        }
        // An argument may have asked the one before for more.
        let into = self.kept_here(scope, callee);
        let gives = self.gives.get(&callee).map_or(&[][..], Vec::as_slice);
        let kept = |give: &Expr| {
            let place = gives.iter().position(|one| one == give)?;
            into[place]
        };
        // Where its data is: the field that holds it is the last one that is
        // recorded before it is read.
        let place = kept(&Expr::Name(TREE.into()));
        let refused = |give: &&Expr| {
            let asked = (callee, (*give).clone());
            kept(give).and_then(|_| self.asks_outside(&asked))
        };
        if let Some(construct) = gives.iter().find_map(|give| refused(&give)) {
            return vec![self.no(scope, construct)];
        }
        // Whether it is there is asked with it, or will be the next time
        // everything is written.
        let both = |give: &Expr| Some((names(give)?, [kept(&there(give.clone()))?, kept(give)?]));
        let asked: Vec<_> = gives.iter().filter_map(both).collect();
        let found = self.field(scope, attr, Reading::Found);
        let name = self.nodes[callee].path.clone();
        let mut read = typed(&name, given, asked, field(found, skip(Num::Left)));
        if let Some(place) = place {
            // Nothing says so of one that is not read.
            let here = scope.borrow();
            read = Op::Seq(vec![
                set(here, Num::Found + 1),
                read,
                set(place, slot(here)),
            ]);
        }
        self.fitted(scope, attr, id, before, read)
    }

    /// Refuses what a plan cannot ask of a type that nothing defines.
    pub(super) fn asks_outside(&self, asked: &Asked) -> Option<&'static str> {
        let (callee, value) = asked;
        let value = of_there(value).unwrap_or(value);
        let place = matches!(value, Expr::Name(name) if name == TREE);
        let by_names = !self.is_opaque(*callee) || names(value).is_some() || place;
        (!by_names).then_some("expr/more than members of a type that is not defined")
    }
}

/// What it is asked whether it is there, when that is what is asked.
fn of_there(value: &Expr) -> Option<&Expr> {
    match value {
        Expr::Member(of, name) if name == THERE => Some(of),
        _ => None,
    }
}

/// The names that lead to a value from a structure, when that is all that
/// it is: a name that starts with `_` is one of the language.
fn names(value: &Expr) -> Option<Vec<String>> {
    let names = chain(value)?;
    let of_a_member = |name: &&str| !name.starts_with('_') && !name.contains(' ');
    let all = names.iter().all(of_a_member);
    all.then(|| names.into_iter().map(str::to_string).collect())
}

/// Whether an operation reads a type that nothing defines: it need not take
/// all the bytes that it is shown.
pub(super) fn reads_outside(read: &Op) -> bool {
    matches!(
        read,
        Op::Decode {
            decoder: crate::plan::Decoder::Type { .. },
            ..
        }
    )
}
