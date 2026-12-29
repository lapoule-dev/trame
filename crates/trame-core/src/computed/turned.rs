//! The expressions of a description turned round: which field has to say
//! what for one to be worth a number. Who writes a file again asks
//! ([`crate::write`]); who reads one never does.

use super::fits::{Fits, least_with};
use super::names::Member;
use super::truths::is_truth;
use super::{At, FIRST, Handle, Held, Holding, Place, Source, Spans, Values, When, names};
use crate::expr::{self, BinOp, Expr, UnOp, Value};
use crate::lower::Reading;
use crate::model::{Attr, InstanceBody, Process, What};
use crate::prim::Kind;
use std::collections::HashMap;
use std::ops::Range;

/// How many instances and parameters lead to a field at most.
pub(super) const FAR: usize = 64;

/// How a field of a run was read.
#[derive(Clone, Copy)]
pub(crate) struct Read<'a> {
    pub(super) held: Holding<'a>,
    /// Whether it is all the elements of a repeated field.
    pub array: bool,
}

impl<'a> Read<'a> {
    pub fn attr(&self) -> &'a Attr {
        self.held.attr
    }

    /// Its place in its type: in the sequence, or after it for an instance.
    pub fn place(&self) -> usize {
        self.held.place
    }

    pub(super) fn held(&self) -> Holding<'a> {
        self.held
    }
}

/// A field of a run that something may be said of.
#[derive(Clone, Copy)]
pub(crate) struct Met<'a> {
    /// Its place among those of the run.
    pub index: usize,
    pub read: Read<'a>,
    /// Which element of a list the structure is that holds it.
    pub(super) holder: Option<usize>,
    /// Whether it is a structure, some of whose fields may not be there.
    pub(super) lacks: bool,
}

/// The fields of a run that something may be said of, in their order. What is
/// not said of the first structure is asked of it too, which is no field.
pub(crate) type Reads<'a> = Vec<Met<'a>>;

/// A field that holds a number, by its place among those of the run, and
/// which of its numbers for an array of numbers that is one field.
pub(crate) type Leaf = (usize, Option<usize>);

/// A field and the number that it has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Becomes {
    pub leaf: Leaf,
    pub to: i128,
    /// In which base, for a text that says it in digits.
    pub base: Option<u32>,
    /// What else it may be, when it is not the only one.
    pub among: Option<Among>,
}

/// Fields that change together.
pub(crate) type Numbers = Vec<Becomes>;

/// Which other numbers would do as well as the one that a field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Among {
    /// Every one from it to this one: it is the least of them, or was there.
    To(i128),
    /// Every one that has the same bits under this mask.
    Bits(i128),
    /// Some others. It was there.
    Any,
}

impl Among {
    /// Whether another number would do as well as `is`.
    pub(crate) fn takes(self, is: i128, other: i128) -> bool {
        match self {
            Among::To(last) => (is..=last).contains(&other),
            Among::Bits(mask) => is & mask == other & mask,
            Among::Any => is == other,
        }
    }

    /// Which numbers do as well as `is` for two that ask: nothing when no
    /// other does.
    pub(crate) fn and(self, is: i128, other: Among) -> Option<Among> {
        Some(match (self, other) {
            (Among::To(one), Among::To(other)) => Among::To(one.min(other)),
            (Among::Bits(one), Among::Bits(other)) => Among::Bits(one | other),
            (Among::To(last), Among::Bits(mask)) | (Among::Bits(mask), Among::To(last)) => {
                let next = is.checked_add(1)?;
                let next = least_with(next, mask, is & mask)?;
                return (next <= last).then_some(Among::Bits(mask));
            }
            (Among::Any, one) | (one, Among::Any) => one,
        })
    }
}

/// Why an expression cannot be turned round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Unturned {
    /// It names no field that may change.
    Fixed,
    /// It does with a field what cannot be undone, or no field can say the
    /// number.
    OneWay,
    /// Several numbers of a field would do, and nothing says which.
    Several,
}

