//! What a type is handed that is no number: a structure, a stream, an
//! array, bytes or a string.
//!
//! Kaitai's guide says that a parameter may be of a user type, `struct`
//! for any of them, or `io` for a stream (section 7.10), and that a stream
//! is had by asking a structure for its `_io` (sections 5.5 and 6.1). Its
//! test suite hands a structure on to a third type, sees a `struct` as the
//! type it is, and reads as many bytes as the stream it is handed has.
//!
//! A rule takes numbers and keeps numbers: nothing of it holds a structure.
//! So a parameter that is handed whole has a slot that holds nothing, and
//! what its type asks of it (`header.len`, `stream.size`, `blocks[0].foo`)
//! is a number that the rule takes after its parameters, as it takes what
//! it asks of the structures above it. Whoever reads the type works that
//! number out, with the argument in place of the name of the parameter:
//! handed `first`, a type that asks for `header.len` is given `first.len`.
//! The argument itself is worked out nowhere.
//!
//! All else follows from what an expression already means where the
//! argument is written:
//!
//! - a parameter handed on to another type is asked there for what that
//!   type asks, and its own type asks whoever handed it;
//! - a member that is a structure, an instance, a cast (`as<block>`), the
//!   stream of the structure (`_io.size`) are what they are of the
//!   argument;
//! - a stream that is handed is where it starts and how many bytes it
//!   has: an instance may be read in it (`io: stream`);
//! - an array is its size and those of its elements that are named by a
//!   place that is known where it is handed (`blocks[1]`, `blocks.last`,
//!   `blocks[_root.kind]`), and at any other place when the description
//!   says how many elements there are (`far_lists`) or the array is one that
//!   is read (`handed_arrays`); of a list written out, an element is the one
//!   written there;
//! - bytes and a string are where they are and how many bytes they are
//!   (`values`), what is asked of them, and which constant they are; what
//!   the argument makes is made where it is handed;
//! - seen from outside, a parameter of a structure is a value that the
//!   structure gives back, as a field of it is.
//!
//! A parameter that declares no type is bytes for Kaitai's guide, and is
//! handed numbers all the same. It is bytes or a string here when a field
//! hands it that, and a number otherwise: a field that hands it something
//! else is refused.
//!
//! What a parameter declares is not compared with what it is handed: a
//! member is asked of the structure that is handed, whatever its type.
//!
//! Where a stream stands (`pos`, `eof`) is another matter, since it changes
//! as the stream is read. A structure read in bytes of its own (`size`, a
//! terminator, `process`) leaves its stream where its sequence ends, and
//! nothing moves it after: asked of the structure once it is read, the
//! place is what its rule gives back. A structure read with no bytes of
//! its own reads from the stream of the one that holds it (guide, 8.2):
//! asked where that one is read, its place is the place there.
//!
//! Anything else is refused by name. A type asks when it is read, which is
//! after the answer is worked out for it, and a structure gives back what
//! was so when it ended: where a stream stands that goes on being read is
//! told neither to a type that is handed the stream nor to another
//! structure. An array inside an element of another, and an instance read
//! in another stream with no bytes of its own, have no stream that is known
//! here. One type of a choice that reads from the stream of its holder
//! gives back nothing that says which type was read.

use crate::expr::Expr;
use crate::model::{Attr, InstanceBody, Param, ValueType, What};
use crate::plan::Num;
use crate::plan::build::num;

use super::arrays::Array;
use super::at_last::while_read;
use super::casts::seen;
use super::compared::BEGIN;
use super::names::Found;
use super::paths::{START, WHICH, anchor, chain, members, named_in, of_io};
use super::refusals::NEVER;
use super::rules::MAX_KEPT;
use super::scope::Scope;
use super::text::read;
use super::unplaced::MOVED;
use super::values::{Sort, said};
use super::{Lowerer, PASSES, sides};

