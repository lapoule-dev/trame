//! The expressions of a description turned round: which field has to say
//! what for one to be worth a number. Who writes a file again asks
//! ([`crate::write`]); who reads one never does.

use super::names::Member;
use super::{At, FIRST, Handle, Held, Holding, Place, Source, Spans, Values, When, names};
use crate::expr::{BinOp, Expr, UnOp, Value};
use crate::lower::Reading;
use crate::model::{Attr, InstanceBody, Process};
use crate::prim::Kind;
use std::collections::HashMap;
use std::ops::Range;

/// How many instances and parameters lead to a field at most.
const FAR: usize = 64;

/// How a field of a run was read.
#[derive(Clone, Copy)]
pub(crate) struct Read<'a> {
    held: Holding<'a>,
    /// Whether it is all the elements of a repeated field.
    pub array: bool,
}

impl<'a> Read<'a> {
    pub fn attr(&self) -> &'a Attr {
        self.held.attr
    }

    pub(super) fn held(&self) -> Holding<'a> {
        self.held
    }
}

/// A field that holds a number, by its place among those of the run, and
/// which of its numbers for an array of numbers that is one field.
pub(crate) type Leaf = (usize, Option<usize>);

/// Fields, each with the number that it has to be, and in which base for a
/// text that says it in digits.
pub(crate) type Numbers = Vec<(Leaf, i128, Option<u32>)>;

/// Why an expression cannot be turned round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unturned {
    /// It names no field that may change.
    Fixed,
    /// It does with a field what cannot be undone, or no field can say the
    /// number.
    OneWay,
}

/// What an expression that only leads somewhere leads to.
enum Leads<'a> {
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

/// Turning one expression round.
struct Aim<'s> {
    settled: &'s dyn Fn(Leaf) -> bool,
    /// Each way that was found to have the number that is wanted.
    ways: Vec<Numbers>,
    one_way: bool,
}

