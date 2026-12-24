//! The form of a structure: what of it refuses a file.
//!
//! Whatever is not followed (an expression that is not a number read before,
//! a transformation, bits that do not fill bytes, a type inside itself)
//! becomes a gap, which refuses nothing. So the form reads all that the
//! structure reads.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use trame_core::expr::{BinOp, Expr};
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Endian, Extent, InstanceBody, Library, Number, Repeat, Size, Switch, Text, Type, What,
};
use trame_core::plan::ByteSet;
use trame_core::prim::{Kind, Order};

use super::form::{Big, Count, Form, Item, Len, More, Width, every_byte, union};

/// How many items a form is made of before the rest is a gap.
const MAX_ITEMS: usize = 1500;
/// How many types may be read inside each other.
const MAX_DEPTH: usize = 24;
/// How many values an enum may have to be a choice between them.
const MAX_VALUES: usize = 64;

/// The form of the first description of a library, and whether it is all that
/// the description says: whether the two read the same files. When that is
/// not known, it is not said.
pub fn form(library: &Library) -> (Form, bool) {
    let tree = Tree::new(library);
    let mut draw = Draw {
        tree: &tree,
        next: 0,
        items: 0,
        within: Vec::new(),
        whole: true,
    };
    let items = draw.ty(0, None);
    let (form, same) = Form::told(items, alphabet(&tree));
    (form, draw.whole && same)
}

/// What a name stands for, when it is a number that was read or is written:
/// the number of this id, if any, and this much more.
#[derive(Clone, Debug)]
enum Bind {
    Number(Option<u32>, i64),
    Inside(Rc<Scope>),
}

/// The names that a type knows while it is read.
#[derive(Clone, Debug)]
struct Scope {
    ty: usize,
    names: BTreeMap<String, Bind>,
    /// The bytes that each field takes, where that is always as many.
    widths: BTreeMap<String, i64>,
    parent: Option<Rc<Scope>>,
}

struct Draw<'a> {
    tree: &'a Tree<'a>,
    next: u32,
    items: usize,
    within: Vec<usize>,
    /// Whether nothing was left out so far.
    whole: bool,
}

impl<'a> Draw<'a> {
    /// What is not followed.
    fn lost(&mut self) -> Item {
        self.whole = false;
        Item::Gap(Width::Any)
    }

    fn ty(&mut self, ty: usize, parent: Option<Rc<Scope>>) -> Vec<Item> {
        self.scoped(ty, parent).0
    }

    /// What a type reads, and the names it then knows.
    fn scoped(&mut self, ty: usize, parent: Option<Rc<Scope>>) -> (Vec<Item>, Scope) {
        let mut scope = Scope {
            ty,
            names: BTreeMap::new(),
            widths: BTreeMap::new(),
            parent,
        };
        let deep = self.within.len() >= MAX_DEPTH || self.items > MAX_ITEMS;
        if deep || self.within.contains(&ty) {
            return (vec![self.lost()], scope);
        }
        self.within.push(ty);
        let (mut out, mut bits) = (Vec::new(), None::<u64>);
        let fields = &self.tree.nodes()[ty].ty.seq;
        for (at, attr) in fields.iter().enumerate() {
            // A rule on a value, or whether it is there, is followed for
            // some numbers only.
            let bits_or_text = !matches!(attr.what, What::Number(_));
            if attr.cond.is_some() || attr.valid.is_some() && bits_or_text {
                self.whole = false;
            }
            if let What::Bits { width, .. } = attr.what {
                let once = attr.cond.is_none() && attr.repeat.is_none();
                // What follows bits starts on a byte only if it is read as
                // bytes: a type may go on with the bits.
                let next = fields.get(at + 1);
                let goes_on = !next.is_some_and(|next| {
                    matches!(
                        next.what,
                        What::Bits { .. } | What::Magic(_) | What::Number(_)
                    ) || next.extent.is_some()
                });
                bits = match (bits, once) {
                    (None, true) => Some(u64::from(width)),
                    (Some(n), true) => Some(n + u64::from(width)),
                    (_, false) => {
                        out.push(self.lost());
                        Some(0)
                    }
                };
                if goes_on && bits.is_some_and(|n| n % 8 != 0) {
                    out.push(self.lost());
                    bits = None;
                }
                continue;
            }
            if let Some(n) = bits.take() {
                out.push(Item::Gap(Width::Is(n.div_ceil(8))));
            }
            self.items += 1;
            let items = self.attr(attr, &mut scope);
            out.extend(items);
        }
        if let Some(n) = bits {
            out.push(Item::Gap(Width::Is(n.div_ceil(8))));
        }
        self.within.pop();
        (out, scope)
    }