/// The stream of a structure asked for what it has no more once it is
/// read, or for what a stream does not have.
const PAST: &str = "expr/stream of a structure, other than its size";

/// The stream of a structure that is seen as one type of a choice, and
/// reads from the stream of the one that holds it.
const CHOSEN: &str = "expr/stream of one type of a choice, with no bytes of its own";

/// Where a stream stands, asked by a structure that is handed it or of a
/// structure that gives it back, while the stream may still be read.
pub(super) const MOVING: &str =
    "expr/place in a stream that is still read, asked from another structure";

/// Through how many names and places a member of a parameter is asked, at
/// most. A type that hands itself a member of its parameter (`next(p.next)`)
/// asks for one name more each time everything is written, and its rule
/// would keep a number for each: as many names as a rule keeps numbers is
/// where that stops.
pub const MAX_NAMES: usize = MAX_KEPT;

/// What stands in [`Scope::expanding`] while a type is told where a stream
/// that it is handed stands. No field has such a name.
const PLACED: &str = "where a handed stream stands";

/// Whether a parameter does not say what it is: it declares no type, or
/// any.
pub(super) fn undeclared(param: &Param) -> bool {
    matches!(param.ty, None | Some(ValueType::Any))
}

impl<'a> Lowerer<'a> {
    /// Whether a parameter of a type is handed whole, and not as a number:
    /// a structure, a stream, an array, bytes or a string.
    fn is_whole(&self, ty: usize, param: &Param) -> bool {
        match &param.ty {
            Some(
                ValueType::User(_)
                | ValueType::Struct
                | ValueType::Io
                | ValueType::Array(_)
                | ValueType::Bytes
                | ValueType::Str,
            ) => true,
            _ => matches!(self.sort_handed(ty, param), Sort::Bytes | Sort::Text),
        }
    }

    /// Whether a name is that of a parameter of a type that is handed
    /// whole.
    pub(super) fn takes_whole(&self, ty: usize, name: &str) -> bool {
        let mut params = self.nodes[ty].ty.params.iter();
        params.any(|param| param.id == name && self.is_whole(ty, param))
    }

    /// What a call hands for a parameter of a type: the number the argument
    /// is, or nothing for one that is handed whole.
    pub(super) fn argument(
        &mut self,
        scope: &mut Scope,
        (callee, param): (usize, &Param),
        arg: &Expr,
    ) -> Num {
        if !self.is_whole(callee, param) {
            return self.argued(scope, param, arg);
        }
        match param.ty {
            Some(ValueType::Io) if self.may_wander(arg) => {
                self.num(scope, &named_in(Some(arg.clone()), START));
            }
            // What the type asks of it is then that.
            _ if self.may_wander(arg) && self.bytes_or_string(scope, arg) => {
                let of = |value: Expr| named_in(Some(value), BEGIN);
                let key = of(Expr::Name(param.id.clone()));
                self.handed(scope, callee, &key, &of(arg.clone()));
            }
            _ => self.asked_whole(scope, arg),
        }
        num(0)
    }

    /// Asks for an argument that is handed whole and that depends on where
    /// the stream is: Kaitai works it out when it makes the structure,
    /// whether that uses it or not. What nothing uses is written all the
    /// same, and of a list each of its elements is.
    fn asked_whole(&mut self, scope: &mut Scope, arg: &Expr) {
        if !self.may_wander(arg) || !self.spend(&scope.at, 1) {
            return;
        }
        match (self.sort_here(scope, arg), self.listed(scope, arg)) {
            (Sort::Text | Sort::Bytes, _) => {
                self.place_of(scope, arg);
            }
            (_, Some(items)) => {
                for item in &items {
                    self.asked_whole(scope, item);
                }
            }
            (Sort::Structure(_), None) => {
                self.num(scope, &of_io(Some(arg.clone()), START));
            }
            (Sort::Many(_), None) => {
                self.num(scope, &named_in(Some(arg.clone()), "size"));
            }
            (Sort::Other, None) => {
                if !self.asks_unseen(scope, arg) {
                    self.handed_out(scope, arg);
                }
            }
        }
    }

