//! Fields: what the plan says of each, an attribute with its condition and
//! its repetition, and one element of it.

use crate::encoding::Charset;
use crate::model::{Attr, Enum, Extent, Number, Repeat, Size, Switch, What};
use crate::plan::build::{
    ahead, as_long_as, at, case, field, lit, num, set, skip, slot, sub, switch_or, times,
};
use crate::plan::{Num, Op};
use crate::prim::Kind;

use super::bits::{Bits, Rounds};
use super::bytes::{cut, cut_by_zero, measured, text, up_to};
use super::cases::as_it_stands;
use super::floats::{unnamed, widened};
use super::instances::Away;
use super::numbers::word;
use super::parents::otherwise;
use super::scope::{It, Scope};
use super::skipped::may_skip;
use super::unsigned::{Span, either_way, held_as, read_unsigned, signs_apart};
use super::until::rounds_until;
use super::{Cut, Field, Lowerer, Reading, Worth};

impl<'a> Lowerer<'a> {
    /// The field of the plan that the attribute being written is when it
    /// is read this way.
    pub(super) fn field(&mut self, scope: &Scope, attr: &Attr, reading: Reading) -> u32 {
        let name = scope.at.rsplit('/').next().unwrap_or_default();
        self.field_called(scope, attr, name.to_string(), reading)
    }

    /// The same, under a name.
    pub(super) fn field_called(
        &mut self,
        scope: &Scope,
        attr: &Attr,
        name: String,
        reading: Reading,
    ) -> u32 {
        let integer = matches!(reading, Reading::Number(_) | Reading::Bits { .. });
        let names = match &attr.enum_name {
            Some(path) if integer => self.find_enum(scope.ty, path),
            _ => None,
        };
        let names = self.names_of(names, &reading);
        let after = self.nodes[scope.ty].ty.seq.len();
        let shape = Field {
            name,
            names,
            instance: scope.reading.map(|place| place - after),
            unexplained: attr.what == What::Opaque && matches!(reading, Reading::Bytes(_)),
            reading,
        };
        let ids = self.field_ids.entry((scope.ty, scope.place())).or_default();
        if let Some(&id) = ids.iter().find(|&&id| self.shapes[id as usize] == shape) {
            return id;
        }
        let id = self.fields.len() as u32;
        ids.push(id);
        self.fields.push(scope.at.clone());
        self.shapes.push(shape);
        id
    }

    /// The field that a computed instance is.
    pub(super) fn field_of_worth(
        &mut self,
        (ty, index): (usize, usize),
        worth: Worth,
        names: Option<&Enum>,
    ) -> u32 {
        if let Some(&id) = self.worths.ids.get(&(ty, index)) {
            return id;
        }
        let node = &self.nodes[ty];
        let name = node.ty.instances[index].id.clone();
        let at = format!("{}/{name}", node.path);
        let reading = Reading::Worth(worth);
        let shape = Field {
            name,
            names: self.names_of(names, &reading),
            reading,
            instance: Some(index),
            unexplained: false,
        };
        let id = self.fields.len() as u32;
        self.worths.ids.insert((ty, index), id);
        self.fields.push(at);
        self.shapes.push(shape);
        id
    }

    /// The names of the numbers of an enum, for a field that is read this
    /// way.
    fn names_of(&mut self, names: Option<&Enum>, reading: &Reading) -> Option<usize> {
        // The 64 bits of a number may be those of another: a name is that of
        // a number the field holds, and the names are kept twice when they
        // are not the same for a number with a sign and one without.
        let held = held_as(reading);
        names.map(|names| {
            let next = self.enums.len();
            let apart = !names.values.iter().all(|(value, _)| either_way(*value));
            let known = (std::ptr::from_ref(names) as usize, apart && !held.signed());
            let index = *self.enum_ids.entry(known).or_insert(next);
            if index == next {
                let holds = |(value, _): &&(i128, String)| Span::one(*value).within(held);
                let named = |(value, name): &(i128, String)| Some((word(*value)?, name.clone()));
                let values = names.values.iter().filter(|one| !apart || holds(one));
                self.enums.push(values.filter_map(named).collect());
            }
            index
        })
    }

