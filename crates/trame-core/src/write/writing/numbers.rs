//! The numbers that expressions are, worked out from what was given.

use super::*;
use crate::typing;

fn address(of: &Enum) -> usize {
    std::ptr::from_ref(of) as usize
}

impl<'a> Making<'_, 'a> {
    /// The field at a place of a type, or the instance that is read there.
    fn attr(&self, ty: usize, place: usize) -> Option<&'a Attr> {
        let of = self.ty(ty);
        match place.checked_sub(of.seq.len()) {
            None => of.seq.get(place),
            Some(index) => match &of.instances.get(index)?.body {
                InstanceBody::Read { attr, .. } => Some(attr),
                InstanceBody::Value { .. } => None,
            },
        }
    }

    /// What one element of a field is, as a number.
    fn number_of(&self, ty: usize, attr: &'a Attr) -> Option<Is> {
        if let Some(path) = &attr.enum_name {
            if matches!(attr.what, What::Bits { width: 1, .. }) {
                return None;
            }
            return Some(Is::Enum(address(self.tree.find_enum(ty, path)?)));
        }
        match &attr.what {
            What::Bits { width: 1, .. } => Some(Is::Bool),
            What::Bits { .. } => Some(Is::Int),
            What::Number(Number::Exact(prim)) if prim.kind() != Kind::Float => Some(Is::Int),
            What::Number(Number::Default { kind, .. }) if *kind != Kind::Float => Some(Is::Int),
            // A number whatever is chosen, when one is given.
            What::Switch(choice) => {
                let is = |what: &What| match what {
                    What::Number(Number::Exact(prim)) => prim.kind() != Kind::Float,
                    What::Number(Number::Default { kind, .. }) => *kind != Kind::Float,
                    _ => false,
                };
                (choice.cases.iter().all(|(_, what)| is(what))).then_some(Is::Int)
            }
            _ => None,
        }
    }
}

impl<'a> Draft<'_, '_, 'a> {
    pub(super) fn kind(&self, kind: &typing::Kind<'a>) -> Option<Is> {
        Some(match kind {
            typing::Kind::Int => Is::Int,
            typing::Kind::Bool => Is::Bool,
            typing::Kind::Enum(of) => Is::Enum(address(of)),
            _ => return None,
        })
    }

    /// An expression that is a truth.
    pub(super) fn truth(&mut self, expr: &'a Expr, is_many: bool) -> Option<Num> {
        let (num, is) = self.num(expr, is_many)?;
        (is == Is::Bool).then_some(num)
    }

    /// An expression that is a whole number.
    pub(super) fn whole(&mut self, expr: &'a Expr, is_many: bool) -> Option<Num> {
        let (num, is) = self.num(expr, is_many)?;
        (is != Is::Bool).then_some(num)
    }

    pub(super) fn num(&mut self, expr: &'a Expr, is_many: bool) -> Option<(Num, Is)> {
        let mut said = Said {
            ty: self.ty,
            way: Way::default(),
            is_many,
            is_instance: false,
            steps: 0,
            draft: self,
        };
        said.num(expr, 0)
    }

    /// The place of a text, when the expression is one that was given, or
    /// bytes that are one in ASCII.
    pub(super) fn text(&mut self, expr: &'a Expr) -> Option<(Way, usize, bool)> {
        let mut said = Said {
            ty: self.ty,
            way: Way::default(),
            is_many: false,
            is_instance: false,
            steps: 0,
            draft: self,
        };
        said.text(expr, 0)
    }
}

/// An expression of a type, seen from the structure that is written.
struct Said<'d, 'm, 't, 'a> {
    /// The type that says it, and the way to its structure.
    ty: usize,
    way: Way,
    /// Whether it stands in an element.
    is_many: bool,
    /// Whether it is that of an instance. It is worked out once, when it is
    /// first asked for: where the stream stood then is not known here.
    is_instance: bool,
    steps: usize,
    draft: &'d mut Draft<'m, 't, 'a>,
}