    /// Looks what the parameters are that declare nothing: bytes or a
    /// string when a field hands them that. Any other is a number.
    pub(super) fn find_handed(&mut self) {
        let asks = |ty: usize| self.nodes[ty].ty.params.iter().any(undeclared);
        let mut calls = Vec::new();
        for (caller, node) in self.nodes.iter().enumerate() {
            for (what, _) in read(node.ty) {
                if let What::User { args, .. } = what
                    && let Some(callee) = self.structure_of(caller, what)
                    && asks(callee)
                {
                    calls.push((caller, callee, args));
                }
            }
        }
        // What one type is handed, it may hand to another. A value that
        // goes through more types than that is refused: it takes one pass
        // for each of them to be asked for.
        for _ in 0..PASSES {
            let mut found = Vec::new();
            for (caller, callee, args) in &calls {
                let params = self.nodes[*callee].ty.params.iter();
                for (place, (param, arg)) in params.zip(*args).enumerate() {
                    if undeclared(param) && !self.texts_handed.contains_key(&(*callee, place)) {
                        let sort = self.sort_in_type(*caller, arg);
                        let is = matches!(sort, Sort::Bytes | Sort::Text);
                        found.extend(is.then_some(((*callee, place), sort)));
                    }
                }
            }
            if found.is_empty() {
                break;
            }
            self.texts_handed.extend(found);
        }
    }

    /// Which constant a parameter is that is handed bytes or a string.
    pub(super) fn which_handed(&mut self, scope: &mut Scope, param: &str) -> Num {
        let param = Expr::Name(param.to_string());
        let Some(sort) = self.is_value(scope, &param) else {
            return self.unlike(scope, "a parameter");
        };
        let sort = said(&sort);
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != sort;
        match scope.among.iter().any(unlike) {
            true => self.unlike(scope, sort),
            false => self.of_parameter(scope, &Expr::Member(Box::new(param), WHICH.into())),
        }
    }

    /// A member that is asked of a parameter handed whole, in the type
    /// that has the parameter, or nothing when it is asked of anything
    /// else. Where a stream that may still be read stands is refused here
    /// while it is worked out for a type that is handed the stream.
    pub(super) fn of_whole(&mut self, scope: &mut Scope, asked: &Expr) -> Option<Num> {
        if moves(asked) && scope.expanding.iter().any(|one| one == PLACED) {
            return Some(self.bad(scope, MOVING));
        }
        if !self.takes_whole(scope.ty, anchor(asked)) {
            return None;
        }
        let moved = stands(asked).is_some_and(|stream| self.is_moved_there(scope, stream));
        Some(match moved {
            true => self.bad(scope, MOVED),
            false => self.of_parameter(scope, asked),
        })
    }

    /// A number asked of a parameter that is handed whole, in the type
    /// that has the parameter: the rule is given it. Asking is what makes
    /// callers work it out, the next time everything is written. It is
    /// asked through [`MAX_NAMES`] names at most.
    pub(super) fn of_parameter(&mut self, scope: &mut Scope, asked: &Expr) -> Num {
        if steps(asked) > MAX_NAMES {
            let construct =
                format!("expr/member of a parameter, through more than {MAX_NAMES} names");
            return self.bad(scope, construct);
        }
        self.need(scope, asked.clone())
    }