    pub(super) fn attr(&mut self, scope: &mut Scope, attr: &'a Attr) -> Vec<Op> {
        let away = scope.away.take();
        // A repeated field is one field around those of its elements.
        let id = match attr.repeat {
            Some(_) => self.field(scope, attr, Reading::Array),
            None => 0,
        };
        if attr.parent.is_some() && otherwise(&attr.what) {
            self.refuse(scope, "attr/parent");
        }
        self.joined(scope, attr);
        self.layers(scope, attr);
        if let Some(process) = &attr.process {
            self.process(scope, attr, process);
        }
        if let Some(path) = &attr.enum_name
            && self.find_enum(scope.ty, path).is_none()
        {
            self.refuse(scope, "enum/not found");
        }
        // What the place of an instance needs.
        let (mut placed, mut first, mut ops) = (Vec::new(), Vec::new(), Vec::new());
        scope.flush(&mut placed);
        // What is said once, before the first element.
        let cond = attr.cond.as_ref().map(|cond| self.num(scope, cond));
        scope.flush(&mut first);
        scope.perhaps = cond.is_some();
        scope.stream = away.as_ref().and_then(|away| away.stream.clone());
        scope.ahead = away.as_ref().is_none_or(|away| away.in_line);
        let mut count = match &attr.repeat {
            Some(Repeat::Times(count)) => self.times_asked(scope, count),
            _ => num(0),
        };
        scope.flush(&mut ops);
        scope.perhaps |= self.may_have_none(scope.ty, attr);
        // Where the field stands in a byte: its elements may be told
        // another place.
        let stands = scope.bits;
        // Structures that share a byte with what is before or after them.
        let crossing = self.crossing(scope, attr);
        let in_rounds = crossing.is_none() && self.in_rounds(scope, attr);
        let mut after = Vec::new();
        if !in_rounds && crossing.is_none() {
            let (before, passed) = self.around_rounds(scope, attr, &mut count);
            ops.extend(before);
            after = passed;
        }
        let counted = attr.repeat.is_some() && self.counted.contains(&(scope.ty, scope.place()));
        let counter = match counted {
            true => self.counter(scope, attr, &count),
            false => None,
        };
        if self.placed.contains(&(scope.ty, scope.place())) {
            let known = scope.places.get(&scope.place()).copied();
            let start = known.unwrap_or_else(|| scope.take());
            scope.places.insert(scope.place(), start);
            ops.push(set(start, Num::Pos));
        }
        if attr.repeat.is_some() {
            self.chain_started(scope, &mut ops);
            self.joins_started(scope, &mut ops);
            self.none_taken(scope, &mut ops);
        }

        // An instance that has the name of a field cannot be named.
        let name = match scope.reading {
            Some(place) => {
                let ty = self.nodes[scope.ty].ty;
                let id = &ty.instances[place - ty.seq.len()].id;
                Some(id).filter(|id| self.instance_at(scope.ty, id) == Some(place))
            }
            None => attr.id.as_ref(),
        };
        let named = |id: &String| self.kept.contains(&(scope.ty, id.clone()));
        let nameless = name.is_none().then(|| unnamed(scope.place()));
        let name = name.or(nameless.as_ref().filter(|id| named(id)));
        let kept = name.is_some_and(named);
        let until = matches!(attr.repeat, Some(Repeat::Until(_)));
        let wanted = kept || until || attr.valid.is_some();
        let sort = sort(&attr.what);
        let float = sort == Some("a float");
        // A float is kept where an expression names it, and no further.
        let held = match float {
            true => kept,
            false => wanted && sort.is_none(),
        };
        let value = held.then(|| scope.hold(name));
        // The bits of a float are kept for what `valid` says of it alone.
        let bits = (float && attr.valid.is_some()).then(|| scope.borrow());

        scope.index = attr.repeat.as_ref().map(|_| counter);
        if attr.repeat.is_some() {
            self.asked_at_each(scope, attr);
        }
        if in_rounds {
            // Bit fields are read several to a round.
            scope.ahead = false;
            let read = self.repeated_bits(scope, attr, id, count, value);
            let counter = scope.index.take().flatten();
            ops.extend(counter.map(|counter| set(counter, 0)));
            ops.extend(read);
            return self.placed_or_not(scope, attr, stands, (away, cond), (placed, first, ops));
        }
        scope.wanders.rounds.each = attr.repeat.is_some() && crossing.is_none();
        // One element, with what is checked of it.
        let mut one = match (text(sort), &attr.what) {
            // Each type of a choice looks where its own string ends.
            (Some(_), What::Switch(_)) => Vec::new(),
            (Some(_), what) if !attr.is_decoded() => self.recognised(scope, attr, what),
            _ => Vec::new(),
        };
        one.extend(self.element(scope, attr, &attr.what, value.or(bits)));
        // A float that is kept is one of eight bytes, whatever was read.
        if let (true, Some(value)) = (float, value) {
            one.extend(bits.map(|bits| set(bits, slot(value))));
            one.extend(widened(&attr.what, Some(value)));
        }
        one.extend(self.shared_after(scope, attr));
        self.kept_as_read(scope, value, &mut one);
        self.carry(scope, &mut one);
        scope.settle(&attr.what);
        scope.ahead = false;
        scope.wanders.rounds.each = false;
        scope.added = true;
        match (&attr.valid, value, sort) {
            (Some(valid), Some(value), None) => {
                scope.own = true;
                one.extend(self.valid(scope, attr, valid, value));
                scope.own = false;
            }
            (Some(valid), _, Some(sort)) => {
                one.extend(self.valid_of(scope, attr, valid, (sort, bits)));
            }
            _ => {}
        }
        let ended = match &attr.repeat {
            Some(Repeat::Until(ended)) => {
                scope.it = match (sort, value) {
                    (Some(sort), _) => It::Other(sort),
                    (None, Some(value)) => It::Value(slot(value)),
                    (None, None) => It::Nothing,
                };
                let ended = self.num(scope, ended);
                scope.flush(&mut one);
                scope.it = It::Nothing;
                ended
            }
            _ => num(0),
        };
        scope.added = false;
        let counter = scope.index.take().flatten();
        let next = counter.map(|counter| set(counter, slot(counter) + 1));

        ops.extend(scope.asked_first(attr, &count));
        ops.extend(counter.map(|counter| set(counter, 0)));
        match &attr.repeat {
            None => ops.extend(one),
            Some(repeat) if let Some(bits) = crossing => {
                let rounds = match repeat {
                    Repeat::Until(_) => {
                        let [first, rounds] = rounds_until(scope.take(), one, ended, counter);
                        ops.push(first);
                        Rounds::Until(rounds)
                    }
                    _ => {
                        one.extend(next);
                        Rounds::Each(one)
                    }
                };
                let rounds = (id, count, rounds);
                ops.extend(self.crossed_rounds(scope, attr, rounds, (bits, stands)));
            }
            Some(Repeat::Times(_)) => {
                one.extend(next);
                ops.push(field(id, times(count, Op::Seq(one))));
            }
            Some(Repeat::ToEnd) => {
                one.extend(next);
                ops.push(field(id, as_long_as(Num::Left.is_not(0), Op::Seq(one))));
            }
            Some(Repeat::Until(_)) => {
                let [first, rounds] = rounds_until(scope.take(), one, ended, counter);
                ops.extend([first, field(id, rounds)]);
            }
            Some(Repeat::Many { min }) => {
                ops.extend(self.many(scope, (id, *min), one, (next, value)));
            }
        }
        ops.append(&mut after);
        self.placed_or_not(scope, attr, stands, (away, cond), (placed, first, ops))
    }

