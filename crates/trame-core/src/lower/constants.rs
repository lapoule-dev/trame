//! The constants that bytes and strings are compared with: the number of
//! each, which one a field is, and what is looked for in the bytes ahead to
//! know it.

use std::collections::BTreeSet;

use crate::encoding::Encoding;
use crate::expr::{BinOp, Expr};
use crate::model::{Attr, Extent, Terminator, Valid, What};
use crate::plan::build::{ahead, bytes, choice, end, lit, not, num, seq, set, skip, slot, sub};
use crate::plan::{ByteSet, Num, Op};

use super::bytes::{cut, unit};
use super::fields::sort;
use super::paths::WHICH;
use super::scope::{It, Scope};
use super::{Cut, Ender, Lowerer};

/// In how many ways a constant string is written in the encoding of a
/// field, at most: a plan looks for each.
pub const MAX_WRITINGS: usize = 64;

/// Bytes or a string written in a description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Fixed {
    Bytes(Vec<u8>),
    Text(String),
}

impl Fixed {
    /// A string, or a list of numbers that are each a byte.
    pub(super) fn of(expr: &Expr) -> Option<Fixed> {
        let byte = |item: &Expr| match item {
            Expr::Int(value) => u8::try_from(*value).ok(),
            _ => None,
        };
        match expr {
            Expr::Str(text) => Some(Fixed::Text(text.clone())),
            // Nothing says what an empty list is a list of.
            Expr::Array(items) if !items.is_empty() => {
                Some(Fixed::Bytes(items.iter().map(byte).collect::<Option<_>>()?))
            }
            // Seen as bytes, one is bytes, and so is an empty one.
            Expr::Cast(list, written) if written == "bytes" => match &**list {
                Expr::Array(items) if items.is_empty() => Some(Fixed::Bytes(Vec::new())),
                Expr::Array(_) => Fixed::of(list),
                _ => None,
            },
            _ => None,
        }
    }

    /// What it is, as [`sort`] says it of a field.
    pub(super) fn sort(&self) -> &'static str {
        match self {
            Fixed::Bytes(_) => "bytes",
            Fixed::Text(_) => "a string",
        }
    }
}

