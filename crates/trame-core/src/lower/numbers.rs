//! Expressions written as numbers of the plan: operations, names, the number
//! of a field that was read, and members of what an expression names.

use crate::expr::{self, BinOp, Expr, UnOp};
use crate::model::{Attr, InstanceBody, Param, ValueType};
use crate::plan::Num;
use crate::plan::build::{float, num, set, slot};

use super::Lowerer;
use super::absent::{TOO_LONG, UNSAID};
use super::arrays::Array;
use super::at_last;
use crate::typing::IS_READ;

use super::awaited::said_there;
use super::bits::TAKEN;
use super::casts::{Cast, seen};
use super::divisions::{sound, under};
use super::floats::WANTED;
use super::instances::circular;
use super::lists_handed::{AS_FLOATS, HANDED, TREE};
use super::names::Found;
use super::noted::NOTED;
use super::once::either;
use super::params::MOVING;
use super::paths::{END, PAST_START, PLACE, START, WHICH, anchor, chain, of_stream, strip};
use super::reached::{as_it_was, of_first_asked};
use super::refusals::NEVER;
use super::scope::{It, Scope};
use super::sides::spread;
use super::unplaced::MOVED;
use super::unsigned::HIGH;
use super::wandering::is_where;
use super::went_on::WENT;