    /// What reads an attribute, where it is and when its condition holds:
    /// `placed` is what its place needs, `first` what its condition does.
    fn placed_or_not(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        stands: Option<Bits>,
        (away, cond): (Option<Away>, Option<Num>),
        (placed, mut first, mut ops): (Vec<Op>, Vec<Op>, Vec<Op>),
    ) -> Vec<Op> {
        (scope.stream, scope.ahead, scope.perhaps) = (None, true, false);
        scope.wanders.known.clear();
        ops.append(&mut scope.wanders.once_over);
        if let Some(Away { in_line: true, .. }) = &away {
            ops.splice(0..0, placed);
        } else if let Some(Away {
            pos,
            end,
            good,
            next,
            ..
        }) = away
        {
            ops.extend(next.map(|next| set(next, Num::Pos)));
            let found = at(pos, end, Op::Seq(ops));
            ops = placed.into_iter().chain(good).chain([found]).collect();
        }
        // How many bits are taken once the field is read, or passed over.
        scope.bits = stands;
        scope.settle(&attr.what);
        if let Some(cond) = cond {
            first.push(switch_or(
                cond,
                [case(0, scope.passed_over())],
                Op::Seq(ops),
            ));
            ops = first;
        }
        // What the field needs is read before it, whether it is read or not.
        let mut before = std::mem::take(&mut scope.early);
        before.append(&mut ops);
        before
    }