    /// What a type asks of a parameter handed whole, worked out by the
    /// field that reads the type: `need` is the value as the type writes
    /// it, and `args` what the field hands.
    pub(super) fn of_argument(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        (callee, args): (usize, &[Expr]),
        need: &Expr,
    ) -> Num {
        if self.asks_another_root(scope, callee, need) {
            return self.bad(scope, "expr/_root of another description");
        }
        let as_reader = |at: &Expr| self.as_reader((callee, args), attr.parent.as_ref(), at);
        let params = self.nodes[callee].ty.params.iter();
        let mut handed = params
            .zip(args)
            .filter(|(param, _)| param.id == anchor(need));
        let written = handed
            .next()
            .map_or_else(|| need.clone(), |(_, arg)| put(arg, need, &as_reader));
        if stands(need).is_none() {
            return self.handed(scope, callee, need, &written);
        }
        // The type asks when it is read, which is after this is worked
        // out: a stream that is read until then has moved. What was worked
        // out for another value was not looked at for that.
        let known = std::mem::take(&mut scope.handed);
        scope.expanding.push(PLACED.into());
        let value = self.handed(scope, callee, need, &written);
        scope.expanding.pop();
        scope.handed = known;
        value
    }

    /// Where the stream of a structure above stands, asked by one that reads
    /// from the same stream: where its own is. Nothing for anything else,
    /// and for a structure that has bytes of its own: they are passed over
    /// before it is read, and the stream above stands still.
    pub(super) fn where_above_stands(&mut self, scope: &mut Scope, asked: &Expr) -> Option<Num> {
        let stream = stands(asked)?;
        if !moves(asked) {
            let above = match stream {
                Expr::Member(above, name) if name == "_io" => above,
                _ => return None,
            };
            let Some(Found::Structure(ty, _)) = self.find(scope, above) else {
                return None;
            };
            return match self.is_in_stream_with(scope, ty) {
                Some(true) => {
                    Some(self.num(scope, &sides::put(asked, stream, &Expr::Name("_io".into()))))
                }
                Some(false) => None,
                None => Some(self.bad(scope, MOVING)),
            };
        }
        let names = chain(asked)?;
        let stream = names.iter().position(|name| *name == "_io")?;
        let (above, own) = names.split_at(stream);
        match self.is_in_stream_of(scope, above) {
            Some(true) => Some(self.num(scope, &members(own))),
            Some(false) => self.above_once_all_is_read(scope, asked),
            None => Some(self.bad(scope, MOVING)),
        }
    }

    /// Where the stream of a structure stands, asked where the structure
    /// is named through the field that holds it: `names` are what is asked
    /// of that structure, the last of them of a stream.
    pub(super) fn where_it_stands(
        &mut self,
        scope: &mut Scope,
        field: usize,
        names: &[&str],
    ) -> Num {
        // Once everything is read of it, or where it stands by now.
        let (at_last, whole) = match names.last().and_then(|name| while_read(name)) {
            Some(name) => (true, [&names[..names.len() - 1], &[name]].concat()),
            None => (false, names.to_vec()),
        };
        let Some(([.., "_io"], "pos" | "eof")) = whole.split_last().map(|(last, of)| (of, *last))
        else {
            return self.bad(scope, PAST);
        };
        let (through, asked) = names.split_at(names.len() - 2);
        let (apart, chosen) = match self.own_stream(scope.ty, field, through) {
            Ok(found) => found,
            Err(construct) => {
                let Some((other, there)) = self.stream_named(scope.ty, field, through) else {
                    return self.bad(scope, construct);
                };
                // Read at a place of that stream, it left it where it was.
                // It is no match where it cannot be read.
                self.given_as(scope, field, members(&[through, &["_io", "size"]].concat()));
                return self.where_it_stands(scope, other, &[&there[..], asked].concat());
            }
        };
        if chosen && !apart {
            // It is no match where another type was read. Which one was is
            // said with what the structure gives back.
            self.given_as(scope, field, members(&[through, &["_io", "size"]].concat()));
        }
        match (apart, through.iter().rposition(|name| seen(name).is_none())) {
            // What nothing says is that an instance with no position moved it.
            (true, _) if at_last && self.any_unplaced() => self.bad(scope, MOVED),
            // Its stream is where its sequence left it.
            (true, _) => self.given_as(scope, field, members(&whole)),
            // It reads from the stream of the structure that holds it.
            (false, Some(last)) => {
                let shorter = [&through[..last], asked].concat();
                self.where_it_stands(scope, field, &shorter)
            }
            // It reads from the stream of this type, which is where it is.
            (false, None) if at_last || scope.doubt.is_none() => {
                self.num(scope, &of_io(None, asked[1]))
            }
            (false, None) => self.bad(scope, MOVING),
        }
    }

