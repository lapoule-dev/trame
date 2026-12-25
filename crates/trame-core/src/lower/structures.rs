//! Structures: the rule that a field calls, the values it is handed from
//! above, and those it gives back.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::{Attr, Extent, InstanceBody, Size, What};
use crate::plan::build::{also, call_into, num, set, skip, slot};
use crate::plan::{Num, Op};

use super::any::no_copy;
use super::at_last::{is_own_at_last, none_handed};
use super::bytes::up_to;
use super::casts::seen;
use super::fields::sort;
use super::instances::{INSIDE, moved, moves};
use super::later::FOR_VALUES;
use super::lists_handed::TREE;
use super::numbers::reads_here;
use super::paths::{START, THERE, anchor, members, of_io, past_its_stream, strip, there};
use super::process::decodes;
use super::refusals::NEVER;
use super::scope::{Handed, It, Scope};
use super::values::Sort;
use super::wandering::ELSEWHERE;
use super::{Asked, Key, Lowerer, ReadAgain};

/// Kaitai works an instance out when it is first asked for: here that may
/// be before the bytes of a type are read, or after, or not at all.
const FIRST_ASKED: &str =
    "type/arguments that ask first for an instance that depends on where the stream is";

impl Lowerer<'_> {
    /// A type of the description: a call to its rule, with its arguments
    /// and then the values it needs from outside.
    pub(super) fn user(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        id: u32,
        path: &[String],
        args: &[Expr],
    ) -> Vec<Op> {
        let Some(callee) = self.find_type(scope.ty, path) else {
            let construct = path.last().and_then(|name| no_copy(name));
            let construct = construct.unwrap_or_else(|| "type/not found".into());
            return vec![self.no(scope, construct)];
        };
        self.called(scope, attr, id, callee, args)
    }

    /// A type that is found: a call to its rule, with its arguments and
    /// then the values it needs from outside.
    pub(super) fn called(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        id: u32,
        callee: usize,
        args: &[Expr],
    ) -> Vec<Op> {
        if self.is_opaque(callee) {
            return self.outside_type(scope, attr, id, callee, args);
        }
        if args.len() != self.nodes[callee].ty.params.len() {
            let construct = "type/arguments that do not match its parameters";
            return vec![self.no(scope, construct)];
        }
        // The call runs in the view of the field when the field has one: the
        // structure starts at a whole byte there, and nothing goes on after
        // it.
        if attr.extent.is_some() || decodes(attr) {
            let key = self.key(callee, scope.order, None);
            return self.around_a_call(scope, attr, (key, args), |own, scope, before, call| {
                let mut ops = own.fitted(scope, attr, id, before, call);
                ops.extend(own.told_by(scope, callee));
                ops
            });
        }
        let calling = std::mem::replace(&mut scope.calling, true);
        let mut each = Vec::new();
        for way in self.ways_in(scope, callee) {
            let key = self.key(callee, scope.order, way.entered);
            let write = |own: &mut Self, scope: &mut Scope, mut ops: Vec<Op>, call| {
                ops.extend(own.crossed_by(scope, callee, (id, call), way));
                ops.extend(own.told_by(scope, callee));
                ops
            };
            let ops = self.around_a_call(scope, attr, (key, args), write);
            each.push((way.count, ops));
        }
        scope.calling = calling;
        scope.by_count(each)
    }

    /// A call to a rule of a type, as `write` writes it with what comes
    /// before it. The numbers that it is handed are only for this call: what
    /// is written next may use their slots.
    fn around_a_call(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        (key, args): (Key, &[Expr]),
        write: impl FnOnce(&mut Self, &mut Scope, Vec<Op>, Op) -> Vec<Op>,
    ) -> Vec<Op> {
        // Another type of a choice may be handed the same values: each
        // works them out.
        let handed = std::mem::take(&mut scope.handed);
        let since = scope.busy.len();
        let (before, call) = self.call(scope, attr, key, args);
        let ops = write(self, scope, before, call);
        let sure = std::mem::replace(&mut scope.handed, handed);
        scope.give_back(since, &[]);
        scope.give_back_these(sure.into_iter().map(|one| one.sure));
        ops
    }

    /// A call to a rule of a type, and what comes before it.
    fn call(&mut self, scope: &mut Scope, attr: &Attr, key: Key, args: &[Expr]) -> (Vec<Op>, Op) {
        let callee = key.0;
        let rule = self.rule(key);
        let narrowed = attr.extent.is_some();
        let abroad = self.nodes[callee].file != self.nodes[scope.ty].file;
        if let (Some((_, home)), Some(again)) = (&scope.home, &scope.again) {
            self.again.insert(ReadAgain {
                reader: self.index[&scope.key],
                element: rule,
                array: (again.owner, again.field),
                at: home.at.clone(),
            });
        }
        let (mut before, mut given) = (Vec::new(), Vec::new());
        let mut counted = Vec::new();
        if narrowed {
            self.count_first(scope, attr);
            scope.flush(&mut counted);
        }
        let (early, needed) = (std::mem::take(&mut scope.early), scope.needed.take());
        for (arg, param) in args.iter().zip(&self.nodes[callee].ty.params) {
            let around = self.hands(scope, None, (narrowed, true));
            let value = self.argument(scope, (callee, param), arg);
            self.has_handed(scope, around);
            scope.flush(&mut before);
            given.push(value);
        }
        // What is handed and what is kept depends on what is asked of an
        // element that is read again.
        if let (Some(_), Some(again)) = (&scope.home, &mut scope.again) {
            again.called.push(callee);
        }
        // Which of them is where the stream of the callee starts.
        let mut start = None;
        scope.expanding.push(INSIDE.into());
        let needs = self.needs.get(&key).cloned().unwrap_or_default();
        for (place, need) in needs.into_iter().enumerate() {
            scope.among = self.among_of(callee, &need);
            let before_it = self.handing(scope, callee, &need);
            // What a string or bytes that are an argument are asked is
            // worked out as any argument is.
            let of = self.may_wander(&need).then_some((key, place));
            let now = self.uses_now(callee, &need);
            let around = self.hands(scope, of, (narrowed, now));
            let of_io = anchor(&need) == "_io";
            let at_last = is_own_at_last(&need);
            let asked = match of_io {
                true => self.asked_there(scope, callee, &need),
                false => None,
            };
            if narrowed && of_io && !at_last && asked.is_none() {
                start = Some(given.len());
            }
            let (written, slots) = (before.len(), scope.borrowed());
            let idle = self.idle(scope, callee, &need);
            let outer = std::mem::replace(&mut scope.alone, idle);
            let value = match anchor(&need) {
                FOR_VALUES => self.for_values(scope),
                _ if let Some(told) = self.tells(scope, &need) => told,
                _ if let Some(asked) = asked => asked,
                _ if at_last && narrowed => none_handed(&need),
                // What an element uses in no value it gives back, it has
                // no use for when it is read again.
                _ if scope.home.is_some() && !self.uses_again(scope, callee, &need) => num(0),
                // Nor what it uses only there, when it is read for good.
                _ if scope.home.is_none() && !self.uses_for_good(callee, &need) => num(0),
                _ if at_last => {
                    let there = self.at_last_there(scope, &need);
                    self.handed(scope, callee, &need, &there)
                }
                // Where the stream of the callee starts: here, or where
                // this one does.
                "_io" if narrowed => Num::Pos,
                "_io" => match &scope.stream {
                    Some(start) => start.clone(),
                    None => self.start(scope),
                },
                "_parent" => self.of_parent(scope, attr, callee, &need),
                name if self.takes_whole(callee, name) => {
                    self.of_argument(scope, attr, (callee, args), &need)
                }
                _ if abroad => self.bad(scope, "expr/_root of another description"),
                _ => self.handed(scope, callee, &need, &need),
            };
            self.has_handed(scope, around);
            self.handed_on(before_it);
            scope.flush(&mut before);
            if let Some(alone) = std::mem::replace(&mut scope.alone, outer) {
                scope.unless(alone, slots, &mut before, written);
            }
            scope.among.clear();
            given.push(value);
        }
        scope.expanding.pop();
        let first = std::mem::replace(&mut scope.early, early);
        scope.needed = needed;
        scope.has_gone_elsewhere();
        if narrowed {
            let given = given.iter_mut().enumerate();
            let given = given.filter(|(at, _)| Some(*at) != start);
            let given = given.map(|(_, value)| value).collect();
            counted.extend(self.once_passed(scope, attr, (first, before), given));
            before = counted;
        } else {
            scope.first(first);
        }
        let into = self.kept_here(scope, callee);
        (before, call_into(rule, given, into))
    }

    /// Where what a type gives back is kept, for each of what it gives: what
    /// this field is asked for of it.
    pub(super) fn kept_here(&self, scope: &mut Scope, callee: usize) -> Vec<Option<usize>> {
        let asked = self.asked.get(&(scope.ty, scope.place()));
        let wanted = |give: &Asked| asked.is_some_and(|asked| asked.contains(give));
        let gives = self.gives.get(&callee).map_or(&[][..], Vec::as_slice);
        gives
            .iter()
            .map(|give| (callee, give.clone()))
            .map(|give| match &scope.again {
                Some(again) if scope.home.is_some() => again.member(&give),
                _ => wanted(&give).then(|| scope.member(scope.place(), &give)),
            })
            .collect()
    }

    /// What works out what a type is handed that is read in bytes found
    /// first, by their count or by their terminator. Kaitai has read them by
    /// then, so what depends on where the stream is (`_io.pos`) is worked
    /// out past them, and past the terminator that ends them when it is
    /// consumed. `first` is what these numbers need read before the field,
    /// and `before` what comes before the numbers; each number is one for
    /// the view of those bytes in the end.
    pub(super) fn once_passed(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        (first, mut before): (Vec<Op>, Vec<Op>),
        given: Vec<&mut Num>,
    ) -> Vec<Op> {
        let kept = first.iter().any(moved);
        if !(kept || before.iter().any(moved) || given.iter().any(|value| moves(value))) {
            scope.first(first);
            for value in given {
                let here = std::mem::replace(value, num(0));
                *value = scope.hoisted(here, true, &mut before);
            }
            return before;
        }
        let mut ops = Vec::new();
        let passes = match &attr.extent {
            Some(Extent::Sized { size, .. }) => {
                let len = self.size(scope, size);
                scope.flush(&mut ops);
                skip(len)
            }
            Some(Extent::Terminated(ender)) => up_to(*ender, 1).passes(),
            None => unreachable!("only bytes that are found first are passed"),
        };
        let mut late = vec![passes];
        match kept {
            // An instance that is asked for here first, and once.
            true => {
                let choice = matches!(attr.what, What::Switch(_));
                if attr.cond.is_some() || attr.repeat.is_some() || choice {
                    self.refuse(scope, FIRST_ASKED);
                }
                late.extend(first);
            }
            false => scope.first(first),
        }
        late.extend(before);
        for value in given {
            if reads_here(value) {
                let kept = scope.borrow();
                late.push(set(kept, std::mem::replace(value, slot(kept))));
            }
        }
        ops.push(also(Op::Seq(late)));
        ops
    }

    /// Works out how many bytes a type is read in before what it is handed,
    /// as Kaitai does, where that asks for instances that depend on where the
    /// stream is: these are known from there on.
    fn count_first(&mut self, scope: &mut Scope, attr: &Attr) {
        let Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) = &attr.extent
        else {
            return;
        };
        let mut steps = 0;
        let (asked, _) = self.reached_by(scope.ty, size, (0, &BTreeSet::new()), &mut steps);
        self.spend(&scope.at, steps);
        let instances = &self.nodes[scope.ty].ty.instances;
        // A string or a list that is worked out is once, whoever asks first.
        let once = |index: usize| {
            let one = &instances[index];
            matches!(one.body, InstanceBody::Value { .. })
                && self.sort_in_type(scope.ty, &Expr::Name(one.id.clone())) != Sort::Other
        };
        let unknown =
            |index: &usize| !once(*index) && self.still_wanders(scope.ty, *index, &scope.done);
        if asked.keys().any(unknown) {
            self.num(scope, size);
        }
    }

    /// What a value asked of the structure of a field is asked of: the type
    /// of the structure, and the value as that type writes it. Nothing for a
    /// type that the field never reads.
    pub(super) fn asked_of(&self, owner: usize, field: usize, value: &Expr) -> Option<Asked> {
        let Some(cast) = seen(anchor(value)) else {
            return Some((self.read_by(owner, field)?, value.clone()));
        };
        let reads = self.reads(owner, field, cast);
        reads.then(|| (cast, strip(value)))
    }

    /// Whether a value of a structure may need an element that is not
    /// there, or may not be there itself.
    pub(super) fn may_miss(&self, asked: &Asked) -> bool {
        let (callee, member) = asked;
        self.may_not_have(asked) || self.doubtful.contains(&(*callee, member.to_string()))
    }

    /// A value that a type gives back or is handed, which `key` is for that
    /// type: it is worked out whether it is used or not, so an element that
    /// is not there, or a division by zero, is said by a second number.
    pub(super) fn handed(&mut self, scope: &mut Scope, ty: usize, key: &Expr, expr: &Expr) -> Num {
        let (asks, key, expr) = match (key, expr) {
            (Expr::Member(key, name), Expr::Member(expr, _)) if name == THERE => {
                (true, &**key, &**expr)
            }
            _ => (false, key, expr),
        };
        self.handed_so_far(scope, expr);
        let among_floats = self.among_floats(scope, (ty, key), expr);
        let expr = among_floats.as_ref().unwrap_or(expr);
        self.handed_as(scope, (ty, key), expr);
        // One worked out only where the rule is read for good is no value
        // for what is always handed, and one asked for later says nothing
        // of what is needed at once.
        let (always, when) = (scope.alone.is_none(), self.when(scope));
        let for_after = self.is_for_after(scope);
        // It is looked for among those already handed: a step for it, and
        // one for each that it is compared with.
        let among = scope.among.clone();
        // One that depends on where the stream is may not be the same where
        // it is worked out at another time, or may not be asked for.
        let wandering = self.may_wander(expr).then(|| scope.wanders.around());
        let is = |known: &Handed| {
            let worth = among.is_empty() || known.among == among;
            let soon = known.when <= when && (known.always || !always);
            let after = known.for_after || !for_after;
            known.value == *expr && worth && soon && after && known.around == wandering
        };
        let known = scope.handed.iter().position(is);
        let compared = known.map_or(scope.handed.len(), |at| at + 1);
        if !self.spend(&scope.at, 1 + compared) {
            return num(0);
        }
        let known = known.map(|at| &scope.handed[at]);
        let known = known.map(|known| (known.number.clone(), known.sure.clone()));
        // Whoever is handed it again asks as well whether it is there.
        if known.as_ref().is_some_and(|(_, sure)| *sure != num(1)) {
            self.changed |= self.doubtful.insert((ty, key.to_string()));
        }
        let (value, sure) = known.unwrap_or_else(|| {
            let outer_ops = std::mem::take(&mut scope.before);
            let outer = scope.doubt.replace(None);
            let rested = std::mem::replace(&mut scope.rested, scope.given_back.len());
            let around = self.looking();
            let read = scope.wanders.known.clone();
            let written = self.written(expr);
            let value = self.handed_out(scope, written);
            self.handed_whole_number(scope, (ty, key), written);
            let beside = self.beside_it(scope, expr);
            let late = self.found_late(around);
            let sure = std::mem::replace(&mut scope.doubt, outer).flatten();
            scope.wanders.known = read;
            scope.rested = scope.rested.min(rested);
            let ops = std::mem::replace(&mut scope.before, outer_ops);
            let (value, sure) = match (late, sure) {
                // Not known yet, and asked for later: what was written
                // for it is dropped, and the rule reads itself ahead.
                (true, _) => {
                    self.changed |= self.doubtful.insert((ty, key.to_string()));
                    self.ahead_of_itself(scope, written)
                }
                (false, Some(kept)) => {
                    self.changed |= self.doubtful.insert((ty, key.to_string()));
                    match scope.said_at_once(kept, &ops) {
                        Some(there) => (value, there),
                        None => {
                            scope.before.push(set(kept, 1));
                            scope.before.extend(ops);
                            (value, slot(kept))
                        }
                    }
                }
                (false, None) => {
                    scope.before.extend(ops);
                    (value, num(1))
                }
            };
            let mut known = |value: Expr, among, number: &Num| {
                scope.handed.push(Handed {
                    value,
                    among,
                    number: number.clone(),
                    sure: sure.clone(),
                    always,
                    when,
                    around: wandering,
                    for_after,
                });
            };
            if let Some((other, number)) = beside.filter(|_| !late) {
                known(other, BTreeSet::new(), &number);
            }
            known(expr.clone(), among, &value);
            (value, sure)
        });
        match asks {
            true => sure,
            false => value,
        }
    }

    /// The field that holds one structure of a known type, by the name an
    /// expression gives it: a field of the sequence, an instance read at a
    /// position, or `_` for the element a repetition just read. A choice of
    /// types is of a known type when `next`, what is asked of it, says
    /// which, and its place is asked of any.
    pub(super) fn structure(&self, scope: &Scope, name: &str, next: &str) -> Option<usize> {
        let ty = self.nodes[scope.ty].ty;
        let attr = |place: usize| self.attr_at(scope.ty, place);
        let one = |place: usize| match &attr(place).what {
            What::User { .. } => true,
            what if self.type_of(scope.ty, what).is_some() => true,
            what => sort(what) == Some("a structure") && (seen(next).is_some() || next == TREE),
        };
        if name == "_" {
            let read = matches!(scope.it, It::Other("a structure"));
            return (read && one(scope.place())).then_some(scope.place());
        }
        if ty.params.iter().any(|param| param.id == name) {
            return None;
        }
        let index = ty
            .seq
            .iter()
            .position(|attr| attr.id.as_deref() == Some(name))
            .or_else(|| self.instance_at(scope.ty, name))?;
        (one(index) && attr(index).repeat.is_none()).then_some(index)
    }

    /// A value of the structure a field holds, named from that structure
    /// on. Asking for it is what makes the rule of the structure give it
    /// back and the field keep it, the next time everything is written.
    pub(super) fn given(&mut self, scope: &mut Scope, field: usize, names: &[&str]) -> Num {
        // The stream of a structure is the one it was read from: where that
        // stream is by now is not something the structure knew when it ended.
        if past_its_stream(names) {
            return self.where_it_stands(scope, field, names);
        }
        self.given_as(scope, field, members(names))
    }

    /// As [`Lowerer::given`], for a value as the structure writes it.
    pub(super) fn given_as(&mut self, scope: &mut Scope, field: usize, value: Expr) -> Num {
        if let (Expr::Name(name), What::Switch(_)) = (&value, &self.attr_at(scope.ty, field).what)
            && name == TREE
        {
            return self.chosen_place(scope, field);
        }
        let cast = seen(anchor(&value));
        let Some(asked) = self.asked_of(scope.ty, field, &value) else {
            let construct = match cast {
                Some(_) => NEVER,
                None => "type/not found",
            };
            return self.bad(scope, construct);
        };
        if let Expr::Name(name) = &value
            && seen(name).is_some()
        {
            return self.bad(scope, "expr/a structure as a value");
        }
        if let Some(construct) = self.asks_outside(&asked) {
            return self.bad(scope, construct);
        }
        if let Some(code) = cast.and_then(|ty| self.code(scope.ty, field, ty)) {
            self.changed |= self.told_apart.insert((scope.ty, field));
            self.casts += 1;
            let kind = scope.kind(field);
            scope.demand(slot(kind).is(code), Vec::new());
        }
        if !self.is_still_so(scope, field, &asked) {
            return self.bad(scope, ELSEWHERE);
        }
        self.kept_of(scope, field, asked)
    }

    /// The slot of a value that the structure of a field gives back, once it
    /// is known to be there.
    pub(super) fn kept_of(&mut self, scope: &mut Scope, field: usize, asked: Asked) -> Num {
        let found = self.keeps_of(scope, field, asked.clone());
        if self.may_miss(&asked) {
            let (callee, value) = asked;
            let there = self.kept_of(scope, field, (callee, there(value)));
            scope.demand(there, Vec::new());
        }
        found
    }

    /// The slot of such a value, whether it is there or not.
    pub(super) fn keeps_of(&mut self, scope: &mut Scope, field: usize, asked: Asked) -> Num {
        let (callee, value) = &asked;
        self.gives_back(scope, *callee, value);
        let of_field = self.asked.entry((scope.ty, field)).or_default();
        if !of_field.contains(&asked) {
            of_field.push(asked.clone());
            self.changed = true;
        }
        self.hand_on(scope, *callee, value);
        let kept = |(at, of, _): &&(usize, Asked, usize)| *at == field && *of == asked;
        match scope.members.iter().find(kept) {
            Some((.., kept)) => slot(*kept),
            // Of the element before the one being read: the call that keeps
            // it comes next.
            None if field == scope.place() && scope.index.is_some() && !scope.added => {
                slot(scope.member(field, &asked))
            }
            None => num(0),
        }
    }

    /// A value of a structure above. A root is its own `_root`; any other
    /// type is given the value by whoever calls it.
    pub(super) fn outside(&mut self, scope: &mut Scope, whole: &Expr) -> Num {
        if let Some(here) = self.where_above_stands(scope, whole) {
            return here;
        }
        match (anchor(whole), self.nodes[scope.ty].parent) {
            ("_root", None) => self.num(scope, &strip(whole)),
            // Read again inside itself, the type has one there, and the
            // outermost structure alone has none.
            ("_parent", None) if self.inner(scope.ty) != scope.ty => {
                scope.demand(num(0), Vec::new());
                num(0)
            }
            ("_parent", None) => self.bad(scope, "expr/_parent of a root"),
            _ => self.need(scope, whole.clone()),
        }
    }

    /// Where the stream of this rule starts, as a position in the input.
    pub(super) fn start(&mut self, scope: &mut Scope) -> Num {
        let start = of_io(None, START);
        match scope.home {
            Some(_) => self.num(scope, &start),
            None => self.need(scope, start),
        }
    }

    /// The slot of a value the rule is given. Asking for a new one is what
    /// makes callers pass it, the next time everything is written.
    pub(super) fn need(&mut self, scope: &mut Scope, value: Expr) -> Num {
        self.asks_one_above(scope, &value);
        let value = self.asks(scope, value);
        self.hand_on(scope, scope.ty, &value);
        if self.doubtful.contains(&(scope.ty, value.to_string())) {
            let there = self.need(scope, there(value.clone()));
            scope.demand(there, Vec::new());
        }
        let params = self.nodes[scope.ty].ty.params.len();
        // It is looked for among those the rule is given already: a step
        // for each that it is compared with.
        let needs = self.needs.entry(scope.key).or_default();
        let (count, known) = (needs.len(), needs.iter().position(|need| *need == value));
        let compared = known.map_or(count, |at| at + 1);
        if !self.spend(&scope.at, compared) {
            return num(0);
        }
        self.asks_where(scope, known.unwrap_or(count), &value);
        if let Some(index) = known {
            return slot(params + index);
        }
        self.needs.entry(scope.key).or_default().push(value);
        self.changed = true;
        num(0)
    }
}
