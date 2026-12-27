//! What a model can hold and no description that is read does: an
//! expression or a field that holds itself deeper than the core reads, and
//! a number of a width that there is none of.
//!
//! Nothing here calls itself: what stands so deep that a function which does
//! would not come back from it is an error, and not a crash.

use trame_core::expr::{Expr, MAX_DEPTH};
use trame_core::model::store::{
    MAX_ARRAY_DEPTH, MAX_TEXT_DEPTH, MAX_TYPE_ARG_DEPTH, MAX_TYPE_DEPTH,
};
use trame_core::model::{
    Attr, Endian, Extent, InstanceBody, Joined, Layer, Library, Number, Process, Quantity,
    Relation, Repeat, Size, Switch, Text, Type, ValueType, What,
};
use trame_core::prim::Prim;

use crate::rules::{Unscored, no};

/// How deep what a field is may be: pieces of text in one another, in types
/// handed to composites, in the case of a switch.
const DEEPEST: usize = MAX_TEXT_DEPTH + MAX_TYPE_ARG_DEPTH + 1;

/// Whether nothing of a description stands deeper than what the core reads,
/// and its numbers are numbers that there are.
pub(crate) fn within(library: &Library) -> Result<(), Unscored> {
    let mut types: Vec<(&Type, usize)> = library.roots.iter().map(|ty| (ty, 0)).collect();
    while let Some((ty, deep)) = types.pop() {
        if deep > MAX_TYPE_DEPTH {
            let what = format!("types nested more than {MAX_TYPE_DEPTH} deep");
            return Err(no(what, &ty.id));
        }
        types.extend(ty.types.iter().map(|inner| (inner, deep + 1)));
        for param in &ty.params {
            let (mut value, mut deep) = (param.ty.as_ref(), 0);
            while let Some(ValueType::Array(of)) = value {
                (value, deep) = (Some(&**of), deep + 1);
            }
            if deep > MAX_ARRAY_DEPTH {
                let what = format!("arrays nested more than {MAX_ARRAY_DEPTH} deep");
                return Err(no(what, &ty.id));
            }
        }
        let mut exprs = Vec::new();
        if let Some(Endian::Switch(choice)) = &ty.endian {
            exprs.extend(choice.exprs());
        }
        let mut attrs: Vec<(&Attr, usize)> = ty.seq.iter().map(|attr| (attr, 0)).collect();
        for instance in &ty.instances {
            match &instance.body {
                InstanceBody::Value { value, cond, .. } => {
                    exprs.push(value);
                    exprs.extend(cond);
                }
                InstanceBody::Read { pos, io, attr } => {
                    exprs.extend(pos.iter().chain(io));
                    attrs.push((attr, 0));
                }
            }
        }
        while let Some((attr, deep)) = attrs.pop() {
            around(attr, &mut exprs);
            let mut whats = vec![(&attr.what, deep)];
            while let Some((what, deep)) = whats.pop() {
                if deep > DEEPEST {
                    let what = format!("a field that holds others more than {DEEPEST} deep");
                    return Err(no(what, &ty.id));
                }
                match what {
                    What::Number(Number::Default { kind, bytes }) => {
                        let is = |prim: &Prim| (prim.kind(), prim.size()) == (*kind, *bytes);
                        if !Prim::ALL.iter().any(is) {
                            return Err(no(format!("a number of {bytes} bytes"), &ty.id));
                        }
                    }
                    What::User { args, .. } => exprs.extend(args),
                    What::Composite { args, types, .. } => {
                        exprs.extend(args);
                        whats.extend(types.iter().map(|one| (one, deep + 1)));
                    }
                    What::Switch(choice) => {
                        exprs.extend(Switch::exprs(choice));
                        whats.extend(choice.cases.iter().map(|(_, one)| (one, deep + 1)));
                    }
                    What::Text(Text::Choice(alternatives)) => {
                        attrs.extend(alternatives.iter().map(|one| (one, deep + 1)));
                    }
                    What::Text(Text::Ahead(one) | Text::Not(one)) => whats.push((one, deep + 1)),
                    What::Text(Text::Run { .. })
                    | What::Magic(_)
                    | What::Bytes
                    | What::Str { .. }
                    | What::Number(Number::Exact(_))
                    | What::Bits { .. }
                    | What::TypeParam(_)
                    | What::Opaque => {}
                }
            }
        }
        let mut left: Vec<(&Expr, usize)> = exprs.into_iter().map(|expr| (expr, 1)).collect();
        while let Some((expr, deep)) = left.pop() {
            if deep > MAX_DEPTH {
                let what = format!("an expression more than {MAX_DEPTH} deep");
                return Err(no(what, &ty.id));
            }
            left.extend(expr.parts().into_iter().map(|part| (part, deep + 1)));
        }
    }
    Ok(())
}

/// The expressions that a field says beside what it is.
fn around<'a>(attr: &'a Attr, to: &mut Vec<&'a Expr>) {
    let Attr {
        id: _,
        what: _,
        extent,
        process,
        enum_name: _,
        valid,
        repeat,
        cond,
        parent,
        relation,
        layers,
        joined,
        means: _,
        evidence: _,
    } = attr;
    match extent {
        Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) => to.push(size),
        Some(Extent::Sized {
            size: Size::ToEnd, ..
        })
        | Some(Extent::Terminated(_))
        | None => {}
    }
    match process {
        Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => to.push(by),
        Some(Process::Custom { args, .. }) => to.extend(args),
        Some(Process::Zlib) | None => {}
    }
    if let Some(valid) = valid {
        let one = [&valid.eq, &valid.min, &valid.max, &valid.expr];
        to.extend(one.into_iter().flatten().chain(&valid.any_of));
    }
    match repeat {
        Some(Repeat::Times(expr) | Repeat::Until(expr)) => to.push(expr),
        Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
    }
    to.extend(cond.iter().chain(parent));
    if let Some(Relation {
        of, value, cond, ..
    }) = relation
    {
        to.push(value);
        to.extend(cond);
        for quantity in of {
            match quantity {
                Quantity::Len(region) | Quantity::Checksum { region, .. } => {
                    to.extend([&region.first, &region.last]);
                }
                Quantity::Count(field) | Quantity::Offset(field) => to.push(field),
            }
        }
    }
    to.extend(layers.iter().flat_map(Layer::exprs));
    to.extend(joined.iter().flat_map(Joined::exprs));
}