impl<'a> Said<'_, '_, '_, 'a> {
    fn hop(&mut self, way: &Way, hop: impl FnOnce(usize) -> Hop, to: usize) -> Way {
        let number = numbered(&mut self.draft.types, to);
        let mut way = way.clone();
        way.0.push(hop(number));
        way
    }

    /// The structure that an expression is, when its type is known.
    fn structure(&mut self, expr: &'a Expr, deep: usize) -> Option<(Way, usize)> {
        self.steps += 1;
        if deep > DEEP || self.steps > MOST {
            return None;
        }
        let nodes = self.draft.of.tree.nodes();
        match expr {
            Expr::Name(name) if name == "_root" => {
                let root = self.draft.of.tree.roots()[nodes[self.ty].file];
                let way = self.way.clone();
                Some((self.hop(&way, Hop::Root, root), root))
            }
            Expr::Name(name) if name == "_parent" => {
                let (way, ty) = (self.way.clone(), self.ty);
                self.parent(way, ty)
            }
            Expr::Member(base, name) if name == "_parent" => {
                let (way, ty) = self.structure(base, deep + 1)?;
                self.parent(way, ty)
            }
            Expr::Member(base, name) if name == "_root" => {
                let (way, ty) = self.structure(base, deep + 1)?;
                let root = self.draft.of.tree.roots()[nodes[ty].file];
                Some((self.hop(&way, Hop::Root, root), root))
            }
            Expr::Cast(base, to) => {
                let path: Vec<String> = to.split("::").map(str::to_string).collect();
                let to = self.draft.of.named(self.ty, &path)?;
                if let Expr::Name(name) = &**base
                    && name == "_parent"
                {
                    let way = self.way.clone();
                    return Some((self.hop(&way, Hop::Parent, to), to));
                }
                let (way, ty, place) = self.given(base, deep + 1)?;
                let attr = self.draft.of.attr(ty, place)?;
                let is_held = matches!(attr.what, What::User { .. } | What::Switch(_));
                (is_held && attr.repeat.is_none())
                    .then(|| (self.hop(&way, |to| Hop::Field(place, to), to), to))
            }
            Expr::Index(base, index) => {
                let (way, ty, place) = self.given(base, deep + 1)?;
                let attr = self.draft.of.attr(ty, place)?;
                let What::User { path, .. } = &attr.what else {
                    return None;
                };
                attr.repeat.as_ref()?;
                let to = self.draft.of.named(ty, path)?;
                let (index, is) = self.num(index, deep + 1)?;
                (is == Is::Int).then(|| {
                    let hop = |to| Hop::Element(place, Box::new(index), to);
                    (self.hop(&way, hop, to), to)
                })
            }
            expr => {
                let Some((way, ty, place)) = self.given(expr, deep + 1) else {
                    return self
                        .through(expr, deep + 1, |said, expr| said.structure(expr, deep + 1));
                };
                let attr = self.draft.of.attr(ty, place)?;
                let What::User { path, .. } = &attr.what else {
                    return None;
                };
                if attr.repeat.is_some() {
                    return None;
                }
                let to = self.draft.of.named(ty, path)?;
                Some((self.hop(&way, |to| Hop::Field(place, to), to), to))
            }
        }
    }

    /// Works something out of what an instance that is computed is, where
    /// it stands, when an expression names one.
    fn through<T>(
        &mut self,
        expr: &'a Expr,
        deep: usize,
        with: impl FnOnce(&mut Self, &'a Expr) -> Option<T>,
    ) -> Option<T> {
        let (way, ty, name) = self.named(expr, deep)?;
        let of = self.draft.of;
        let Member::Value(index) = of.tables[ty].get(name)? else {
            return None;
        };
        let InstanceBody::Value {
            value,
            cond: None,
            enum_name: None,
            ..
        } = &of.ty(ty).instances[index].body
        else {
            return None;
        };
        self.inside(way, ty, |said| with(said, value))
    }

    /// Works something out where an instance of the structure at the end of a
    /// way stands.
    fn inside<T>(&mut self, way: Way, ty: usize, with: impl FnOnce(&mut Self) -> T) -> T {
        let here = (
            std::mem::replace(&mut self.way, way),
            std::mem::replace(&mut self.ty, ty),
            std::mem::replace(&mut self.is_many, false),
            std::mem::replace(&mut self.is_instance, true),
        );
        let found = with(self);
        (self.way, self.ty, self.is_many, self.is_instance) = here;
        found
    }

    /// The place of a text, as [`Draft::text`].
    fn text(&mut self, expr: &'a Expr, deep: usize) -> Option<(Way, usize, bool)> {
        if deep > DEEP {
            return None;
        }
        let (base, is_ascii) = match expr {
            Expr::Call(base, name, args) if name == "to_s" => {
                let encoding = match &args[..] {
                    [Expr::Str(name)] => Encoding::named(name),
                    _ => None,
                };
                matches!(encoding, Some(Encoding::Ascii | Encoding::Utf8)).then_some(())?;
                (&**base, true)
            }
            expr => (expr, false),
        };
        let Some((way, ty, place)) = self.given(base, deep + 1) else {
            // What is computed is the text already.
            return match is_ascii {
                true => None,
                false => self.through(expr, deep, |said, expr| said.text(expr, deep + 1)),
            };
        };
        let attr = self.draft.of.attr(ty, place)?;
        let is_one = match &attr.what {
            What::Str { .. } => !is_ascii,
            What::Bytes => is_ascii,
            _ => false,
        };
        (is_one && attr.repeat.is_none()).then_some((way, place, is_ascii))
    }

    fn parent(&mut self, way: Way, ty: usize) -> Option<(Way, usize)> {
        static PARENT: std::sync::LazyLock<Expr> =
            std::sync::LazyLock::new(|| Expr::Name("_parent".into()));
        let typing = &self.draft.of.typing;
        let kind = typing.kind(&typing::Scope::of(ty), &PARENT).ok()?;
        let typing::Kind::Struct(to) = kind else {
            return None;
        };
        Some((self.hop(&way, Hop::Parent, to), to))
    }

    /// The name that an expression is, of the structure at the end of a way.
    fn named(&mut self, expr: &'a Expr, deep: usize) -> Option<(Way, usize, &'a str)> {
        self.steps += 1;
        if deep > DEEP || self.steps > MOST {
            return None;
        }
        match expr {
            Expr::Name(name) => Some((self.way.clone(), self.ty, name)),
            Expr::Member(base, name) => {
                let (way, ty) = self.structure(base, deep + 1)?;
                Some((way, ty, name))
            }
            _ => None,
        }
    }

    /// The field that an expression is, of the structure at the end of a way:
    /// its type and its place there.
    fn given(&mut self, expr: &'a Expr, deep: usize) -> Option<(Way, usize, usize)> {
        let (way, ty, name) = self.named(expr, deep)?;
        match self.draft.of.tables[ty].get(name)? {
            Member::Field(place) => Some((way, ty, place)),
            _ => None,
        }
    }

    fn of(&mut self, expr: &'a Expr, is: Is, deep: usize) -> Option<Box<Num>> {
        let (num, found) = self.num(expr, deep)?;
        (found == is).then(|| Box::new(num))
    }

    fn num(&mut self, expr: &'a Expr, deep: usize) -> Option<(Num, Is)> {
        self.steps += 1;
        if deep > DEEP || self.steps > MOST {
            return None;
        }
        let deep = deep + 1;
        Some(match expr {
            Expr::Int(number) => (Num::Known(i64::try_from(*number).ok()?), Is::Int),
            Expr::Bool(truth) => (Num::Known(i64::from(*truth)), Is::Bool),
            Expr::EnumLit { path, label } => {
                let found = self.draft.of.tree.find_enum(self.ty, path)?;
                let (value, _) = found.values.iter().find(|(_, name)| name == label)?;
                (
                    Num::Known(i64::try_from(*value).ok()?),
                    Is::Enum(address(found)),
                )
            }
            Expr::Name(name) if name == "_index" => {
                // That of the element that is written, and of no other.
                if !self.is_many || !self.way.0.is_empty() {
                    return None;
                }
                (Num::Index, Is::Int)
            }
            Expr::Unary(op, of) => {
                let (num, is) = self.num(of, deep)?;
                match (op, is, num) {
                    (UnOp::Neg, Is::Int, Num::Known(number)) => {
                        (Num::Known(number.checked_neg()?), is)
                    }
                    (UnOp::Neg, Is::Int, num) => (Num::Negative(num.into()), is),
                    (UnOp::BitNot, Is::Int, num) => (Num::Inverted(num.into()), is),
                    (UnOp::Not, Is::Bool, num) => (Num::Not(num.into()), is),
                    _ => return None,
                }
            }
            Expr::Binary(op @ (BinOp::And | BinOp::Or), a, b) => {
                let both = Box::new([*self.of(a, Is::Bool, deep)?, *self.of(b, Is::Bool, deep)?]);
                let num = match op {
                    BinOp::And => Num::And(both),
                    _ => Num::Or(both),
                };
                (num, Is::Bool)
            }
            Expr::Binary(op, a, b) => self.binary(*op, a, b, deep)?,
            Expr::Ternary(cond, a, b) => {
                let cond = *self.of(cond, Is::Bool, deep)?;
                let ((a, is), (b, other)) = (self.num(a, deep)?, self.num(b, deep)?);
                if is != other {
                    return None;
                }
                (Num::If(Box::new([cond, a, b])), is)
            }
            Expr::Member(base, name) => match (&**base, name.as_str()) {
                (base, "_sizeof") => {
                    let bits = self.draft.of.sizes.of(self.ty, None, base)?;
                    (known(bytes_for(bits))?, Is::Int)
                }
                (Expr::Name(io), "pos" | "eof") if io == "_io" && self.is_instance => {
                    return None;
                }
                (Expr::Name(io), "pos" | "size" | "eof")
                    if io == "_io" && self.way.0.is_empty() =>
                {
                    match name.as_str() {
                        "pos" => (Num::At, Is::Int),
                        "size" => (Num::Size, Is::Int),
                        _ => {
                            let both = Box::new([Num::At, Num::Size]);
                            (Num::Two(Do::Ge, both), Is::Bool)
                        }
                    }
                }
                (base, "to_i") => match self.text(base, deep) {
                    Some((way, place, false)) => (Num::Digits(way, place, 10), Is::Int),
                    Some((_, _, true)) => return None,
                    None => match self.num(base, deep)? {
                        (num, Is::Enum(_) | Is::Bool) => (num, Is::Int),
                        _ => return None,
                    },
                },
                (base, "size" | "length") => {
                    let (way, ty, place) = self.given(base, deep)?;
                    let attr = self.draft.of.attr(ty, place)?;
                    match (&attr.repeat, &attr.what) {
                        (Some(_), _) => (Num::Count(way, place), Is::Int),
                        (None, What::Bytes) => (Num::Long(way, place), Is::Int),
                        _ => return None,
                    }
                }
                (base, _) => {
                    let (way, ty) = self.structure(base, deep)?;
                    self.member(way, ty, name, deep)?
                }
            },
            Expr::Call(base, name, args) if name == "to_i" => {
                let &[Expr::Int(radix @ 2..=36)] = &args[..] else {
                    return None;
                };
                match self.text(base, deep)? {
                    (way, place, false) => (Num::Digits(way, place, radix as u32), Is::Int),
                    _ => return None,
                }
            }
            Expr::SizeOf { ty, bits: is_bits } => {
                let bits = self.draft.of.sizes.of_name(self.ty, ty)?;
                let size = if *is_bits { bits } else { bytes_for(bits) };
                (known(size)?, Is::Int)
            }
            Expr::Cast(base, to) => {
                let to = Prim::from_name(to).or_else(|| Prim::from_name(&format!("{to}le")))?;
                let (num, _) = self.num(base, deep)?;
                let bits = 8 * to.size() as u32;
                let (least, most) = match to.kind() {
                    Kind::Float => return None,
                    // It is the one of as many bits: one that leaves 64 bits
                    // with a sign is not worked out here.
                    Kind::Unsigned if bits == 64 => (0, i64::MAX),
                    Kind::Signed if bits == 64 => (i64::MIN, i64::MAX),
                    Kind::Unsigned => (0, (1 << bits) - 1),
                    Kind::Signed => (-1 << (bits - 1), (1 << (bits - 1)) - 1),
                };
                (Num::Among(num.into(), least, most), Is::Int)
            }
            Expr::Name(name) if name == "_sizeof" => {
                let bits = self.draft.of.sizes.of_type(self.ty)?;
                (known(bytes_for(bits))?, Is::Int)
            }
            Expr::Name(name) => self.member(self.way.clone(), self.ty, name, deep)?,
            Expr::Index(base, index) => {
                let (way, ty, place) = self.given(base, deep)?;
                let attr = self.draft.of.attr(ty, place)?;
                attr.repeat.as_ref()?;
                let is = self.draft.of.number_of(ty, attr)?;
                let index = self.of(index, Is::Int, deep)?;
                if is == Is::Bool {
                    return None;
                }
                (Num::Element(way, place, index), is)
            }
            _ => return None,
        })
    }

    /// The number that a structure has under a name.
    fn member(&mut self, way: Way, ty: usize, name: &str, deep: usize) -> Option<(Num, Is)> {
        let of = self.draft.of;
        match of.tables[ty].get(name)? {
            Member::Field(place) => {
                let attr = of.attr(ty, place)?;
                if attr.repeat.is_some() {
                    return None;
                }
                let is = of.number_of(ty, attr)?;
                Some(match is {
                    Is::Bool => (Num::Truth(way, place), is),
                    _ => (Num::Value(way, place), is),
                })
            }
            Member::Param(index) => {
                let kind = of.typing.param(ty, &of.ty(ty).params[index]);
                let is = self.draft.kind(&kind)?;
                Some((Num::Param(way, index), is))
            }
            Member::Value(index) => {
                let InstanceBody::Value {
                    value,
                    cond,
                    enum_name,
                    ..
                } = &of.ty(ty).instances[index].body
                else {
                    return None;
                };
                // It is worked out where it stands.
                let (found, when) = self.inside(way, ty, |said| {
                    let when = cond.as_ref().map(|cond| said.of(cond, Is::Bool, deep));
                    (said.num(value, deep), when)
                });
                let (mut num, is) = found?;
                if let Some(when) = when {
                    num = Num::When(Box::new([*when?, num]));
                }
                Some(match (enum_name, is) {
                    (Some(path), Is::Int) => (num, Is::Enum(address(of.tree.find_enum(ty, path)?))),
                    (Some(_), _) => return None,
                    (None, is) => (num, is),
                })
            }
            Member::Unread => None,
        }
    }

    fn binary(&mut self, op: BinOp, a: &'a Expr, b: &'a Expr, deep: usize) -> Option<(Num, Is)> {
        // A text, or bytes, against those that are written.
        if let (BinOp::Eq | BinOp::Ne, Some(bytes)) = (op, written(b)) {
            let is = match b {
                Expr::Str(_) => match self.text(a, deep)? {
                    (way, place, false) => Num::Is(way, place, Same::Text(bytes)),
                    (_, _, true) if !bytes.is_ascii() => return None,
                    (way, place, true) => Num::Is(way, place, Same::Ascii(bytes)),
                },
                _ => {
                    let (way, ty, place) = self.given(a, deep)?;
                    let attr = self.draft.of.attr(ty, place)?;
                    if attr.what != What::Bytes || attr.repeat.is_some() {
                        return None;
                    }
                    Num::Is(way, place, Same::Bytes(bytes))
                }
            };
            let num = match op {
                BinOp::Eq => is,
                _ => Num::Not(is.into()),
            };
            return Some((num, Is::Bool));
        }
        let ((a, is), (b, other)) = (self.num(a, deep)?, self.num(b, deep)?);
        if is != other {
            return None;
        }
        let compares = |op| (op, Is::Bool);
        let (op, is) = match (op, is) {
            (BinOp::Eq, _) => compares(Do::Eq),
            (BinOp::Ne, _) => compares(Do::Ne),
            (BinOp::Lt, Is::Int) => compares(Do::Lt),
            (BinOp::Le, Is::Int) => compares(Do::Le),
            (BinOp::Gt, Is::Int) => compares(Do::Gt),
            (BinOp::Ge, Is::Int) => compares(Do::Ge),
            (BinOp::Add, Is::Int) => (Do::Add, is),
            (BinOp::Sub, Is::Int) => (Do::Sub, is),
            (BinOp::Mul, Is::Int) => (Do::Mul, is),
            (BinOp::Div, Is::Int) => (Do::Div, is),
            (BinOp::Rem, Is::Int) => (Do::Rem, is),
            (BinOp::Shl, Is::Int) => (Do::Shl, is),
            (BinOp::Shr, Is::Int) => (Do::Shr, is),
            (BinOp::BitAnd, Is::Int) => (Do::And, is),
            (BinOp::BitOr, Is::Int) => (Do::Or, is),
            (BinOp::BitXor, Is::Int) => (Do::Xor, is),
            _ => return None,
        };
        Some((Num::Two(op, Box::new([a, b])), is))
    }
}

fn known(number: u64) -> Option<Num> {
    i64::try_from(number).ok().map(Num::Known)
}

/// The bytes of a text or of a list that is written in an expression.
fn written(expr: &Expr) -> Option<Vec<u8>> {
    match expr {
        Expr::Str(text) => Some(text.clone().into_bytes()),
        Expr::Array(items) => items
            .iter()
            .map(|item| match item {
                Expr::Int(number) => u8::try_from(*number).ok(),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}