    fn attr(&mut self, attr: &'a Attr, scope: &mut Scope) -> Vec<Item> {
        if let Some(repeat) = &attr.repeat {
            if !matches!(repeat, Repeat::Times(_) | Repeat::ToEnd) {
                self.whole = false;
            }
            let count = match repeat {
                Repeat::Times(times) => match self.linear(times, scope, 0) {
                    Some((None, n)) => u64::try_from(n).map_or(Count::Any, Count::Const),
                    Some((Some(id), 0)) => Count::Field(id),
                    _ => {
                        self.whole = false;
                        Count::Any
                    }
                },
                Repeat::ToEnd => Count::End,
                Repeat::Until(_) => Count::Some,
                Repeat::Many { min } => match min {
                    0 => Count::Any,
                    _ => Count::Some,
                },
            };
            let body = self.once(attr, scope).0;
            let rep = vec![Item::Rep { count, body }];
            return match attr.cond {
                Some(_) => vec![Item::Opt(rep)],
                None => rep,
            };
        }
        let (items, bind) = self.once(attr, scope);
        if attr.cond.is_some() {
            return vec![Item::Opt(items)];
        }
        if let Some(id) = &attr.id {
            if let Some(bind) = bind {
                scope.names.insert(id.clone(), bind);
            }
            if let Some(width) = items.iter().try_fold(0, |sum, item| {
                Some(sum + i64::try_from(super::form::fixed(item)?).ok()?)
            }) {
                scope.widths.insert(id.clone(), width);
            }
        }
        items
    }

    /// One reading of a field, and what its name then stands for.
    fn once(&mut self, attr: &'a Attr, scope: &Scope) -> (Vec<Item>, Option<Bind>) {
        let raw = attr.process.is_some() || !attr.layers.is_empty();
        self.whole &= !raw;
        match &attr.extent {
            None if raw => (vec![self.lost()], None),
            None => self.what(attr, &attr.what, scope),
            Some(Extent::Terminated(end)) => match end.consume && end.eos_error {
                true => (vec![Item::Term(end.byte)], None),
                false => (vec![self.lost()], None),
            },
            Some(Extent::Sized {
                size,
                terminator,
                pad_right,
            }) => {
                let whole = !raw && terminator.is_none() && pad_right.is_none();
                let to_end = matches!(size, Size::ToEnd);
                let size = match size {
                    Size::Bytes(size) => self.linear(size, scope, 0),
                    Size::ToEnd => None,
                };
                self.whole &= whole && (to_end || size.is_some());
                if let Some((None, n)) = size
                    && whole
                    && let Some(all) = written(attr, n)
                {
                    return (all, None);
                }
                let (body, bind) = match (whole, &attr.what) {
                    (true, What::User { .. } | What::Switch(_) | What::Magic(_)) => {
                        self.what(attr, &attr.what, scope)
                    }
                    (true, What::Bytes) => (Vec::new(), None),
                    _ => {
                        self.whole = false;
                        (Vec::new(), None)
                    }
                };
                let len = match size {
                    Some((None, n)) => u64::try_from(n).ok().map(Len::Const),
                    Some((Some(id), more)) => Some(Len::Field(id, More::Is(more))),
                    None => None,
                };
                match len {
                    Some(len) => (vec![Item::Sized { len, body }], bind),
                    None => ([body, vec![Item::Gap(Width::Any)]].concat(), bind),
                }
            }
        }
    }