impl Lowerer<'_> {
    /// The number of a constant: the same wherever it is compared.
    pub(super) fn number_of(&mut self, fixed: Fixed) -> i64 {
        let known = self.constants.iter().position(|known| *known == fixed);
        let place = known.unwrap_or_else(|| {
            self.constants.push(fixed);
            self.constants.len() - 1
        });
        place as i64 + 1
    }

    /// Which of these constants a value is, or 0. It may also be the number
    /// of another constant that the value is compared with elsewhere.
    pub(super) fn which(&mut self, scope: &mut Scope, value: &Expr, among: BTreeSet<i64>) -> Num {
        // It may be asked in the condition of another value that is asked so.
        let around = std::mem::replace(&mut scope.among, among);
        let which = Expr::Member(Box::new(value.clone()), WHICH.into());
        let which = self.num(scope, &which);
        scope.among = around;
        which
    }

    /// The constants that a value a type takes or gives back may be.
    pub(super) fn among_of(&self, ty: usize, value: &Expr) -> BTreeSet<i64> {
        let among = self.among.get(&(ty, value.to_string()));
        among.cloned().unwrap_or_default()
    }

    /// Hands on to a type the constants that a value it takes or gives back
    /// may be.
    pub(super) fn hand_on(&mut self, scope: &Scope, ty: usize, value: &Expr) {
        let known = self.among.entry((ty, value.to_string())).or_default();
        for number in &scope.among {
            if known.insert(*number) {
                self.changed = true;
            }
        }
    }

    /// Which constant a field of this type is, by its name, or the refusal
    /// of what cannot be compared with a constant. Nothing for a name that
    /// is not one of a field, of a parameter or of the language.
    pub(super) fn which_field(&mut self, scope: &mut Scope, name: &str) -> Option<Num> {
        let ty = self.nodes[scope.ty].ty;
        let index = match name {
            "_" if !matches!(scope.it, It::Nothing) => scope.place(),
            "_index" | "_sizeof" => return Some(self.unlike(scope, "a number")),
            name if name.starts_with('_') => return Some(self.name(scope, name)),
            _ => {
                if ty.params.iter().any(|param| param.id == name) {
                    return Some(self.which_handed(scope, name));
                }
                let is = |attr: &Attr| attr.id.as_deref() == Some(name);
                let instance = self.instance_at(scope.ty, name);
                let index = ty.seq.iter().position(is).or(instance)?;
                if self.attr_at(scope.ty, index).repeat.is_some() {
                    return Some(self.unlike(scope, "an array"));
                }
                if instance.is_some() {
                    self.reach(scope, index - ty.seq.len());
                } else if index >= scope.known() {
                    return Some(self.bad(scope, "expr/field that is not read yet"));
                }
                index
            }
        };
        let sort = sort(&self.attr_at(scope.ty, index).what).unwrap_or("a number");
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != sort;
        if scope.among.iter().any(unlike) {
            return Some(self.unlike(scope, sort));
        }
        let known = self.compared.entry((scope.ty, index)).or_default();
        for number in &scope.among {
            if known.insert(*number) {
                self.changed = true;
            }
        }
        Some(scope.which.get(&index).map_or(num(0), |kept| slot(*kept)))
    }

    /// Refuses to compare something with constants of another sort.
    pub(super) fn unlike(&mut self, scope: &Scope, sort: &str) -> Num {
        let first = scope.among.first().expect("compared with a constant");
        let with = self.constants[*first as usize - 1].sort();
        self.bad(scope, format!("expr/{sort} compared with {with}"))
    }

    /// An operation on two values when one of them is bytes or a string:
    /// nothing when none is known to be, or for what is left to refuse as
    /// a number.
    pub(super) fn on_text(
        &mut self,
        scope: &mut Scope,
        op: BinOp,
        a: &Expr,
        b: &Expr,
    ) -> Option<Num> {
        if let BinOp::Eq | BinOp::Ne = op {
            let (value, fixed) = match (Fixed::of(a), Fixed::of(b)) {
                (Some(_), Some(_)) => return None,
                (Some(fixed), None) => (b, Some(fixed)),
                (None, fixed) => (a, fixed),
            };
            if let Some(fixed) = fixed {
                let number = self.number_of(fixed);
                let which = self.which(scope, value, BTreeSet::from([number]));
                return Some(match op {
                    BinOp::Eq => which.is(number),
                    _ => which.is_not(number),
                });
            }
        }
        let sort = self.text_of(scope, a).or_else(|| self.text_of(scope, b))?;
        let construct = match op {
            BinOp::Eq | BinOp::Ne => format!("expr/{sort} compared with no constant"),
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => format!("expr/order of {sort}"),
            BinOp::Add => format!("expr/{sort} joined to another"),
            _ => return None,
        };
        Some(self.bad(scope, construct))
    }

    /// Whether something is looked for in the bytes ahead of a field of
    /// bytes or a string.
    fn looks_ahead(&self, scope: &Scope, attr: &Attr) -> bool {
        let ranged = |valid: &Valid| valid.min.is_some() || valid.max.is_some();
        let checked = |valid: &Valid| valid.eq.is_some() || !valid.any_of.is_empty();
        let checked = |valid: &Valid| checked(valid) || ranged(valid);
        self.compared.contains_key(&(scope.ty, scope.place()))
            || attr.valid.as_ref().is_some_and(checked)
    }

    /// What is looked for in the bytes ahead of a field of bytes or a
    /// string, `what` being what it reads or the type of a choice that it is
    /// read as: what it must be, then which constant it is. What it must be
    /// that no constant says is looked for after it ([`Lowerer::valid_of`]).
    pub(super) fn recognised(&mut self, scope: &mut Scope, attr: &Attr, what: &What) -> Vec<Op> {
        if !self.looks_ahead(scope, attr) {
            return Vec::new();
        }
        let zero_ended = matches!(
            what,
            What::Str {
                zero_ended: true,
                ..
            }
        );
        // The encoding of a string: its own, or that of its type.
        let encoding = match what {
            What::Str { encoding, .. } => encoding.clone().or_else(|| self.encoding(scope.ty)),
            _ => None,
        };
        let unit = unit(encoding.as_deref(), zero_ended);
        let (len, cut) = match (what, &attr.extent) {
            (What::Magic(fixed), _) => (num(fixed.len() as i64), Cut::default()),
            (_, Some(extent @ Extent::Sized { size, .. })) => {
                (self.size(scope, size), cut(extent, zero_ended, unit))
            }
            (_, Some(extent)) => (Num::Left, cut(extent, zero_ended, unit)),
            // Only a zero can end it: anything else is refused where it is
            // read.
            (_, None) => {
                let ender = Extent::Terminated(Terminator::new(0));
                (Num::Left, cut(&ender, zero_ended, unit))
            }
        };
        self.recognised_in(scope, attr, encoding.as_deref(), (len, cut))
    }

    /// The same of bytes that are decoded before they are read, or of a
    /// string that they decode to, looked for in the stream that they are.
    pub(super) fn recognised_decoded(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        encoding: Option<&str>,
        cut: Cut,
    ) -> Vec<Op> {
        match self.looks_ahead(scope, attr) {
            true => self.recognised_in(scope, attr, encoding, (Num::Left, cut)),
            false => Vec::new(),
        }
    }

    /// The same of what the next `len` bytes hold, once `cut` is taken off
    /// their end, a string being in this encoding.
    fn recognised_in(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        encoding: Option<&str>,
        (len, cut): (Num, Cut),
    ) -> Vec<Op> {
        let sort = sort(&attr.what).unwrap_or_default();
        let mut ops = Vec::new();
        scope.flush(&mut ops);
        if let Some(valid) = &attr.valid {
            let any = Some(&valid.any_of[..]).filter(|any| !any.is_empty());
            let eq = valid.eq.as_ref().map(std::slice::from_ref);
            for allowed in [eq, any].into_iter().flatten() {
                let Some(fixed) = all_fixed(sort, allowed) else {
                    continue;
                };
                let is = |fixed: &Fixed| self.is_fixed(scope, encoding, &cut, fixed);
                let found: Vec<Op> = fixed.iter().filter_map(is).collect();
                ops.push(ahead(sub(len.clone(), choice(found))));
            }
            ops.extend(self.within(scope, valid, (sort, encoding), &len, &cut));
        }
        let compared = self.compared.get(&(scope.ty, scope.place())).cloned();
        if let Some(compared) = compared {
            let next = scope.which.get(&scope.place()).copied();
            let kept = next.unwrap_or_else(|| scope.take());
            scope.which.insert(scope.place(), kept);
            let mut found = Vec::new();
            for number in compared {
                let fixed = self.constants[number as usize - 1].clone();
                let is = self.is_fixed(scope, encoding, &cut, &fixed);
                found.extend(is.map(|is| seq([is, set(kept, number)])));
            }
            found.push(seq([skip(Num::Left), set(kept, 0)]));
            ops.push(ahead(sub(len, choice(found))));
        }
        ops
    }

    /// Matches a view that holds the bytes of a field when its value is
    /// this constant, a string being in this encoding. Nothing when it
    /// never is, or when the constant is refused.
    fn is_fixed(
        &mut self,
        scope: &Scope,
        encoding: Option<&str>,
        cut: &Cut,
        fixed: &Fixed,
    ) -> Option<Op> {
        let written = match fixed {
            Fixed::Bytes(bytes) => vec![bytes.clone()],
            Fixed::Text(text) => match writings(text, encoding) {
                Ok(written) => written,
                Err(construct) => {
                    self.refuse(scope, construct);
                    return None;
                }
            },
        };
        let mut ways: Vec<Op> = written
            .iter()
            .filter_map(|way| is_value(way, cut))
            .collect();
        match ways.len() {
            0 | 1 => ways.pop(),
            _ => Some(choice(ways)),
        }
    }
}