impl<'a> Values<'a, Spans<'a>> {
    /// How each field of the run was read, in their order: nothing for what
    /// no type of the description holds, as the pieces of a text.
    pub(crate) fn all_read(&self) -> Vec<Option<Read<'a>>> {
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
                    let ty = self.structures.borrow().get(&by).map(|one| one.ty);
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
                // One whose type is not known holds fields of none.
                let _ = self.settle(|| self.open(at, held, ty));
            }
            reads[index] = Some(Read { held, array });
        }
        reads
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
        match read.array {
            true => Some(self.source().range(at)),
            false => super::streams::taken_from(self.source(), at, read.held.attr),
        }
    }

    /// How many elements a repeated field has.
    pub(crate) fn elements(&self, index: usize) -> usize {
        self.source().elements_of(index as At + 1)
    }

    /// Whether a field is a number, which is as long as it is whatever size
    /// is said of it.
    pub(crate) fn is_number(&self, index: usize) -> bool {
        let field = self.source().field(index as At + 1);
        field.is_some_and(|field| matches!(field.reading, Reading::Number(_)))
    }

    /// Where an expression of the attribute of a field stands.
    fn beside_field(&self, index: usize, read: &Read<'a>) -> Place {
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
        if read.held.index.is_some() {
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

    /// The whole number that an expression of the attribute of a field is
    /// worth, or nothing when it is none, or cannot be worked out.
    pub(crate) fn number_of(&self, index: usize, read: &Read<'a>, expr: &'a Expr) -> Option<i128> {
        self.whole_number(expr, self.beside_field(index, read))
    }

    fn whole_number(&self, expr: &'a Expr, at: Place) -> Option<i128> {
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
    /// to be other numbers, all together. `settled` says which fields may
    /// not change. There is one way at least.
    pub(crate) fn turn(
        &self,
        index: usize,
        read: &Read<'a>,
        expr: &'a Expr,
        wanted: i128,
        settled: &dyn Fn(Leaf) -> bool,
    ) -> Result<Vec<Numbers>, Unturned> {
        let mut aim = Aim {
            settled,
            ways: Vec::new(),
            one_way: false,
        };
        let at = self.beside_field(index, read);
        self.aim(expr, at, Some(wanted), &mut aim, FAR);
        match (aim.ways.is_empty(), aim.one_way) {
            (false, _) => Ok(aim.ways),
            (true, true) => Err(Unturned::OneWay),
            (true, false) => Err(Unturned::Fixed),
        }
    }

    fn aim(&self, expr: &'a Expr, at: Place, wanted: Option<i128>, aim: &mut Aim<'_>, far: usize) {
        let (Some(wanted), Some(far)) = (wanted, far.checked_sub(1)) else {
            // Whatever is in it: a number alone has nothing to undo.
            aim.one_way |= !expr.parts().is_empty() || matches!(expr, Expr::Name(_));
            return;
        };
        match self.leads(expr, at) {
            Leads::Leaf(at, leaf) => return aim.leaf(leaf, wanted, self.width(at)),
            Leads::Digits(leaf, base) => return aim.text(leaf, wanted, base),
            Leads::Expr(expr, at) => return self.aim(expr, at, Some(wanted), aim, far),
            Leads::Nowhere => return,
            Leads::Computes => {}
        }
        match expr {
            Expr::Unary(UnOp::Neg, inner) => self.aim(inner, at, wanted.checked_neg(), aim, far),
            Expr::Binary(op, left, right) => {
                let mut digits = Vec::new();
                if self.digits(expr, at, 0, &mut digits, far).is_some() && apart(&mut digits) {
                    return aim.digits(&digits, wanted);
                }
                let of_left = self.whole_number(right, at);
                let of_left = of_left.and_then(|right| left_of(*op, right, wanted));
                let of_right = self.whole_number(left, at);
                let of_right = of_right.and_then(|left| right_of(*op, left, wanted));
                self.aim(left, at, of_left, aim, far);
                self.aim(right, at, of_right, aim, far);
            }
            _ => aim.one_way |= !expr.parts().is_empty(),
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
        to: &mut Vec<(Leaf, u32, u32)>,
        far: usize,
    ) -> Option<()> {
        let far = far.checked_sub(1)?;
        match self.leads(expr, at) {
            Leads::Leaf(at, leaf) => {
                to.push((leaf, shift, self.width(at)?));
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

    /// Where an expression leads when it only names something.
    fn leads(&self, expr: &'a Expr, at: Place) -> Leads<'a> {
        match expr {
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
        let Some(one) = self.structures.borrow().get(&at).copied() else {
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
fn apart(digits: &mut [(Leaf, u32, u32)]) -> bool {
    digits.sort_by_key(|(_, shift, _)| *shift);
    let follows = |pair: &[(Leaf, u32, u32)]| pair[0].1 + pair[0].2 <= pair[1].1;
    digits.len() > 1 && digits.windows(2).all(follows)
}

impl Aim<'_> {
    /// A field that is to be a number, in so many bits.
    fn leaf(&mut self, leaf: Leaf, wanted: i128, width: Option<u32>) {
        if (self.settled)(leaf) {
            return;
        }
        let fits = width.is_none_or(|width| wanted >= 0 && wanted >> width == 0);
        match fits {
            true => self.ways.push(vec![(leaf, wanted, None)]),
            false => self.one_way = true,
        }
    }

    /// A text that is to say a number.
    fn text(&mut self, leaf: Leaf, wanted: i128, base: u32) {
        match ((self.settled)(leaf), wanted < 0) {
            (true, _) => {}
            (false, true) => self.one_way = true,
            (false, false) => self.ways.push(vec![(leaf, wanted, Some(base))]),
        }
    }

    /// Fields that are side by side in a number.
    fn digits(&mut self, digits: &[(Leaf, u32, u32)], wanted: i128) {
        let mut left = wanted;
        let mut numbers = Vec::new();
        for (leaf, shift, width) in digits {
            let number = wanted >> shift & ((1i128 << width) - 1);
            left -= number << shift;
            numbers.push((*leaf, number, None));
        }
        if numbers.iter().any(|(field, ..)| (self.settled)(*field)) {
            return;
        }
        match left {
            0 => self.ways.push(numbers),
            _ => self.one_way = true,
        }
    }
}

/// What the left side is for the whole to be `wanted`: nothing when no
/// number, or more than one, does it.
fn left_of(op: BinOp, right: i128, wanted: i128) -> Option<i128> {
    match op {
        BinOp::Add => wanted.checked_sub(right),
        BinOp::Sub => wanted.checked_add(right),
        BinOp::Mul => divided(wanted, right),
        BinOp::BitXor => Some(wanted ^ right),
        BinOp::Shl => {
            let one = 1i128.checked_shl(u32::try_from(right).ok()?)?;
            divided(wanted, one)
        }
        _ => None,
    }
}

/// The same of the right side.
fn right_of(op: BinOp, left: i128, wanted: i128) -> Option<i128> {
    match op {
        BinOp::Add => wanted.checked_sub(left),
        BinOp::Sub => left.checked_sub(wanted),
        BinOp::Mul => divided(wanted, left),
        BinOp::BitXor => Some(wanted ^ left),
        _ => None,
    }
}

fn divided(whole: i128, by: i128) -> Option<i128> {
    (whole.checked_rem(by)? == 0).then(|| whole / by)
}