impl Lowerer<'_> {
    /// The 64 bits of a number that is known without reading anything.
    pub(super) fn constant(&self, from: usize, expr: &Expr) -> Option<i64> {
        self.known(from, expr).and_then(word)
    }

    /// A number that is known without reading anything, as it is written.
    pub(super) fn known(&self, from: usize, expr: &Expr) -> Option<i128> {
        match expr {
            Expr::Int(value) => Some(*value),
            Expr::Bool(value) => Some(i128::from(*value)),
            Expr::EnumLit { path, label } => {
                let values = &self.find_enum(from, path)?.values;
                Some(values.iter().find(|(_, name)| name == label)?.0)
            }
            _ => None,
        }
    }

    pub(super) fn num(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        // One step of the work of the try, and nothing once it has none
        // left.
        if !self.spend(&scope.at, 1) {
            return num(0);
        }
        if scope.depth >= expr::MAX_DEPTH {
            let construct = format!("expr/nested more than {} deep", expr::MAX_DEPTH);
            return self.bad(scope, construct);
        }
        if let Some(plain) = self.uncast(scope.ty, expr) {
            return self.num(scope, &plain);
        }
        if let Some(each) = self.of_each_type(scope, expr) {
            return self.num(scope, &each);
        }
        // A member of this structure, if it is of the type it is seen as.
        if let (Some(ty), Expr::Member(..) | Expr::Index(..)) = (seen(anchor(expr)), expr) {
            if !self.alike(ty, scope.ty) {
                self.casts += 1;
                scope.demand(num(0), Vec::new());
                return num(0);
            }
            scope.depth += 1;
            let value = self.num(scope, &strip(expr));
            scope.depth -= 1;
            return value;
        }
        if scope.home.is_some() {
            return self.at_home(scope, expr);
        }
        if let Err(construct) = self.found_through(scope, expr) {
            return self.bad(scope, construct);
        }
        scope.depth += 1;
        let around = std::mem::take(&mut self.written);
        let value = self.value(scope, expr);
        scope.depth -= 1;
        self.weighed(scope, value, around)
    }

    fn value(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        // A size is known without reading: nothing is asked of any rule.
        if let Expr::Member(of, name) = expr
            && name == "_sizeof"
        {
            let read = !matches!(scope.it, It::Nothing);
            let it = read.then(|| self.attr_at(scope.ty, scope.place()));
            let bits = self.bits_of(scope.ty, it, of);
            return self.sized(scope, bits, name);
        }
        if let Expr::Member(of, name) = expr
            && name == IS_READ
            && let Expr::Name(field) = &**of
        {
            let fields = &self.nodes[scope.ty].ty.seq[scope.known()..];
            let later = fields.iter().any(|attr| attr.id.as_ref() == Some(field));
            return if later { self.not_yet(scope) } else { num(1) };
        }
        if let Some((there, value)) = said_there(expr) {
            let there = self.num(scope, there);
            scope.demand(there, Vec::new());
            return self.num(scope, value);
        }
        if let Some(float) = self.float(scope, expr) {
            return float;
        }
        // A member is told apart below: a name may be of the value itself.
        if let (Expr::Index(..) | Expr::Call(..), Some(either)) = (expr, spread(expr)) {
            return self.num(scope, &either);
        }
        if let Expr::Index(..) | Expr::Call(..) = expr
            && let Some(value) = self.of_item(scope, expr, Self::num)
        {
            return value;
        }
        match expr {
            Expr::Int(value) => match word(*value) {
                Some(value) => num(value),
                None => self.bad(scope, "expr/integer wider than 64 bits"),
            },
            Expr::Bool(value) => num(i64::from(*value)),
            Expr::Float(value) => float(*value),
            Expr::Str(_) => self.bad(scope, "expr/string"),
            Expr::Interp(_) => self.bad(scope, "expr/string with values inside"),
            Expr::Array(_) => self.bad(scope, "expr/array"),
            Expr::Name(name) => self.name(scope, name),
            Expr::EnumLit { .. } => match self.constant(scope.ty, expr) {
                Some(value) => num(value),
                None => self.bad(scope, "enum/value not found"),
            },
            Expr::Unary(op, inner) => {
                let inner = self.num(scope, inner);
                match op {
                    UnOp::Neg => num(0) - inner,
                    UnOp::BitNot => inner ^ num(-1),
                    UnOp::Not => inner.is(0),
                }
            }
            Expr::Binary(op, a, b) => {
                if let Some(value) = self.lists_compared(scope, *op, a, b) {
                    return value;
                }
                match self.on_texts(scope, *op, a, b) {
                    Some(value) => value,
                    None => self.binary(scope, *op, a, b),
                }
            }
            // One or the other without a branch: the condition is 0 or 1.
            Expr::Ternary(cond, then, other) => {
                let cond = self.num(scope, cond);
                let refused = cond.clone().is(0);
                let then = self.only_when(scope, &cond, |own, scope| own.num(scope, then));
                let other = self.only_when(scope, &refused, |own, scope| own.num(scope, other));
                let then = under(then, &cond);
                let other = under(other, &refused);
                either(cond, then, other)
            }
            Expr::Member(base, name) => self.member(scope, expr, base, name),
            Expr::Call(base, name, args) => {
                let value = match (name.as_str(), &args[..]) {
                    ("index_of", [wanted]) => self.index_of(scope, base, wanted),
                    ("to_i", [radix]) => self.in_radix(scope, base, radix),
                    _ => None,
                };
                let value = value.or_else(|| self.call_on_text(scope, base, name, args));
                if let Some(value) = value.or_else(|| self.of_made(scope, base, name, args)) {
                    return value;
                }
                let ask = |of: Expr| Expr::Call(Box::new(of), name.clone(), args.clone());
                match self.of_what_stands(scope, base, ask) {
                    Some(value) => value,
                    None => self.bad(scope, format!("expr/method: {name}")),
                }
            }
            Expr::Index(base, index) => {
                if let Some(value) = self.byte_of(scope, base, index) {
                    return value;
                }
                let ask = |of: Expr| Expr::Index(Box::new(of), index.clone());
                if let Some(value) = self.of_what_stands(scope, base, ask) {
                    return value;
                }
                match self.byte_made(scope, base, index) {
                    Some(value) => value,
                    None => self.element_of(scope, expr),
                }
            }
            Expr::Cast(base, written) => match self.cast(scope.ty, written) {
                Cast::Integer { bits, signed } => {
                    if let Some(value) = self.seen_as_integer(scope, base, (bits, signed)) {
                        return value;
                    }
                    let value = self.num(scope, base);
                    self.number_as(scope, value, bits, signed)
                }
                Cast::Condition => self.but_zero(scope, base),
                _ => {
                    // One to a type is a member, and one to a float is
                    // written as floats are.
                    let construct = self.not_cast(scope.ty, written);
                    self.bad(scope, construct.unwrap_or_else(|| WANTED.into()))
                }
            },
            Expr::SizeOf { ty, bits: false } => {
                let bits = self.bits_of_name(scope.ty, ty);
                self.sized(scope, bits, "sizeof")
            }
            Expr::SizeOf { ty, bits: true } => match self.bits_of_name(scope.ty, ty) {
                Some(bits) => num(bits as i64),
                None => self.bad(scope, "expr/bitsizeof of what has no fixed size"),
            },
        }
    }

    fn binary(&mut self, scope: &mut Scope, op: BinOp, a: &Expr, b: &Expr) -> Num {
        // What is left of the stream, said in two parts.
        let own = scope.stream.is_none();
        let stands = own && !self.is_once_all_is_read(scope);
        if stands && op == BinOp::Sub && of_stream(a, "size") && of_stream(b, "pos") {
            // Kaitai is past a byte that is not finished.
            return match scope.ahead_by() {
                Some(ahead) => Num::Left - ahead,
                None => Num::Left,
            };
        }
        if let Some(value) = self.whole(scope, op, a, b) {
            return value;
        }
        if matches!(op, BinOp::Div | BinOp::Rem) {
            // Rounded down, as the expression language divides: a shift
            // and a mask do that for a power of two.
            let power = self.constant(scope.ty, b).filter(|by| by.count_ones() == 1);
            let a = self.num(scope, a);
            return match (op, power) {
                (BinOp::Div, Some(by @ 1..)) => a >> i64::from(by.trailing_zeros()),
                (_, Some(by @ 1..)) => a & (by - 1),
                (op, _) => {
                    let by = self.num(scope, b);
                    let by = sound(scope, by);
                    match op {
                        BinOp::Div => a / by,
                        _ => a % by,
                    }
                }
            };
        }
        let a = self.num(scope, a);
        if let BinOp::Shl | BinOp::Shr = op {
            return self.shift(scope, op, a, b);
        }
        // The right side is only worked out when the left leaves it open.
        let open = match op {
            BinOp::And => Some(a.clone()),
            BinOp::Or => Some(a.clone().is(0)),
            _ => None,
        };
        let b = match open {
            Some(open) => {
                let b = self.only_when(scope, &open, |own, scope| own.num(scope, b));
                under(b, &open)
            }
            None => self.num(scope, b),
        };
        match op {
            BinOp::Add => a + b,
            BinOp::Sub => a - b,
            BinOp::Mul => a * b,
            // Conditions are 0 or 1, so these are the logic too.
            BinOp::BitAnd | BinOp::And => a & b,
            BinOp::BitOr | BinOp::Or => a | b,
            BinOp::BitXor => a ^ b,
            BinOp::Eq => a.is(b),
            BinOp::Ne => a.is_not(b),
            BinOp::Lt => a.below(b),
            BinOp::Le => a.at_most(b),
            BinOp::Gt => a.above(b),
            BinOp::Ge => a.at_least(b),
            BinOp::Div | BinOp::Rem | BinOp::Shl | BinOp::Shr => {
                unreachable!("written above")
            }
        }
    }

    pub(super) fn name(&mut self, scope: &mut Scope, name: &str) -> Num {
        let ty = self.nodes[scope.ty].ty;
        match name {
            "_" => match &scope.it {
                It::Value(value) => value.clone(),
                It::Other(kind) => {
                    let construct = format!("expr/{kind} as a value");
                    self.bad(scope, construct)
                }
                It::Nothing => self.bad(scope, "expr/_ where nothing was just read"),
            },
            "_index" => match scope.index {
                Some(Some(counter)) => scope.round(counter),
                Some(None) => {
                    let counter = scope.borrow_for_long();
                    scope.index = Some(Some(counter));
                    scope.round(counter)
                }
                None => self.bad(scope, "expr/_index outside a repetition"),
            },
            "_io" => self.bad(scope, "expr/a stream as a value"),
            TREE => self.own_place(scope),
            "_parent" | "_root" => self.bad(scope, "expr/a structure as a value"),
            _ if seen(name).is_some() => self.bad(scope, "expr/a structure as a value"),
            UNSAID | TOO_LONG => self.bad(scope, name),
            _ if let Some(kept) = self.shared_slot(scope, name) => kept,
            "_sizeof" => {
                let bits = self.bits_of_type(scope.ty);
                self.sized(scope, bits, "_sizeof")
            }
            _ => {
                let params = ty.params.iter();
                let fields = ty.seq.iter();
                if let Some(index) = params.clone().position(|param| param.id == name) {
                    return match counts(&ty.params[index]) && !self.takes_whole(scope.ty, name) {
                        true => slot(index),
                        false => self.bad(scope, "expr/parameter that is not an integer"),
                    };
                }
                if let Some(index) = fields
                    .clone()
                    .position(|attr| attr.id.as_deref() == Some(name))
                {
                    return self.read(scope, &ty.seq[index], index, name);
                }
                if let Some(place) = self.instance_at(scope.ty, name) {
                    return self.read(scope, self.attr_at(scope.ty, place), place, name);
                }
                match ty.instances.iter().find(|instance| instance.id == name) {
                    Some(instance) => self.instance(scope, instance),
                    None => self.bad(scope, "expr/name not found"),
                }
            }
        }
    }

    /// The number of a field that was read. Asking for it is what makes the
    /// field keep it, the next time everything is written.
    fn read(&mut self, scope: &mut Scope, attr: &Attr, index: usize, name: &str) -> Num {
        if attr.repeat.is_some() {
            return self.bad(scope, "expr/an array as a value");
        }
        if let Some(sort) = self.not_kept(scope, &attr.what) {
            return self.bad(scope, format!("expr/{sort} as a value"));
        }
        let after = self.nodes[scope.ty].ty.seq.len();
        if index >= after {
            self.reach(scope, index - after);
        } else if index >= scope.known() {
            return self.not_yet(scope);
        }
        if self.kept.insert((scope.ty, name.to_string())) {
            self.changed = true;
        }
        scope.held.get(name).map_or(num(0), |&held| slot(held))
    }

    pub(super) fn member(
        &mut self,
        scope: &mut Scope,
        whole: &Expr,
        base: &Expr,
        name: &str,
    ) -> Num {
        if let Some(value) = self.of_item(scope, whole, Self::num) {
            return value;
        }
        if name == HIGH
            && let Some(high) = self.high(scope, base)
        {
            return high;
        }
        if let HANDED | AS_FLOATS = name
            && let Some(start) = self.stands_here(scope, base, name)
        {
            return start;
        }
        if let Some(either) = spread(whole) {
            return self.num(scope, &either);
        }
        if let Expr::Name(of) = base
            && let Some(read) = self
                .read_from_case(scope, of, name)
                .or_else(|| self.starts_of(scope, of, name))
        {
            return read;
        }
        if let Some(id) = of_first_asked(name) {
            let kept = self.first_asked(scope, base, id);
            return kept.unwrap_or_else(|| self.num(scope, base));
        }
        if name == WHICH {
            match base {
                Expr::Name(name) => {
                    if let Some(which) = self.which_field(scope, name) {
                        return which;
                    }
                    if let Some(which) = self.which_under(scope, name) {
                        return which;
                    }
                }
                Expr::Member(..) | Expr::Index(..) => {
                    if let Some(which) = self.which_made(scope, base) {
                        return which;
                    }
                    // Which constant an element that is always the same is
                    // is kept as the array is read.
                    if self.made_here(scope, base)
                        && !self.at_written_place(scope, base)
                        && let Some(which) = self.which_there(scope, base)
                    {
                        return which;
                    }
                }
                Expr::Cast(_, written) => {
                    if let Some(which) = self.which_made(scope, base) {
                        return which;
                    }
                    return match self.not_cast(scope.ty, written) {
                        Some(construct) => self.bad(scope, construct),
                        None => self.unlike(scope, "a number"),
                    };
                }
                Expr::Call(_, name, _) => {
                    let which = self.which_made(scope, base);
                    return match which.or_else(|| self.which_there(scope, base)) {
                        Some(which) => which,
                        None => self.bad(scope, format!("expr/method: {name}")),
                    };
                }
                _ => {
                    return match self.which_made(scope, base) {
                        Some(which) => which,
                        None => self.unlike(scope, "a computed value"),
                    };
                }
            }
        }
        if let Some(value) = self.member_of_text(scope, base, name) {
            return value;
        }
        if let Some(value) = self.of_made(scope, base, name, &[]) {
            return value;
        }
        if name == "size" && self.found_again(scope, base) {
            self.is_so_far(scope);
            return self.name(scope, "_index");
        }
        if is_where(base, name) && self.is_asked_inside(scope, base) {
            return self.bad(scope, MOVING);
        }
        if self.pick(scope, whole).is_some() {
            return self.element_of(scope, whole);
        }
        if let Some(here) = self.held_here(scope.ty, whole) {
            return self.num(scope, &here);
        }
        if let Some(value) = self.of_whole(scope, whole) {
            return value;
        }
        if let Expr::Member(named, _) = base
            && is_where(base, name)
            && self.is_moved_there(scope, named)
        {
            return self.bad(scope, MOVED);
        }
        if matches!(anchor(whole), "_parent" | "_root") {
            return self.outside(scope, whole);
        }
        if matches!(base, Expr::Name(io) if io == "_io") {
            if let Some(value) = self.elsewhere(scope, whole, base, name) {
                return value;
            }
            if matches!(name, "pos" | "eof") {
                if let Some(value) = self.where_one_ended(scope, name) {
                    return value;
                }
                if self.was_moved(scope) {
                    return self.bad(scope, MOVED);
                }
                self.stands_there(scope);
                if let Some(at_last) = self.once_all_is_read(scope, name) {
                    return at_last;
                }
                // What is asked for after it moves the stream.
                if self.moves_as_it_asks(scope) {
                    let stands = match name {
                        "eof" => scope.at_end(),
                        _ => Num::Pos - self.start(scope),
                    };
                    let kept = scope.borrow();
                    scope.before.push(set(kept, stands));
                    return slot(kept);
                }
            }
            return match name {
                START => self.start(scope),
                PAST_START => self.start(scope) + 1,
                TAKEN => scope.taken.clone(),
                WENT => self.went(scope),
                at_last::POS => self.at_last(scope, at_last::POS),
                at_last::EOF => self.at_last(scope, at_last::EOF),
                "eof" => {
                    scope.ends |= scope.taken != num(0);
                    self.ends_known(scope);
                    scope.at_end()
                }
                at_last::ENDS_ALL => scope.at_end(),
                "pos" | at_last::ENDS => match scope.ahead_by() {
                    Some(ahead) => Num::Pos + ahead - self.start(scope),
                    None => Num::Pos - self.start(scope),
                },
                "size" => Num::Pos + Num::Left - self.start(scope),
                END => Num::Pos + Num::Left,
                _ if seen(name).is_some() => self.bad(scope, NEVER),
                _ => self.bad(scope, format!("expr/stream: {name}")),
            };
        }
        // An integer, an enum or a condition as an integer: itself. What
        // a string of another structure writes is asked of that structure.
        if name == "to_i"
            && self.text_held(scope, base).is_none()
            && self.is_value(scope, base).is_none()
        {
            return self.num(scope, base);
        }
        if let Some(names) = chain(whole) {
            let ty = self.nodes[scope.ty].ty;
            let (first, rest) = (names[0], &names[1..]);
            let next = rest.first().copied().unwrap_or_default();
            if let Some(field) = self.structure(scope, first, next) {
                if first != "_" && field >= ty.seq.len() {
                    self.reach(scope, field - ty.seq.len());
                } else if first != "_" && field >= scope.known() {
                    return self.not_yet(scope);
                }
                return self.given(scope, field, rest);
            }
            // A computed instance that stands for a structure is written
            // out, as one that stands for a number is.
            let named = |id: &str| id == first;
            let shadowed = ty.params.iter().any(|param| named(&param.id))
                || ty
                    .seq
                    .iter()
                    .any(|attr| attr.id.as_deref().is_some_and(named));
            let instance = ty.instances.iter().find(|instance| named(&instance.id));
            if let (false, Some(instance)) = (shadowed, instance)
                && let InstanceBody::Value { value, .. } = &instance.body
            {
                if let Some(construct) = circular(&scope.expanding, first) {
                    return self.bad(scope, construct);
                }
                // It is the one it was where it was first asked for.
                let value = as_it_was(value, first);
                let member = |base, name: &&str| Expr::Member(Box::new(base), name.to_string());
                let written = rest.iter().fold(value, member);
                scope.expanding.push(instance.id.clone());
                let value = self.num(scope, &written);
                scope.expanding.pop();
                return value;
            }
        }
        if let "size" | PLACE = name
            && let Some(Found::Array(array)) = self.find(scope, base)
            && array.of.is_none()
        {
            return self.part(scope, array.field, name);
        }
        if name == NOTED
            && let Some(Found::Array(array @ Array { of: None, .. })) = self.find(scope, base)
        {
            return self.noted_here(scope, &array);
        }
        if let Some(value) = self.of_text(scope, whole) {
            return value;
        }
        if let Some(value) = self.of_array(scope, whole, base, name) {
            return value;
        }
        let construct = self.member_of(scope, base, name);
        self.bad(scope, construct)
    }
}

/// A whole number of the description as the 64 bits of a plan: signed, or
/// unsigned and wrapped.
pub(super) fn word(value: i128) -> Option<i64> {
    let wrapped = || u64::try_from(value).ok().map(|wide| wide as i64);
    i64::try_from(value).ok().or_else(wrapped)
}

/// Whether a parameter is a number: an integer or a float, bits, a
/// condition, or nothing said.
fn counts(param: &Param) -> bool {
    match &param.ty {
        None | Some(ValueType::Bits(_) | ValueType::Bool | ValueType::Number(_)) => true,
        Some(_) => false,
    }
}

/// Whether a number depends on where it is worked out.
pub(super) fn reads_here(value: &Num) -> bool {
    match value {
        Num::Pos | Num::Left | Num::Peek(_) | Num::Found => true,
        Num::Bin(_, a, b) => reads_here(a) || reads_here(b),
        Num::Const(_) | Num::Slot(_) => false,
    }
}

/// Whether a number depends on how much of the view is left.
pub(super) fn reads_left(value: &Num) -> bool {
    match value {
        Num::Left => true,
        Num::Bin(_, a, b) => reads_left(a) || reads_left(b),
        _ => false,
    }
}