    /// The stream that an instance names, which is read at a place of it
    /// with no bytes of its own: `through` leads to the instance as in
    /// [`Lowerer::own_stream`], and so does what is given to the structure
    /// that has the stream. That one has bytes of its own, or its stream is
    /// not told so, and neither is that of an instance that may be left out.
    fn stream_named<'n>(
        &self,
        owner: usize,
        field: usize,
        through: &[&'n str],
    ) -> Option<(usize, Vec<&'n str>)>
    where
        'a: 'n,
    {
        let (mut ty, mut place) = (owner, field);
        for name in through {
            (ty, place) = self.place_below(self.read_by(ty, place)?, name)?;
        }
        let this = self.nodes[ty].ty;
        let instance = this.instances.get(place.checked_sub(this.seq.len())?)?;
        let InstanceBody::Read {
            pos: Some(_),
            io,
            attr,
        } = &instance.body
        else {
            return None;
        };
        let names = chain(io.as_ref()?)?;
        let [first, rest @ .., "_io"] = &names[..] else {
            return None;
        };
        let there = match through.split_last() {
            Some((_, holder)) => (field, [holder, &[*first], rest].concat()),
            None => (self.place_below(ty, first)?.1, rest.to_vec()),
        };
        let apart = matches!(self.own_stream(owner, there.0, &there.1), Ok((true, _)));
        let one = attr.repeat.is_none() && attr.cond.is_none();
        (one && apart).then_some(there)
    }

    /// The same for one element of an array: what is asked of the structure
    /// that it is, when that one has the stream, and nothing when the
    /// stream is that of the structure that holds the array.
    pub(super) fn where_one_stands<'n>(
        &self,
        array: &Array,
        names: &[&'n str],
    ) -> Result<Option<Vec<&'n str>>, &'static str> {
        let Some(([.., "_io"], "pos" | "eof")) = names.split_last().map(|(last, of)| (of, *last))
        else {
            return Err(PAST);
        };
        let (mut through, asked) = names.split_at(names.len() - 2);
        loop {
            match self.own_stream(array.owner, array.field, through)? {
                (true, _) => return Ok(Some([through, asked].concat())),
                (false, true) => return Err(CHOSEN),
                (false, false) => {}
            }
            // It reads from the stream of the structure that holds it.
            match through.iter().rposition(|name| seen(name).is_none()) {
                Some(last) => through = &through[..last],
                None => return Ok(None),
            }
        }
    }

    /// Whether the structure that names lead to, from the one a field
    /// holds, is read in bytes of its own, and whether it is seen as one
    /// type of a choice. Why not, when that is not known: a structure seen
    /// as a type that is not read there, a name that is not found, an
    /// element of an array, or an instance read in a stream that is named.
    /// Of a field that is repeated, it is one element that is asked: the
    /// one that was just read, or one that an index chooses.
    fn own_stream(
        &self,
        owner: usize,
        field: usize,
        through: &[&str],
    ) -> Result<(bool, bool), &'static str> {
        let (mut ty, mut place, mut one) = (owner, field, true);
        let mut through = through.iter().peekable();
        loop {
            // The type that is read there, as what follows sees it.
            let cast = through.peek().and_then(|name| seen(name));
            let next = match cast {
                Some(cast) if !self.reads(ty, place, cast) => return Err(NEVER),
                Some(cast) => through.next().map(|_| cast),
                None => self.read_by(ty, place),
            };
            let Some(name) = through.next() else {
                let chosen = cast.is_some_and(|cast| self.code(ty, place, cast).is_some());
                let apart = self.reads_apart(ty, place, one).ok_or(PAST)?;
                return Ok((apart, chosen));
            };
            (ty, place) = self.place_below(next.ok_or(PAST)?, name).ok_or(PAST)?;
            one = false;
        }
    }