/// An expression that was turned round.
pub(crate) struct Turned {
    /// Every way that was found, one at least.
    pub ways: Result<Vec<Numbers>, Unturned>,
    /// Whether it does with a field what leaves something out, as a division
    /// does: several numbers may give one.
    pub rounds: bool,
    /// A field that would do if it held greater numbers.
    pub short: Option<Short>,
}

/// Fields that hold too small a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Short {
    /// One of them, by its place among those of the run.
    pub field: usize,
    /// The greatest that they hold together.
    pub most: i128,
}

/// What an expression that only leads somewhere leads to.
pub(super) enum Leads<'a> {
    /// A field that holds a number, and its place in the source.
    Leaf(At, Leaf),
    /// A text that is read as a number in this base.
    Digits(Leaf, u32),
    /// Another expression, at its own place.
    Expr(&'a Expr, Place),
    /// Something that no byte of the file says.
    Nowhere,
    /// It leads nowhere by itself: it computes.
    Computes,
}

/// The greatest number that a size, a count or a position is.
const LARGEST: i128 = u64::MAX as i128;

/// Which bits of the number of a field may not change.
pub(crate) type HeldBits<'s> = dyn Fn(Leaf) -> i128 + 's;

/// All of them.
pub(crate) const ALL: i128 = -1;

/// Turning one expression round.
pub(super) struct Aim<'s> {
    /// Which bits of a field may not change: all, for one that is settled.
    pub held: &'s HeldBits<'s>,
    /// Each way that was found to have the number that is wanted.
    pub ways: Vec<Numbers>,
    /// Why there is none, as far as was seen.
    pub why: Unturned,
    pub rounds: bool,
    pub short: Option<Short>,
    /// Whether what is so already, of a truth, is turned round too.
    pub is_all: bool,
}

/// Bits that a field takes in a number.
struct Digits {
    at: At,
    leaf: Leaf,
    shift: u32,
    width: u32,
}

