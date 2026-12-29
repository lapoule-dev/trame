//! The steps of a type: how each field of its sequence is written.

use super::*;

impl<'a> Draft<'_, '_, 'a> {
    pub(super) fn steps(&mut self, seq: &'a [Attr]) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut place = 0;
        while place < seq.len() {
            if let Some((bits, next)) = self.bits(seq, place) {
                steps.push(Step::Bits(bits));
                place = next;
                continue;
            }
            // What was numbered for a field that is not written goes with it.
            let before = (
                self.types.len(),
                self.fields.len(),
                self.leaves.len(),
                self.windows.len(),
            );
            if let Some(one) = self.one(&seq[place], place) {
                steps.push(Step::One(one));
                place += 1;
                continue;
            }
            self.types.truncate(before.0);
            self.fields.truncate(before.1);
            self.leaves.truncate(before.2);
            self.windows.truncate(before.3);
            let from = place;
            let mut at = WHOLE;
            loop {
                at = self.of.after(self.ty, &seq[place], at);
                place += 1;
                let aligns = |next: &Attr| self.aligns(next);
                if at == WHOLE || seq.get(place).is_none_or(aligns) {
                    break;
                }
            }
            match steps.last_mut() {
                Some(Step::Asked(_, to)) if *to == from => *to = place,
                _ => steps.push(Step::Asked(from, place)),
            }
        }
        steps
    }

    /// Whether a field that is there starts on a whole byte, whatever stands
    /// before it, and is always there.
    fn aligns(&self, attr: &Attr) -> bool {
        attr.cond.is_none()
            && attr.repeat.is_none()
            && self.of.after(self.ty, attr, Ends::Unknown) == WHOLE
    }

    /// Bits from a place on that take whole bytes, and the place after them.
    fn bits(&mut self, seq: &'a [Attr], from: usize) -> Option<(Bits, usize)> {
        let mut order = None;
        let (mut taken, mut all, mut place) = (0u32, Vec::new(), from);
        let numbered = self.fields.len();
        let found = loop {
            let attr = seq.get(place);
            let one = attr.and_then(|attr| match &attr.what {
                What::Bits { width, order: way }
                    if attr.cond.is_none() && attr.repeat.is_none() =>
                {
                    let way = way.or(self.bit_order()).unwrap_or(Order::Big);
                    (*order.get_or_insert(way) == way).then_some((*width, way))
                }
                _ => None,
            });
            let Some((width, way)) = one else {
                // The last bits of the last byte are of no field.
                let is_over = attr.is_some_and(|attr| self.aligns(attr));
                break is_over && taken > 0;
            };
            let is = |of: &Reading| {
                matches!(of, Reading::Bits { taken: at, width: wide, order }
                    if (u32::from(*at), *wide, *order) == (taken % 8, width, way))
            };
            let Some(field) = self.field(place, is) else {
                break false;
            };
            taken += u32::from(width);
            if taken > 64 {
                break false;
            }
            let field = self.numbered(field);
            all.push(Bit {
                place,
                field,
                width,
            });
            place += 1;
            if taken.is_multiple_of(8) {
                break true;
            }
        };
        if !found {
            self.fields.truncate(numbered);
            return None;
        }
        let bits = Bits {
            order: order?,
            bytes: taken.div_ceil(8) as usize,
            all,
        };
        Some((bits, place))
    }

    /// The order of the bits of the type, when one is said.
    fn bit_order(&self) -> Option<Order> {
        let mut ty = Some(self.ty);
        while let Some(one) = ty {
            if let Some(order) = self.of.ty(one).bit_endian {
                return Some(order);
            }
            ty = self.of.tree.nodes()[one].parent;
        }
        None
    }

    /// The field of the plan at a place, when `is` says so of one.
    fn field(&self, place: usize, is: impl Fn(&Reading) -> bool) -> Option<u32> {
        let all = self.of.fields.get(&(self.ty, place))?;
        let is = |id: &u32| is(&self.of.lowered.fields[*id as usize].reading);
        all.iter().copied().find(is)
    }

    fn numbered(&mut self, field: u32) -> usize {
        numbered(&mut self.fields, field)
    }