/// The constants that these expressions are, when all of them are
/// constants of this sort.
pub(super) fn all_fixed(sort: &str, exprs: &[Expr]) -> Option<Vec<Fixed>> {
    let fixed = |expr| Fixed::of(expr).filter(|fixed| fixed.sort() == sort);
    exprs.iter().map(fixed).collect()
}

/// Matches a view that holds the bytes of a field when its value, once
/// `cut` is taken off its end, is these bytes. Nothing when it never is.
fn is_value(fixed: &[u8], cut: &Cut) -> Option<Op> {
    // A terminator as its bytes, and where the constant holds one: at
    // a multiple of its width, as in the field.
    let width = |ender: Ender| usize::from(ender.width);
    let one = |ender: Ender| vec![ender.byte; width(ender)];
    let ends = |ender: Ender| {
        let mut units = fixed.chunks_exact(width(ender));
        let at = units.position(|unit| unit == one(ender))?;
        Some(at * width(ender))
    };
    let at = cut.terminator.and_then(ends);
    let mut rest = Vec::new();
    // No terminator in the field: the value goes up to the padding, or
    // to the end. Padding that makes a terminator would end the value.
    let last = fixed.last().copied();
    if at.is_none() && (cut.pad.is_none() || last != cut.pad) {
        let pad = cut.pad.map(|pad| bytes(ByteSet::of(&[pad])));
        let ender = cut.terminator.filter(|ender| cut.pad == Some(ender.byte));
        let none = ender.map(|ender| not(lit(&one(ender))));
        let mut tail: Vec<Op> = none.into_iter().chain(pad).collect();
        tail.push(end());
        rest.push(Op::Seq(tail));
    }
    match (cut.terminator, at) {
        // The value stops before a terminator.
        (Some(ender), None) if !ender.included => {
            rest.push(seq([lit(&one(ender)), skip(Num::Left)]));
        }
        // The value stops after one, whatever follows it: padding is
        // not looked for once a terminator is found.
        (Some(ender), Some(at)) if ender.included && at + width(ender) == fixed.len() => {
            rest.push(skip(Num::Left));
        }
        _ => {}
    }
    (!rest.is_empty()).then(|| seq([lit(fixed), choice(rest)]))
}

/// The bytes of a constant string in the encoding of a field, as
/// [`Encoding::encode`] gives them, or why it is not compared: a decoder
/// gives the constant for these bytes and for no others.
pub(super) fn encoded(text: &str, encoding: Option<&str>) -> Result<Vec<u8>, String> {
    let written = writings(text, encoding)?;
    match &written[..] {
        [] => Err("encoding/cannot write a constant".into()),
        [only] => Ok(only.clone()),
        _ => Err("encoding/a constant written in more than one way".into()),
    }
}

/// All the bytes that are a constant string in the encoding of a field, as
/// [`Encoding::writings`] gives them, or why it is not compared. None when
/// the encoding cannot write it: no string that is read is the constant.
/// Bytes that are no text are no constant either, not even the character
/// that some decoders put in their place.
pub(super) fn writings(text: &str, encoding: Option<&str>) -> Result<Vec<Vec<u8>>, String> {
    let Some(name) = encoding else {
        return Err("encoding/none for a string that is compared".into());
    };
    let encoding = Encoding::named(name).ok_or_else(|| format!("encoding/{name}"))?;
    encoding
        .writings(text, MAX_WRITINGS)
        .ok_or_else(|| format!("encoding/a constant written in more than {MAX_WRITINGS} ways"))
}