    /// One element of an attribute, as a field, with what must follow it.
    pub(super) fn element(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        what: &'a What,
        value: Option<usize>,
    ) -> Vec<Op> {
        // What is read from whole bytes passes the byte that bit fields
        // left unfinished.
        let mut ops = self.on_a_byte(scope, attr, what);
        ops.extend(self.read_as(scope, attr, what, value));
        ops
    }

    pub(super) fn read_as(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        what: &'a What,
        value: Option<usize>,
    ) -> Vec<Op> {
        match what {
            What::Magic(fixed) if attr.is_layered() => {
                let reading = Reading::Bytes(Cut::default());
                self.decoded_bytes(scope, attr, reading, Some(fixed))
            }
            What::Magic(fixed) => {
                let id = self.field(scope, attr, Reading::Bytes(Cut::default()));
                vec![field(id, lit(fixed))]
            }
            What::Number(number) => {
                let prim = match (*number, scope.order) {
                    (Number::Exact(prim), _) => prim,
                    (number, Some(order)) => number.prim(order),
                    (_, None) => return vec![self.no(scope, "type/number with no byte order")],
                };
                let id = self.field(scope, attr, Reading::Number(prim));
                let read = Op::Prim { prim, into: value };
                match as_it_stands(attr, what) {
                    true => vec![field(id, read)],
                    false => self.fitted(scope, attr, id, Vec::new(), read),
                }
            }
            What::Bytes => self.bytes(scope, attr),
            What::Str {
                zero_ended,
                encoding,
            } => {
                let encoding = encoding.clone().or_else(|| self.encoding(scope.ty));
                if attr.is_layered() {
                    let cut = cut_by_zero(encoding.as_deref(), *zero_ended);
                    let encoding = encoding.map(Charset::from);
                    let reading = Reading::Text { encoding, cut };
                    return self.decoded_bytes(scope, attr, reading, None);
                }
                self.raw(scope, attr, Some((encoding, *zero_ended)))
            }
            What::Bits { .. } => self.bits(scope, attr, what, value),
            What::User { path, args } => {
                let id = match self.holds(self.find_type(scope.ty, path)) {
                    Reading::Opaque => self.opaque_field(scope, attr),
                    reading => self.field(scope, attr, reading),
                };
                self.user(scope, attr, id, path, args)
            }
            What::Switch(choice) => {
                let (on, keys) = self.chosen(scope, choice);
                let mut ops = Vec::new();
                scope.flush(&mut ops);
                let (mut cases, mut default) = (Vec::new(), None);
                // Which type was read is said once it is: until then it is
                // said of the element before.
                let place = scope.place();
                let kind = match &scope.again {
                    Some(again) if scope.home.is_some() => again.kind,
                    _ => {
                        let told = self.told_apart.contains(&(scope.ty, place));
                        told.then(|| scope.kind(place))
                    }
                };
                // A type that starts with whole bytes passes the byte that
                // is not finished: the next one is written from there again.
                let stood = (scope.taken.clone(), scope.past);
                for ((_, what), key) in choice.cases.iter().zip(keys) {
                    self.not_nested(scope, what);
                    (scope.taken, scope.past) = stood.clone();
                    let mut body =
                        self.perhaps(scope, |own, scope| own.case_read(scope, attr, what, value));
                    let code = match signs_apart(&attr.what) {
                        true => read_unsigned(what).then_some(1),
                        false => self
                            .type_of(scope.ty, what)
                            .and_then(|ty| self.code(scope.ty, place, ty)),
                    };
                    body.extend(kind.map(|kind| set(kind, code.unwrap_or(0))));
                    body.extend(self.adds(scope, true));
                    let body = Op::Seq(body);
                    match key {
                        None => default = Some(body),
                        Some(key) => cases.push(case(key, body)),
                    }
                }
                // No case for the number and no default: a size is that of
                // bytes, and nothing is read otherwise.
                let default = default.unwrap_or_else(|| {
                    (scope.taken, scope.past) = stood;
                    let mut body = self.perhaps(scope, |own, scope| own.of_no_case(scope, attr));
                    body.extend(self.none_read(scope, attr, value));
                    // The last element is still the one before.
                    let passed = may_skip(attr) && scope.again.is_none();
                    body.extend(kind.filter(|_| !passed).map(|kind| set(kind, 0)));
                    body.extend(self.adds(scope, false));
                    Op::Seq(body)
                });
                ops.push(switch_or(on, cases, default));
                ops
            }
            // They are bytes, of a field that says that nothing explains them,
            // which a choice of several may read or not.
            What::Opaque => {
                let own = Attr {
                    what: What::Opaque,
                    ..attr.clone()
                };
                self.bytes(scope, &own)
            }
            What::Text(text) => self.text(scope, attr, text),
            What::Composite { .. } | What::TypeParam(_) => self.of_use(scope, attr, what, None),
        }
    }