    /// A field that code writes.
    fn one(&mut self, attr: &'a Attr, place: usize) -> Option<One> {
        // It is told where it is under another structure.
        if attr.parent.is_some() {
            return None;
        }
        let mut asks = handed(attr).into_iter().chain(said(attr));
        if asks.any(|expr| self.of.waiting.is_in(expr)) {
            return None;
        }
        let cond = match &attr.cond {
            Some(cond) => Some(self.truth(cond, false)?),
            None => None,
        };
        let is_array = |of: &Reading| matches!(of, Reading::Array | Reading::Column { .. });
        let ends_at_one = matches!(attr.repeat, Some(Repeat::Until(_)));
        let mut array = None;
        if attr.repeat.is_some() {
            let field = self.field(place, is_array)?;
            let number = self.numbered(field);
            if let Reading::Column { each, .. } = self.of.lowered.fields[field as usize].reading {
                self.leaves.push(Leaf {
                    field: each,
                    ender: None,
                    is_whole: false,
                });
                return Some(One {
                    place,
                    cond,
                    array: Some(number),
                    ends_at_one,
                    item: Item::Column(self.leaves.len() - 1),
                });
            }
            array = Some(number);
        }
        let item = match &attr.what {
            What::Switch(choice) => self.choice(attr, place, choice)?,
            what => self.item(attr, place, what)?,
        };
        Some(One {
            place,
            cond,
            array,
            ends_at_one,
            item,
        })
    }

    fn choice(
        &mut self,
        attr: &'a Attr,
        place: usize,
        choice: &'a crate::model::Switch<What>,
    ) -> Option<Item> {
        let is_many = attr.repeat.is_some();
        let (on, is) = match self.text(&choice.on) {
            Some((way, place, is_ascii)) => (On::Text(way, place, is_ascii), None),
            None => {
                let (num, is) = self.num(&choice.on, is_many)?;
                (On::Number(num), Some(is))
            }
        };
        let is_ascii = matches!(on, On::Text(_, _, true));
        let (mut cases, mut other) = (Vec::new(), None);
        for (key, what) in &choice.cases {
            let key = match (key, is) {
                (None, _) => {
                    // The first without a key is taken.
                    if other.is_none() {
                        other = Some(self.item(attr, place, what));
                    }
                    continue;
                }
                (Some(Expr::Str(text)), None) if text.is_ascii() || !is_ascii => {
                    Key::Text(text.clone().into_bytes())
                }
                (Some(_), None) => return None,
                (Some(key), Some(is)) => match self.num(key, is_many)? {
                    (Num::Known(number), kind) if kind == is => Key::Number(number),
                    _ => return None,
                },
            };
            let item = self.item(attr, place, what);
            cases.push((key, item));
        }
        let other = match other {
            Some(Some(item)) => Other::Item(Box::new(item)),
            Some(None) => Other::Asked,
            // With no case, it is the bytes that it takes.
            None if attr.extent.is_some() => match self.item(attr, place, &What::Bytes) {
                Some(item) => Other::Item(Box::new(item)),
                None => Other::Asked,
            },
            None => Other::Nothing,
        };
        if other == Other::Asked && cases.iter().all(|(_, item)| item.is_none()) {
            return None;
        }
        Some(Item::Choice(Choice { on, cases, other }))
    }