    fn what(&mut self, attr: &'a Attr, what: &'a What, scope: &Scope) -> (Vec<Item>, Option<Bind>) {
        match what {
            What::Magic(bytes) => (vec![Item::Lit(bytes.clone())], None),
            What::Number(number) => self.number(attr, *number, scope),
            What::Str {
                encoding,
                zero_ended: true,
            } => {
                let own = encoding.as_deref();
                let name = own.or_else(|| self.tree.encoding(scope.ty));
                // The zero that ends a text of wide units is wide too.
                match name.is_some_and(|name| name.contains("16") || name.contains("32")) {
                    true => (vec![self.lost()], None),
                    // What the bytes of a text may be is not followed.
                    false => {
                        self.whole = false;
                        (vec![Item::Term(0)], None)
                    }
                }
            }
            What::User { path, args } => {
                let Some(ty) = self.tree.find_type(scope.ty, path) else {
                    return (vec![self.lost()], None);
                };
                let mut around = scope.clone();
                around.names.retain(|name, _| !name.is_empty());
                let parent = attr.parent.is_none().then(|| Rc::new(around));
                let params = &self.tree.nodes()[ty].ty.params;
                let given: Vec<(String, Bind)> = params
                    .iter()
                    .zip(args)
                    .filter_map(|(param, arg)| {
                        let (id, more) = self.linear(arg, scope, 0)?;
                        Some((param.id.clone(), Bind::Number(id, more)))
                    })
                    .collect();
                let (items, scope) = self.given(ty, parent, given);
                (items, Some(Bind::Inside(Rc::new(scope))))
            }
            What::Switch(Switch { cases, .. }) => {
                self.whole = false;
                let mut all: Vec<Vec<Item>> = cases
                    .iter()
                    .map(|(_, case)| self.what(attr, case, scope).0)
                    .collect();
                // No case: the bytes as they are, or none at all.
                if cases.iter().all(|(key, _)| key.is_some()) {
                    all.push(Vec::new());
                }
                (vec![Item::Choice(all)], None)
            }
            _ => (vec![self.lost()], None),
        }
    }

    /// A type that is given values for its parameters.
    fn given(
        &mut self,
        ty: usize,
        parent: Option<Rc<Scope>>,
        given: Vec<(String, Bind)>,
    ) -> (Vec<Item>, Scope) {
        if given.is_empty() {
            return self.scoped(ty, parent);
        }
        // The parameters stand between the type and what is around it. A
        // field of the type of the same name does not exist: Kaitai has it
        // that they differ.
        let around = Scope {
            ty,
            names: given.into_iter().collect(),
            widths: BTreeMap::new(),
            parent,
        };
        self.scoped(ty, Some(Rc::new(around)))
    }

    fn number(&mut self, attr: &Attr, number: Number, scope: &Scope) -> (Vec<Item>, Option<Bind>) {
        let order = match self.tree.endian(scope.ty) {
            Some((_, Endian::Fixed(order))) => Some(*order),
            _ => None,
        };
        let (kind, width, order) = match number {
            Number::Exact(prim) => (prim.kind(), prim.size(), prim.order()),
            Number::Default { kind, bytes } => (kind, bytes, order),
        };
        if kind == Kind::Float {
            return (vec![Item::Gap(Width::Is(width as u64))], None);
        }
        let bytes = |value: i64| {
            let all = value.to_le_bytes();
            let mut held = all[..width].to_vec();
            match (order, width) {
                (Some(Order::Big), _) => held.reverse(),
                (None, 2..) => return None,
                _ => {}
            }
            Some(Item::Lit(held))
        };
        // A length under zero is not one, and is here.
        self.whole &= kind != Kind::Signed && (order.is_some() || width == 1);
        if let Some(valid) = &attr.valid {
            self.whole &= valid.min.is_none() && valid.max.is_none() && valid.expr.is_none();
            if let Some(value) = valid.eq.as_ref().and_then(|e| self.constant(e, scope))
                && let Some(item) = bytes(value)
            {
                return (vec![item], Some(Bind::Number(None, value)));
            }
            let mut all: Option<Vec<i64>> = match valid.any_of.is_empty() {
                true => None,
                false => valid
                    .any_of
                    .iter()
                    .map(|e| self.constant(e, scope))
                    .collect(),
            };
            if valid.in_enum
                && let Some(path) = &attr.enum_name
                && let Some(held) = self.tree.find_enum(scope.ty, path)
            {
                let held = held.values.iter();
                all = held.map(|(value, _)| i64::try_from(*value).ok()).collect();
            }
            if let Some(all) = all.filter(|all| all.len() <= MAX_VALUES)
                && let Some(all) = all
                    .into_iter()
                    .map(|value| Some(vec![bytes(value)?]))
                    .collect::<Option<Vec<_>>>()
            {
                return (vec![Item::Choice(all)], None);
            }
        }
        self.whole &= attr.valid.is_none();
        self.next += 1;
        let item = Item::Num {
            id: self.next,
            width: Width::Is(width as u64),
            big: match order {
                _ if width == 1 => Big::Any,
                Some(order) => Big::Is(order == Order::Big),
                None => Big::Any,
            },
        };
        (vec![item], Some(Bind::Number(Some(self.next), 0)))
    }