impl<'a> Values<'a, Spans<'a>> {
    /// All the fields of the run that a type of the description holds.
    pub(crate) fn all_met(&self) -> Reads<'a> {
        let reads = self.all_read();
        let structures = self.structures.borrow();
        let met = |(index, read): (usize, &Option<Read<'a>>)| {
            let read = (*read)?;
            let by = (read.held.by as usize).checked_sub(1);
            let by = by.and_then(|by| reads.get(by)?.as_ref());
            Some(Met {
                index,
                read,
                holder: by.and_then(|by| by.held.index),
                lacks: structures.get(index as At + 1).is_some(),
            })
        };
        reads.iter().enumerate().filter_map(met).collect()
    }

    /// How each field of the run was read, in their order: nothing for what
    /// no type of the description holds, as the pieces of a text.
    pub(crate) fn all_read(&self) -> Vec<Option<Read<'a>>> {
        self.all_known().0
    }

    /// The same, with the first structure that there was no step left to
    /// know the type of, where there is one: it is not known for what it is,
    /// and neither may be those after it.
    pub(crate) fn all_known(&self) -> (Vec<Option<Read<'a>>>, Option<usize>) {
        let mut lost = None;
        let spans = self.source();
        let count = spans.recorded().spans.len();
        let mut reads: Vec<Option<Read<'a>>> = vec![None; count];
        let mut places: HashMap<(usize, u32), Option<usize>> = HashMap::new();
        // What holds the next field, each with where it ends.
        let mut around = vec![(FIRST, count)];
        // How many elements of each array came.
        let mut nth: HashMap<At, usize> = HashMap::new();
        for index in 0..count {
            while around.last().is_some_and(|(_, end)| *end <= index) {
                around.pop();
            }
            let by = around.last().map_or(FIRST, |(by, _)| *by);
            let at = index as At + 1;
            let span = spans.recorded().spans[index];
            let array = by.checked_sub(1).and_then(|by| reads[by as usize]);
            let held = match array.filter(|read| read.array) {
                Some(read) => {
                    let nth = nth.entry(by).or_default();
                    *nth += 1;
                    let index = Some(*nth - 1);
                    Some(Holding { index, ..read.held })
                }
                None => {
                    let ty = self.structures.borrow().get(by).map(|one| one.ty);
                    ty.and_then(|ty| {
                        let place = *places
                            .entry((ty, span.field))
                            .or_insert_with(|| self.place_of(ty, at));
                        let (index, place) = (None, place?);
                        let attr = self.attr_at(ty, place)?;
                        Some(Holding {
                            by,
                            attr,
                            place,
                            index,
                        })
                    })
                }
            };
            if span.inside != 0 {
                around.push((at, index + 1 + span.inside as usize));
            }
            let Some(held) = held else {
                continue;
            };
            let array = held.attr.repeat.is_some() && held.index.is_none();
            if let (false, Some(Held::Structure(ty))) = (array, spans.held(at)) {
                // One whose type is not known holds fields of none. Who has
                // to know them all asks for the one that took the last step.
                let _ = self.settle(|| self.open(at, held, ty));
                if lost.is_none() && self.gave_up() {
                    lost = Some(index);
                }
            }
            reads[index] = Some(Read { held, array });
        }
        (reads, lost)
    }

    /// The place in its type of the field that is at `at`.
    fn place_of(&self, ty: usize, at: At) -> Option<usize> {
        let field = self.source().field(at)?;
        let of = self.ty(ty);
        match field.instance {
            Some(index) => Some(of.seq.len() + index),
            None => (0..of.seq.len()).find(|place| names::name_of(of, *place) == field.name),
        }
    }

    /// Where the bytes of a field stand that its size counts.
    pub(crate) fn counted(&self, index: usize, read: &Read<'a>) -> Option<Range<u64>> {
        let at = index as At + 1;
        match read.array || super::streams::is_only_joined(read.held.attr) {
            true => Some(self.source().range(at)),
            false => super::streams::taken_from(self.source(), at, read.held.attr),
        }
    }

    /// How many elements a repeated field has.
    pub(crate) fn elements(&self, index: usize) -> usize {
        self.source().elements_of(index as At + 1)
    }

    /// Whether a field is a number, which is as long as it is whatever size
    /// is said of it, unless that is of what it is decoded from.
    pub(crate) fn is_number(&self, index: usize) -> bool {
        let field = self.source().field(index as At + 1);
        field.is_some_and(|field| matches!(field.reading, Reading::Number(_)))
    }

    /// Where an expression of the attribute of a field stands.
    pub(crate) fn beside_field(&self, index: usize, read: &Read<'a>) -> Place {
        let begins = self.settle(|| self.begins(self.source(), index as At + 1, read.held));
        Place {
            within: read.held.by,
            field: Some(read.held.place),
            index: read.held.index,
            added: false,
            when: begins.map_or(When::Unknown, When::Read),
        }
    }

    /// What says the position of an instance that has one, and where the
    /// stream starts that it counts from.
    pub(crate) fn position_of(&self, read: &Read<'a>) -> Option<(&'a Expr, u64)> {
        let ty = self.ty(self.structure(read.held.by).ty);
        let one = ty
            .instances
            .get(read.held.place.checked_sub(ty.seq.len())?)?;
        let InstanceBody::Read { pos, io, .. } = &one.body else {
            return None;
        };
        // One that joins is among other bytes, and in no stream of the file.
        if read.held.index.is_some() || read.held.attr.joined.is_some() {
            return None;
        }
        let from = Place {
            within: read.held.by,
            field: None,
            index: None,
            added: false,
            when: When::Unknown,
        };
        let stream = self.settle(|| match io {
            Some(io) => self.work_out(io, from),
            None => self.stream(read.held.by),
        });
        let Ok(Value::Obj(stream)) = stream else {
            return None;
        };
        let Handle::Stream(owner) = Handle::of(stream) else {
            return None;
        };
        let range = self.stream_range(self.source(), owner).ok()?;
        Some((pos.as_ref()?, range.start))
    }

    /// The whole number that an expression is worth, or nothing when it is
    /// none, or cannot be worked out.
    pub(crate) fn whole_number(&self, expr: &'a Expr, at: Place) -> Option<i128> {
        match self.settle(|| self.work_out(expr, at)).ok()? {
            Value::Int(number) | Value::Enum { value: number, .. } => Some(number),
            _ => None,
        }
    }

    /// The bytes that `xor` takes in turn, or the bits that a rotation
    /// turns by.
    pub(crate) fn key_of(&self, index: usize, read: &Read<'a>) -> Option<Vec<u8>> {
        let (Process::Xor(key) | Process::Rol(key) | Process::Ror(key)) =
            read.held.attr.process.as_ref()?
        else {
            return None;
        };
        let at = self.beside_field(index, read);
        let value = self.settle(|| self.whole(self.work_out(key, at)?)).ok()?;
        match value {
            Value::Int(number) => Some(vec![number as u8]),
            value => match names::bytes(value).ok()? {
                Value::Bytes(bytes) => Some(bytes),
                _ => None,
            },
        }
    }

    /// What a function of `process` is handed, or nothing when a part of it
    /// is not known.
    pub(crate) fn args_of(
        &self,
        index: usize,
        read: &Read<'a>,
        args: &'a [Expr],
    ) -> Option<Vec<Value>> {
        let at = self.beside_field(index, read);
        let value = |arg| self.settle(|| self.whole(self.work_out(arg, at)?)).ok();
        args.iter().map(value).collect()
    }

    /// Every way for an expression of the attribute of a field to be worth
    /// `wanted` by changing what one part of it names: the fields that have
    /// to be other numbers, all together. `held` says what may not change.
    pub(crate) fn turn(
        &self,
        expr: &'a Expr,
        at: Place,
        wanted: i128,
        held: &HeldBits<'_>,
    ) -> Turned {
        let mut aim = Aim::new(held);
        self.aim(expr, at, Ok(Fits::one(wanted)), &mut aim, FAR);
        aim.turned()
    }

    pub(super) fn aim(
        &self,
        expr: &'a Expr,
        at: Place,
        fits: Result<Fits, Unturned>,
        aim: &mut Aim<'_>,
        far: usize,
    ) {
        let far = far.checked_sub(1).ok_or(Unturned::OneWay);
        let (fits, far) = match (fits, far) {
            (Ok(fits), Ok(far)) => (fits, far),
            (Err(why), _) | (_, Err(why)) => {
                if names(expr) {
                    aim.fails(why);
                }
                return;
            }
        };
        match self.leads(expr, at) {
            Leads::Leaf(at, leaf) => return self.aim_leaf(at, leaf, fits, aim),
            Leads::Digits(leaf, base) => return self.aim_text(leaf, base, fits, aim),
            Leads::Expr(expr, at) => return self.aim(expr, at, Ok(fits), aim, far),
            Leads::Nowhere => return,
            Leads::Computes => {}
        }
        match expr {
            // One or zero.
            _ if is_truth(expr) => match (fits.has(1), fits.has(0)) {
                (false, false) => aim.fails(Unturned::OneWay),
                (true, true) => {}
                (wanted, _) => self.aim_truth(expr, at, wanted, aim, far),
            },
            Expr::Unary(UnOp::Neg, inner) => self.aim(inner, at, fits.negated(), aim, far),
            Expr::Unary(UnOp::BitNot, inner) => self.aim(inner, at, fits.flipped(), aim, far),
            Expr::Binary(op, left, right) => {
                let mut digits = Vec::new();
                if self.digits(expr, at, 0, &mut digits, far).is_some() && apart(&mut digits) {
                    return self.aim_digits(&digits, fits, aim);
                }
                aim.rounds |= rounds(*op);
                let undone = |of: &'a Expr, undo: &dyn Fn(i128) -> Result<Fits, Unturned>| {
                    undo(self.whole_number(of, at).ok_or(Unturned::OneWay)?)
                };
                let of_left = undone(right, &|right| fits.of_left(*op, right));
                let of_right = undone(left, &|left| fits.of_right(*op, left));
                self.aim(left, at, of_left, aim, far);
                self.aim(right, at, of_right, aim, far);
            }
            _ if names(expr) => aim.fails(Unturned::OneWay),
            _ => {}
        }
    }

    /// A field that is to be one of some numbers.
    fn aim_leaf(&self, at: At, leaf: Leaf, fits: Fits, aim: &mut Aim<'_>) {
        let held = (aim.held)(leaf);
        if held == ALL {
            return;
        }
        let Some(within) = self.ends(at) else {
            return aim.fails(Unturned::OneWay);
        };
        let base = None;
        let one = |(to, among)| {
            vec![Becomes {
                leaf,
                to,
                base,
                among,
            }]
        };
        aim.lacks(leaf.0, &fits, within);
        aim.found(fits.pick(within, self.number_at(at), held).map(one));
    }

    /// A text that is to say one of some numbers.
    fn aim_text(&self, leaf: Leaf, base: u32, fits: Fits, aim: &mut Aim<'_>) {
        let held = (aim.held)(leaf);
        if held == ALL {
            return;
        }
        let text = self.source().whole(leaf.0 as At + 1);
        let now = text.ok().and_then(|text| {
            let args = [Value::Int(i128::from(base))];
            match expr::method(text, "to_i", &args).ok()? {
                Value::Int(number) => Some(number),
                _ => None,
            }
        });
        let base = Some(base);
        let one = |(to, among)| {
            vec![Becomes {
                leaf,
                to,
                base,
                among,
            }]
        };
        aim.found(fits.pick((0, i128::MAX), now, held).map(one));
    }

    /// Fields that are side by side in a number.
    fn aim_digits(&self, digits: &[Digits], fits: Fits, aim: &mut Aim<'_>) {
        if digits.iter().any(|one| (aim.held)(one.leaf) == ALL) {
            return;
        }
        let mask = |one: &Digits| (1i128 << one.width) - 1;
        let most = digits.iter().map(|one| mask(one) << one.shift).sum();
        let now = digits.iter().map(|one| {
            let number = self.number_at(one.at)?;
            Some((number & mask(one)) << one.shift)
        });
        let held = digits.iter();
        let held = held.map(|one| ((aim.held)(one.leaf) & mask(one)) << one.shift);
        let picked = fits.pick((0, most), now.sum(), held.sum());
        aim.lacks(digits[0].leaf.0, &fits, (0, most));
        aim.found(picked.and_then(|(number, among)| {
            let one = |one: &Digits| Becomes {
                leaf: one.leaf,
                to: number >> one.shift & mask(one),
                base: None,
                among,
            };
            match number & !most {
                0 => Ok(digits.iter().map(one).collect()),
                _ => Err(Unturned::OneWay),
            }
        }));
    }

    /// The number that a field is.
    fn number_at(&self, leaf: At) -> Option<i128> {
        match self.source().value(leaf, &What::Bytes).ok()?? {
            Value::Int(number) => Some(number),
            Value::Bool(truth) => Some(i128::from(truth)),
            _ => None,
        }
    }

    /// The fields that an expression puts side by side in one number, each
    /// with the bits that it takes there: `a << 7 | b`. Nothing when it does
    /// anything else with one.
    fn digits(
        &self,
        expr: &'a Expr,
        at: Place,
        shift: u32,
        to: &mut Vec<Digits>,
        far: usize,
    ) -> Option<()> {
        let far = far.checked_sub(1)?;
        match self.leads(expr, at) {
            Leads::Leaf(at, leaf) => {
                let width = self.width(at)?;
                to.push(Digits {
                    at,
                    leaf,
                    shift,
                    width,
                });
                return Some(());
            }
            Leads::Expr(expr, at) => return self.digits(expr, at, shift, to, far),
            Leads::Nowhere => return (self.whole_number(expr, at)? == 0).then_some(()),
            Leads::Digits(..) => return None,
            Leads::Computes => {}
        }
        let more = |by: i128| {
            u32::try_from(by)
                .ok()?
                .checked_add(shift)
                .filter(|by| *by < 64)
        };
        match expr {
            Expr::Binary(BinOp::Add | BinOp::BitOr | BinOp::BitXor, left, right) => {
                self.digits(left, at, shift, to, far)?;
                self.digits(right, at, shift, to, far)
            }
            Expr::Binary(BinOp::Shl, inner, by) => {
                let shift = more(self.whole_number(by, at)?)?;
                self.digits(inner, at, shift, to, far)
            }
            Expr::Binary(BinOp::Mul, inner, by) => {
                let by = u64::try_from(self.whole_number(by, at)?).ok()?;
                let shift = more(i128::from(
                    by.is_power_of_two().then(|| by.trailing_zeros())?,
                ))?;
                self.digits(inner, at, shift, to, far)
            }
            Expr::Int(0) => Some(()),
            _ => None,
        }
    }

    /// How many bits the number of a field takes, when it has no sign.
    fn width(&self, leaf: At) -> Option<u32> {
        match self.source().field(leaf)?.reading {
            Reading::Number(prim) if prim.kind() == Kind::Unsigned => Some(8 * prim.size() as u32),
            Reading::Bits { width, .. } => Some(u32::from(width)),
            _ => None,
        }
    }

    /// The least and the greatest number that a field holds.
    fn ends(&self, leaf: At) -> Option<(i128, i128)> {
        let (bits, has_sign) = match self.source().field(leaf)?.reading {
            Reading::Number(prim) => (8 * prim.size() as u32, prim.kind() == Kind::Signed),
            Reading::Bits { width, .. } => (u32::from(width), false),
            _ => return None,
        };
        Some(match has_sign {
            true => (-1 << (bits - 1), (1 << (bits - 1)) - 1),
            false => (0, (1 << bits) - 1),
        })
    }

    /// Where an expression leads when it only names something.
    pub(super) fn leads(&self, expr: &'a Expr, at: Place) -> Leads<'a> {
        match expr {
            Expr::Name(name) if name == "_" && matches!(at.when, When::Ended(_)) => {
                let array = self.array_at(at).ok().flatten();
                let element = array.zip(at.index);
                match element.and_then(|(array, index)| self.source().element(array, index)) {
                    Some(element) => self.leaf(element),
                    None => Leads::Nowhere,
                }
            }
            Expr::Name(name) => self.leads_to(at.within, name),
            Expr::Member(of, name) => match self.settle(|| self.work_out(of, at)) {
                Ok(Value::Obj(of)) => match Handle::of(of) {
                    Handle::Structure(of) => self.leads_to(of, name),
                    Handle::Leaf(text) if name == "to_i" => self.text(text, 10),
                    _ => Leads::Nowhere,
                },
                // `to_i` of an enum, or of a truth.
                Ok(Value::Enum { .. } | Value::Bool(_)) if name == "to_i" => Leads::Expr(of, at),
                _ => Leads::Computes,
            },
            Expr::Index(array, place) => {
                let array = self.settle(|| self.work_out(array, at));
                let place = self.whole_number(place, at);
                let place = place.and_then(|place| usize::try_from(place).ok());
                let (Ok(Value::Obj(array)), Some(place)) = (array, place) else {
                    return Leads::Computes;
                };
                match Handle::of(array) {
                    Handle::Array(array) => match self.source().element(array, place) {
                        Some(element) => self.leaf(element),
                        None => Leads::Computes,
                    },
                    _ => Leads::Computes,
                }
            }
            Expr::Call(of, name, args) if name == "to_i" => {
                let base = args.first().and_then(|base| self.whole_number(base, at));
                match (self.settle(|| self.work_out(of, at)), base) {
                    (Ok(Value::Obj(of)), Some(base @ 2..=36)) => match Handle::of(of) {
                        Handle::Leaf(text) => self.text(text, base as u32),
                        _ => Leads::Computes,
                    },
                    _ => Leads::Computes,
                }
            }
            Expr::Cast(inner, _) => Leads::Expr(inner, at),
            Expr::Ternary(cond, then, other) => {
                match self.settle(|| self.whole(self.work_out(cond, at)?)) {
                    Ok(Value::Bool(true)) => Leads::Expr(then, at),
                    Ok(Value::Bool(false)) => Leads::Expr(other, at),
                    _ => Leads::Computes,
                }
            }
            _ => Leads::Computes,
        }
    }

    /// The same for a member of a structure.
    fn leads_to(&self, at: At, name: &str) -> Leads<'a> {
        let Some(one) = self.structures.borrow().get(at).copied() else {
            return Leads::Nowhere;
        };
        let ty = self.ty(one.ty);
        let from = |within, held: Option<Holding<'a>>| Place {
            within,
            field: held.map(|held| held.place),
            index: held.and_then(|held| held.index),
            added: false,
            when: When::Unknown,
        };
        match self.table(one.ty).get(name) {
            Some(Member::Field(place)) => {
                let instance = place.checked_sub(ty.seq.len());
                match self.source().member(at, name, instance) {
                    Ok(Some(leaf)) => self.leaf(leaf),
                    _ => Leads::Nowhere,
                }
            }
            Some(Member::Value(index)) => match &ty.instances[index].body {
                InstanceBody::Value { value, .. } => Leads::Expr(value, from(at, None)),
                InstanceBody::Read { .. } => Leads::Nowhere,
            },
            Some(Member::Param(index)) => {
                let Some(held) = one.held else {
                    return Leads::Nowhere;
                };
                let args = self.settle(|| self.args(at, one.ty, held));
                match args.ok().and_then(|args| args.get(index)) {
                    Some(arg) => Leads::Expr(arg, from(held.by, Some(held))),
                    None => Leads::Nowhere,
                }
            }
            // `_io`, `_index` and the like say nothing that is written.
            _ => Leads::Nowhere,
        }
    }

    fn text(&self, text: At, base: u32) -> Leads<'a> {
        match self.source().field(text).map(|field| &field.reading) {
            Some(Reading::Text { .. }) => Leads::Digits((text as usize - 1, None), base),
            _ => Leads::Computes,
        }
    }

    fn leaf(&self, leaf: At) -> Leads<'a> {
        let spans = self.source();
        // The numbers of a column have places past those of the run.
        let of = match (leaf as usize) <= spans.recorded().spans.len() {
            true => Some((leaf as usize - 1, None)),
            false => (spans.in_column(leaf)).map(|(array, nth)| (array as usize - 1, Some(nth))),
        };
        match (spans.field(leaf).map(|field| &field.reading), of) {
            (Some(Reading::Number(prim)), Some(of)) if prim.kind() != Kind::Float => {
                Leads::Leaf(leaf, of)
            }
            (Some(Reading::Bits { .. }), Some(of)) => Leads::Leaf(leaf, of),
            _ => Leads::Computes,
        }
    }
}