    /// One thing that a field is, and that starts and ends on a whole byte.
    fn item(&mut self, attr: &'a Attr, place: usize, what: &'a What) -> Option<Item> {
        match what {
            What::User { path, args } => self.held(attr, place, path, args),
            What::Number(number) => self.number(attr, place, *number),
            What::Magic(_) | What::Bytes | What::Opaque | What::Str { .. } => {
                self.leaf(attr, place, what)
            }
            What::Bits { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Text(_)
            | What::Switch(_) => None,
        }
    }

    fn number(&mut self, attr: &'a Attr, place: usize, number: Number) -> Option<Item> {
        if attr.is_layered() {
            return None;
        }
        let endian = self.of.tree.endian(self.ty);
        let mut found = |prim: Prim| {
            let field = self.field(place, |of| *of == Reading::Number(prim))?;
            Some((prim, self.numbered(field)))
        };
        let numbers = match (number, endian) {
            (Number::Exact(prim), _) => Order2 {
                first: found(prim)?,
                other: None,
            },
            (_, Some((_, Endian::Fixed(order)))) => Order2 {
                first: found(number.prim(*order))?,
                other: None,
            },
            (_, Some((_, Endian::Switch(_)))) => Order2 {
                first: found(number.prim(Order::Little))?,
                other: Some(found(number.prim(Order::Big))?),
            },
            (_, None) => return None,
        };
        let is = attr.valid.as_ref().and_then(|valid| valid.eq.as_ref());
        let absent = match is {
            None => Absent::Free,
            Some(_) if numbers.first.0.kind() == Kind::Float => Absent::Asked,
            Some(is) => match self.num(is, attr.repeat.is_some()) {
                Some((is, Is::Int | Is::Enum(_))) => Absent::Is(is),
                _ => Absent::Asked,
            },
        };
        Some(Item::Number(numbers, absent))
    }

    fn leaf(&mut self, attr: &'a Attr, place: usize, what: &What) -> Option<Item> {
        if attr.is_decoded() {
            return None;
        }
        let is = |of: &Reading| match (what, of) {
            (What::Str { encoding, .. }, Reading::Text { encoding: is, .. }) => {
                let same = |name: &String| {
                    is.as_ref()
                        .is_some_and(|is| is.name().eq_ignore_ascii_case(name))
                };
                encoding.as_ref().is_none_or(same)
            }
            (What::Str { .. }, _) => false,
            (_, of) => matches!(of, Reading::Bytes(_)),
        };
        let field = self.field(place, is)?;
        let ender = ender(attr, what);
        let (plain, is_cut) = match &self.of.lowered.fields[field as usize].reading {
            Reading::Bytes(cut) => (Plain::Bytes, *cut != Default::default()),
            Reading::Text { cut, encoding } => {
                let known = encoding.as_ref().and_then(|name| name.known());
                let plain = match known {
                    Some(Encoding::Utf8) => Plain::Text,
                    _ => Plain::No,
                };
                (plain, *cut != Default::default())
            }
            _ => (Plain::No, true),
        };
        let room = match &attr.extent {
            _ if !is_cut => Room::Open,
            Some(Extent::Sized {
                size: Size::ToEnd, ..
            }) => Room::Left,
            Some(Extent::Sized {
                size: Size::Bytes(size),
                ..
            }) => Room::Sized(self.whole(size, attr.repeat.is_some())?),
            _ => Room::Open,
        };
        let plain = match is_cut || ender.is_some() {
            true => Plain::No,
            false => plain,
        };
        self.leaves.push(Leaf {
            field,
            ender,
            is_whole: !is_cut,
        });
        Some(Item::Leaf(self.leaves.len() - 1, plain, room))
    }

    fn held(
        &mut self,
        attr: &'a Attr,
        place: usize,
        path: &[String],
        args: &'a [Expr],
    ) -> Option<Item> {
        let held = self.of.named(self.ty, path)?;
        let is_many = attr.repeat.is_some();
        let is_bound = attr.extent.is_some() || attr.process.is_some();
        if self.of.ragged[held] && !is_bound {
            return None;
        }
        let field = self.field(place, |of| *of == Reading::Structure)?;
        let field = self.numbered(field);
        let params = &self.of.ty(held).params;
        let mut handed = Vec::with_capacity(params.len());
        for (index, param) in params.iter().enumerate() {
            let is = self.kind(&self.of.typing.param(held, param));
            let arg = args.get(index);
            let num = arg.and_then(|arg| self.num(arg, is_many));
            let num = num.filter(|(_, kind)| match (is, kind) {
                (Some(Is::Int), Is::Int) | (Some(Is::Enum(_)), Is::Int) => true,
                (is, kind) => is == Some(*kind),
            });
            handed.push(num.map(|(num, _)| num));
        }
        let window = match is_bound {
            false => None,
            true => {
                let undo = match &attr.process {
                    None => None,
                    Some(Process::Zlib) => Some(Undo::Zlib),
                    Some(Process::Xor(Expr::Int(key))) => Some(Undo::Xor(vec![*key as u8])),
                    Some(_) => return None,
                };
                let room = match &attr.extent {
                    // How long what it decodes to is, nothing says.
                    _ if undo.is_some() || attr.is_layered() => Room::Open,
                    Some(Extent::Sized {
                        size: Size::ToEnd, ..
                    }) => Room::Left,
                    Some(Extent::Sized {
                        size: Size::Bytes(size),
                        ..
                    }) => Room::Sized(self.whole(size, is_many)?),
                    _ => Room::Open,
                };
                self.windows.push(Window {
                    extent: attr.extent.clone(),
                    undo,
                    is_layered: attr.is_layered(),
                });
                Some((self.windows.len() - 1, room))
            }
        };
        Some(Item::Held(Held {
            field,
            ty: numbered(&mut self.types, held),
            params: handed,
            window,
        }))
    }
}