    fn bytes(&mut self, scope: &mut Scope, attr: &Attr) -> Vec<Op> {
        match attr.is_decoded() {
            true => self.decoded_bytes(scope, attr, Reading::Bytes(Cut::default()), None),
            false => self.raw(scope, attr, None),
        }
    }

    /// Bytes or a string that the bytes of a field decode to, or these
    /// bytes and no others.
    fn decoded_bytes(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        reading: Reading,
        fixed: Option<&[u8]>,
    ) -> Vec<Op> {
        let (encoding, cut) = match &reading {
            Reading::Text { encoding, cut } => {
                let name = encoding.as_ref().map(Charset::name);
                (name.map(String::from), *cut)
            }
            Reading::Bytes(cut) => (None, *cut),
            _ => (None, Cut::default()),
        };
        let id = self.field(scope, attr, reading);
        // What is asked of them is asked of the decoded bytes: all of the
        // stream they are.
        let mut before = Vec::new();
        scope.flush(&mut before);
        let mut read = match scope.again {
            None => self.recognised_decoded(scope, attr, encoding.as_deref(), cut),
            // It was looked at when it was first read.
            Some(_) => Vec::new(),
        };
        read.push(match fixed {
            Some(fixed) => lit(fixed),
            None => self.counted_bytes(scope, Num::Left, &cut),
        });
        let read = match read.len() {
            1 => read.remove(0),
            _ => Op::Seq(read),
        };
        self.fitted(scope, attr, id, before, read)
    }

    /// What a choice reads when it has no case for the value: all the bytes
    /// that its size counts, as in Kaitai, and nothing where it has none. A
    /// terminator and padding are taken off what a case reads.
    fn of_no_case(&mut self, scope: &mut Scope, attr: &Attr) -> Vec<Op> {
        let Some(Extent::Sized { size, .. }) = &attr.extent else {
            return vec![scope.passed_over()];
        };
        let extent = Extent::Sized {
            size: size.clone(),
            terminator: None,
            pad_right: None,
        };
        let whole = Attr {
            extent: Some(extent),
            ..attr.clone()
        };
        let mut ops = self.on_a_byte(scope, &whole, &What::Bytes);
        // They are none of what the types of the choice read: what is asked
        // of that is not asked of them.
        let id = self.field(scope, attr, Reading::Bytes(Cut::default()));
        if attr.is_decoded() {
            ops.extend(self.fitted(scope, &whole, id, Vec::new(), skip(Num::Left)));
            return ops;
        }
        let len = self.size(scope, size);
        scope.flush(&mut ops);
        ops.push(field(id, skip(len)));
        ops
    }