    /// A field or an instance of a type, by its name.
    fn place_below(&self, ty: usize, name: &str) -> Option<(usize, usize)> {
        let mut fields = self.nodes[ty].ty.seq.iter();
        let found = fields.position(|attr| attr.id.as_deref() == Some(name));
        Some((ty, found.or_else(|| self.instance_at(ty, name))?))
    }

    /// Whether what a field reads has bytes of its own: nothing for what
    /// is repeated, unless one of them is asked, or read in a stream that
    /// `io` names.
    fn reads_apart(&self, ty: usize, place: usize, one: bool) -> Option<bool> {
        let attr = self.attr_at(ty, place);
        let elsewhere = self.stream_named_by(ty, place).is_some();
        ((one || attr.repeat.is_none()) && (attr.extent.is_some() || !elsewhere))
            .then_some(attr.extent.is_some())
    }
}

/// What a type asks of a parameter, as whoever hands the parameter writes
/// it: the argument in place of the name. Of a list written out, the
/// size, the first and the last element, and the element at a place
/// written out are what is written there. `as_reader` says a place that is
/// worked out as whoever hands the parameter writes it.
fn put(arg: &Expr, need: &Expr, as_reader: &impl Fn(&Expr) -> Expr) -> Expr {
    let of = |base: &Expr| put(arg, base, as_reader);
    match need {
        Expr::Member(base, name) => match (of(base), name.as_str()) {
            (Expr::Array(items), "size") => Expr::Int(items.len() as i128),
            (Expr::Array(mut items), "first") if !items.is_empty() => items.swap_remove(0),
            (Expr::Array(mut items), "last") if !items.is_empty() => {
                items.swap_remove(items.len() - 1)
            }
            (base, _) => Expr::Member(Box::new(base), name.clone()),
        },
        Expr::Index(base, index) => match (of(base), &**index) {
            (Expr::Array(mut items), Expr::Int(at))
                if usize::try_from(*at).is_ok_and(|at| at < items.len()) =>
            {
                items.swap_remove(*at as usize)
            }
            (base, index) => Expr::Index(Box::new(base), Box::new(as_reader(index))),
        },
        Expr::Call(base, name, args) => Expr::Call(Box::new(of(base)), name.clone(), args.clone()),
        _ => arg.clone(),
    }
}

/// Through how many names and places an expression asks.
fn steps(expr: &Expr) -> usize {
    let (mut count, mut expr) = (0, expr);
    while let Expr::Member(base, _) | Expr::Index(base, _) | Expr::Call(base, _, _) = expr {
        (count, expr) = (count + 1, base);
    }
    count
}

/// What an expression asks `pos` or `eof` of, when it asks that of
/// anything, whatever it then asks of the answer (`stream.eof.to_i`): a
/// stream, unless a field has such a name.
fn stands(expr: &Expr) -> Option<&Expr> {
    match expr {
        Expr::Member(of, name) if matches!(name.as_str(), "pos" | "eof") => Some(of),
        Expr::Member(of, _) => stands(of),
        _ => None,
    }
}

/// Whether an expression asks where a stream stands that the structure
/// which asks, or one above it, may still read: its own, or that of a
/// structure above.
fn moves(asked: &Expr) -> bool {
    let above = |name: &&str| matches!(*name, "_parent" | "_root");
    let names = stands(asked).and_then(chain);
    let stream = names.as_deref().and_then(<[&str]>::split_last);
    stream.is_some_and(|(last, of)| *last == "_io" && of.iter().all(above))
}