    fn constant(&self, expr: &Expr, scope: &Scope) -> Option<i64> {
        if let Expr::EnumLit { path, label } = expr {
            let held = self.tree.find_enum(scope.ty, path)?;
            let value = held.values.iter().find(|(_, name)| name == label)?.0;
            return i64::try_from(value).ok();
        }
        match self.linear(expr, scope, 0)? {
            (None, value) => Some(value),
            _ => None,
        }
    }

    /// An expression as a number that was read, if any, and this much more.
    fn linear(&self, expr: &Expr, scope: &Scope, depth: usize) -> Option<(Option<u32>, i64)> {
        if depth > 20 {
            return None;
        }
        let again = |expr: &Expr| self.linear(expr, scope, depth + 1);
        match expr {
            Expr::Int(n) => Some((None, i64::try_from(*n).ok()?)),
            Expr::Name(_) | Expr::Member(..) => {
                if let Expr::Member(base, name) = expr
                    && let Expr::Name(field) = &**base
                    && name == "_sizeof"
                {
                    return Some((None, *scope.widths.get(field)?));
                }
                let (at, name) = self.place(expr, scope)?;
                match at.names.get(&name) {
                    Some(Bind::Number(id, more)) => return Some((*id, *more)),
                    Some(Bind::Inside(_)) => return None,
                    None => {}
                }
                let ty = self.tree.nodes()[at.ty].ty;
                if ty.params.iter().any(|param| param.id == name) {
                    return match at.parent.as_ref()?.names.get(&name)? {
                        Bind::Number(id, more) => Some((*id, *more)),
                        Bind::Inside(_) => None,
                    };
                }
                let found = ty.instances.iter().find(|one| one.id == name)?;
                match &found.body {
                    InstanceBody::Value {
                        value, cond: None, ..
                    } => self.linear(value, &at, depth + 1),
                    _ => None,
                }
            }
            Expr::Binary(op, a, b) => {
                let (a, b) = (again(a)?, again(b)?);
                match (op, a, b) {
                    (BinOp::Add, (x, n), (None, m)) | (BinOp::Add, (None, m), (x, n)) => {
                        Some((x, n.checked_add(m)?))
                    }
                    (BinOp::Sub, (x, n), (None, m)) => Some((x, n.checked_sub(m)?)),
                    (BinOp::Mul, (None, n), (None, m)) => Some((None, n.checked_mul(m)?)),
                    (BinOp::Mul, (x, n), (None, 1)) => Some((x, n)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The type whose name this is, and the name.
    fn place(&self, expr: &Expr, scope: &Scope) -> Option<(Rc<Scope>, String)> {
        match expr {
            Expr::Name(name) => Some((Rc::new(scope.clone()), name.clone())),
            Expr::Member(base, name) => Some((self.inside(base, scope)?, name.clone())),
            _ => None,
        }
    }

    fn inside(&self, expr: &Expr, scope: &Scope) -> Option<Rc<Scope>> {
        let up = |scope: &Scope| {
            let mut up = scope.parent.clone()?;
            // What only holds the parameters is passed over.
            while up.ty == scope.ty {
                up = up.parent.clone()?;
            }
            Some(up)
        };
        let step = |scope: &Scope, name: &str| match name {
            "_parent" => up(scope),
            _ => match scope.names.get(name)? {
                Bind::Inside(scope) => Some(scope.clone()),
                Bind::Number(..) => None,
            },
        };
        match expr {
            Expr::Name(name) => step(scope, name),
            Expr::Member(base, name) => step(&*self.inside(base, scope)?, name),
            _ => None,
        }
    }
}

/// The bytes that a field of `size` bytes must hold, when a rule writes them.
fn written(attr: &Attr, size: i64) -> Option<Vec<Item>> {
    let bytes = match (&attr.what, attr.valid.as_ref()?.eq.as_ref()?) {
        (What::Str { encoding, .. }, Expr::Str(text)) => {
            let plain = text.is_ascii()
                && encoding
                    .as_ref()
                    .is_none_or(|name| ["ASCII", "UTF-8"].contains(&name.as_str()));
            plain.then(|| text.as_bytes().to_vec())?
        }
        (What::Bytes, Expr::Array(items)) => items
            .iter()
            .map(|item| match item {
                Expr::Int(n) => u8::try_from(*n).ok(),
                _ => None,
            })
            .collect::<Option<Vec<u8>>>()?,
        _ => return None,
    };
    (bytes.len() as i64 == size).then(|| vec![Item::Lit(bytes)])
}

/// The bytes that a file may hold: those that its pieces of text may, when it
/// is text to its end, and any otherwise.
fn alphabet(tree: &Tree) -> ByteSet {
    let root = tree.nodes()[0].ty;
    let end = |attr: &Attr| matches!(&attr.what, What::Text(Text::Not(what)) if any_byte(what));
    if !root.seq.last().is_some_and(end) {
        return every_byte();
    }
    let (mut seen, mut todo) = (BTreeSet::new(), vec![0]);
    let mut bytes = ByteSet::EMPTY;
    while let Some(ty) = todo.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let Type { seq, .. } = tree.nodes()[ty].ty;
        for attr in seq {
            match of_attr(tree, ty, attr, &mut todo) {
                Some(more) => bytes = union(bytes, more),
                None => return every_byte(),
            }
        }
    }
    bytes
}

fn any_byte(what: &What) -> bool {
    matches!(what, What::Text(Text::Run { set, min: 1, .. }) if *set == every_byte())
        || matches!(what, What::Number(Number::Exact(prim)) if prim.size() == 1)
}

fn of_attr(tree: &Tree, ty: usize, attr: &Attr, todo: &mut Vec<usize>) -> Option<ByteSet> {
    let bare = attr.extent.is_none() && attr.process.is_none() && attr.layers.is_empty();
    match &attr.what {
        _ if !bare => None,
        What::Magic(bytes) => Some(ByteSet::of(bytes)),
        What::User { path, .. } => {
            todo.push(tree.find_type(ty, path)?);
            Some(ByteSet::EMPTY)
        }
        What::Switch(switch) => switch
            .cases
            .iter()
            .try_fold(ByteSet::EMPTY, |all, (_, one)| {
                let one = Attr::new(one.clone());
                Some(union(all, of_attr(tree, ty, &one, todo)?))
            }),
        // What is looked at and not read is read by what follows.
        What::Text(Text::Ahead(_) | Text::Not(_)) => Some(ByteSet::EMPTY),
        What::Text(Text::Run { set, .. }) => Some(*set),
        What::Text(Text::Choice(all)) => all.iter().try_fold(ByteSet::EMPTY, |bytes, one| {
            Some(union(bytes, of_attr(tree, ty, one, todo)?))
        }),
        _ => None,
    }
}