    /// What is read, as a field, within the extent its attribute gives.
    pub(super) fn fitted(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        id: u32,
        mut before: Vec<Op>,
        read: Op,
    ) -> Vec<Op> {
        if attr.is_decoded() {
            return self.decoded(scope, attr, id, before, read);
        }
        // A structure need not fill the bytes it is given.
        let within = |len: Num, read: Op| sub(len, Op::Seq(vec![read, skip(Num::Left)]));
        let mut bytes = None;
        let inside = match &attr.extent {
            None => read,
            Some(extent @ Extent::Sized { size, .. }) => {
                let len = self.size(scope, size);
                scope.flush(&mut before);
                let cut = cut(extent, false, 1);
                if cut == Cut::default() {
                    within(len, read)
                } else {
                    // The bytes counted are the field: what is read is
                    // read in those of their value, found first.
                    let end = scope.borrow();
                    before.push(ahead(sub(len.clone(), measured(&cut, end))));
                    let value = within(slot(end) - Num::Pos, read);
                    sub(len, Op::Seq(vec![value, skip(Num::Left)]))
                }
            }
            // The field is the value, as for bytes: where it ends is found
            // first, and a terminator that is not part of it comes after.
            Some(Extent::Terminated(ender)) => {
                let end = scope.borrow();
                let found = up_to(*ender, 1);
                let value = found.value.clone();
                before.push(ahead(Op::Seq(vec![value, set(end, Num::Pos)])));
                bytes = Some(found);
                within(slot(end) - Num::Pos, read)
            }
        };
        let read = vec![field(id, inside)];
        before.extend(match bytes {
            Some(bytes) => bytes.around(read),
            None => read,
        });
        before
    }

    pub(super) fn size(&mut self, scope: &mut Scope, size: &Size) -> Num {
        match size {
            Size::Bytes(len) => self.num(scope, len),
            Size::ToEnd => Num::Left,
        }
    }
}

/// Whether an attribute has its bytes counted: a choice then reads them
/// when it has no case for the value, and nothing otherwise.
pub(super) fn is_counted(attr: &Attr) -> bool {
    matches!(attr.extent, Some(Extent::Sized { .. }))
}

pub(super) fn nothing() -> Op {
    Op::Seq(Vec::new())
}

/// Whether what an attribute reads is an integer a slot can keep.
pub(super) fn integer(what: &What) -> bool {
    sort(what).is_none()
}

/// What an attribute reads when that is not an integer.
pub(super) fn sort(what: &What) -> Option<&'static str> {
    let float = |kind: Kind| (kind == Kind::Float).then_some("a float");
    match what {
        What::Magic(_) | What::Bytes | What::Opaque | What::Text(_) => Some("bytes"),
        What::Str { .. } => Some("a string"),
        What::Number(Number::Exact(prim)) => float(prim.kind()),
        What::Number(Number::Default { kind, .. }) => float(*kind),
        What::Bits { .. } => None,
        What::User { .. } | What::Composite { .. } | What::TypeParam(_) => Some("a structure"),
        What::Switch(choice) => shared(choice),
    }
}

/// What a choice of types reads when that is not an integer: a float where
/// all are numbers and one is a float, a string where all are strings in one
/// encoding, and a structure otherwise, which may be of several types. No
/// `.ksy` says strings in two encodings: neither a case nor the field of a
/// choice may say an encoding, so all of them have that of the type that
/// reads them.
fn shared(choice: &Switch<What>) -> Option<&'static str> {
    let all = |is: &dyn Fn(&What) -> bool| choice.cases.iter().all(|(_, what)| is(what));
    let first = match choice.cases.first() {
        Some((_, first)) => first,
        None => return Some("a structure"),
    };
    if all(&integer) {
        return None;
    }
    // An integer or a float is a float, as the sides of a `?:` are. One bit
    // is no number.
    let bit = |what: &What| matches!(what, What::Bits { width: 1, .. });
    let number =
        |what: &What| (integer(what) && !bit(what)) || matches!(sort(what), Some("a float"));
    if all(&number) {
        return Some("a float");
    }
    match first {
        What::Str { encoding, .. } => {
            let alike = |what: &What| matches!(what, What::Str { encoding: other, .. } if other == encoding);
            Some(if all(&alike) {
                "a string"
            } else {
                "a structure"
            })
        }
        _ => Some("a structure"),
    }
}

/// What an attribute reads as an expression names it: one of the types of a
/// choice of strings, which are all in one encoding, stands for all of them,
/// and an opaque region is its bytes. Anything else is what it is.
pub(super) fn named_as(what: &What) -> &What {
    match what {
        What::Opaque => &What::Bytes,
        What::Switch(choice) if sort(what) == Some("a string") => &choice.cases[0].1,
        what => what,
    }
}