/// Puts in order the bits that fields take in a number: whether there are
/// several, and none is in the bits of another.
fn apart(digits: &mut [Digits]) -> bool {
    digits.sort_by_key(|one| one.shift);
    let follows = |pair: &[Digits]| pair[0].shift + pair[0].width <= pair[1].shift;
    digits.len() > 1 && digits.windows(2).all(follows)
}

/// Whether something of the file may be in an expression: one of numbers
/// alone has nothing to undo.
pub(super) fn names(expr: &Expr) -> bool {
    matches!(expr, Expr::Name(_)) || expr.parts().into_iter().any(names)
}

/// Whether an operation may give one number from several.
fn rounds(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Div | BinOp::Rem | BinOp::Shr | BinOp::BitAnd | BinOp::BitOr
    )
}

impl<'s> Aim<'s> {
    pub fn new(held: &'s HeldBits<'s>) -> Aim<'s> {
        Aim {
            held,
            ways: Vec::new(),
            why: Unturned::Fixed,
            rounds: false,
            short: None,
            is_all: false,
        }
    }

    pub fn turned(self) -> Turned {
        Turned {
            ways: match self.ways.is_empty() {
                true => Err(self.why),
                false => Ok(self.ways),
            },
            rounds: self.rounds,
            short: self.short,
        }
    }

    /// Says that a field would do if it held greater numbers than those
    /// from one to another, when that is so.
    fn lacks(&mut self, field: usize, fits: &Fits, (from, most): (i128, i128)) {
        let greater = (most.saturating_add(1), LARGEST);
        if fits.ends((from, most)).is_none() && fits.ends(greater).is_some() {
            self.short.get_or_insert(Short { field, most });
        }
    }

    pub fn fails(&mut self, why: Unturned) {
        self.why = self.why.max(why);
    }

    fn found(&mut self, way: Result<Numbers, Unturned>) {
        match way {
            Ok(way) => self.ways.push(way),
            Err(why) => self.fails(why),
        }
    }
}
