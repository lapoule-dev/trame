//! What each key wants, over a whole library.

use std::collections::HashMap;

use super::wrong::path;
use super::{Fault, Kind, Scope, Step, Typing, Wrong};
use crate::encoding::Encoding;
use crate::expr::Expr;
use crate::model::store::MAX_TEXT_DEPTH;
use crate::model::{
    Attr, Endian, Extent, Instance, InstanceBody, Joined, Number, Path, Process, Repeat, Size,
    Switch, Text, Type, Valid, What,
};

/// What a key wants of the value it is given.
struct Want {
    said: &'static str,
    fits: fn(&Kind) -> bool,
}

const WHOLE: Want = Want {
    said: "a whole number",
    fits: |kind| kind.is_whole(),
};
const CONDITION: Want = Want {
    said: "a boolean",
    fits: |kind| kind.is_condition(),
};
const STREAM: Want = Want {
    said: "a stream",
    fits: |kind| matches!(kind, Kind::Stream | Kind::Unknown),
};
const PARENT: Want = Want {
    said: "a structure, or `false`",
    fits: |kind| kind.is_structure(),
};
const BYTES: Want = Want {
    said: "bytes",
    fits: |kind| matches!(kind, Kind::Bytes | Kind::Unknown),
};
const KEY: Want = Want {
    said: "a whole number or bytes",
    fits: |kind| match kind {
        Kind::Int | Kind::Bytes | Kind::Numbers | Kind::Unknown => true,
        Kind::List(of) => of.is_whole(),
        _ => false,
    },
};
const ANYTHING: Want = Want {
    said: "a value",
    fits: |_| true,
};

/// The faults found so far, and where the check is.
struct Check<'t, 'a> {
    typing: &'t Typing<'a>,
    /// The type looked at, and the way from it to what is looked at.
    ty: usize,
    at: Vec<Step>,
    faults: Vec<Fault>,
}

impl<'a> Typing<'a> {
    /// Everything wrong in the library, as [`super::faults`] says.
    pub fn faults(&self) -> Vec<Fault> {
        let mut check = Check {
            typing: self,
            ty: 0,
            at: Vec::new(),
            faults: Vec::new(),
        };
        for (ty, node) in self.tree().nodes().iter().enumerate() {
            check.ty = ty;
            check.type_of(node.ty);
        }
        check.faults
    }
}

fn key(name: &'static str) -> Step {
    Step::Key(name)
}

impl<'a> Check<'_, 'a> {
    /// Tells what is wrong with what is looked at.
    fn tell(&mut self, wrong: Wrong) {
        let mut at = self.typing.way(self.ty);
        at.extend_from_slice(&self.at);
        self.faults.push(Fault {
            file: self.typing.tree().nodes()[self.ty].file,
            at,
            wrong,
        });
    }

    /// Does something one step further.
    fn under(&mut self, step: Step, check: impl FnOnce(&mut Self)) {
        self.at.push(step);
        check(self);
        self.at.pop();
    }

    /// Tells what is wrong with something, if anything is.
    fn hold(&mut self, held: Result<(), Wrong>) {
        if let Err(wrong) = held {
            self.tell(wrong);
        }
    }

    /// What an expression is, told and nothing when it has a fault.
    fn kind(&mut self, scope: &Scope<'a>, expr: &Expr) -> Option<Kind<'a>> {
        self.typing.kind(scope, expr).map_or_else(
            |wrong| {
                self.tell(wrong);
                None
            },
            Some,
        )
    }

    /// That what stands under a key is what the key wants.
    fn want(&mut self, name: &'static str, scope: &Scope<'a>, expr: &Expr, want: &Want) {
        self.under(key(name), |check| check.wanted(scope, expr, want));
    }

    fn wanted(&mut self, scope: &Scope<'a>, expr: &Expr, want: &Want) {
        if let Some(kind) = self.kind(scope, expr).filter(|kind| !(want.fits)(kind)) {
            self.tell(Wrong::Wanted {
                wanted: want.said,
                is: self.typing.said(&kind),
            });
        }
    }

    fn type_of(&mut self, ty: &'a Type) {
        self.under(key("meta"), |check| {
            if let Some(encoding) = &ty.encoding {
                check.under(key("encoding"), |check| check.encoding(encoding));
            }
            if let Some(Endian::Switch(switch)) = &ty.endian {
                check.under(key("endian"), |check| {
                    check.switch(switch, |_, _, _| {});
                });
            }
        });
        // Where each name is first given.
        let mut names = HashMap::new();
        for (index, param) in ty.params.iter().enumerate() {
            self.at = vec![key("params"), Step::Item(index)];
            self.under(key("id"), |check| check.id(&param.id, &mut names));
            if let Some(value) = &param.ty {
                let found = self.typing.value_type(self.ty, value);
                self.under(key("type"), |check| check.hold(found.map(|_| ())));
            }
            self.enum_of(param.enum_name.as_ref());
            if let (Some(_), Some(value)) = (&param.enum_name, &param.ty) {
                let is = self.typing.value_type(self.ty, value);
                self.names_whole(&is.unwrap_or(Kind::Unknown));
            }
        }
        for (index, attr) in ty.seq.iter().enumerate() {
            self.at = vec![key("seq"), Step::Item(index)];
            if let Some(id) = &attr.id {
                self.under(key("id"), |check| check.id(id, &mut names));
            }
            self.field(attr, 0);
        }
        for instance in &ty.instances {
            self.at = vec![key("instances"), Step::Name(instance.id.clone())];
            self.id(&instance.id, &mut names);
            self.instance(instance);
        }
        for one in &ty.enums {
            self.at = vec![key("enums"), Step::Name(one.id.clone())];
            let mut labels = HashMap::new();
            for (index, (value, label)) in one.values.iter().enumerate() {
                self.under(Step::Entry(index, value.to_string()), |check| {
                    check.id(label, &mut labels);
                });
            }
        }
        self.at.clear();
        self.better_names(ty);
    }

    /// That a name is given once.
    fn id<'n>(&mut self, id: &'n str, names: &mut HashMap<&'n str, Vec<Step>>) {
        match names.get(id) {
            Some(first) => {
                let mut way = self.typing.way(self.ty);
                way.extend_from_slice(first);
                self.tell(Wrong::NameTwice {
                    name: id.to_string(),
                    first: path(&way),
                });
            }
            None => {
                names.insert(id, self.at.clone());
            }
        }
    }

    /// How an encoding is named. That no engine reads it is not said here.
    fn encoding(&mut self, name: &str) {
        match (Encoding::named(name), usual_name(name)) {
            (None, _) => self.tell(Wrong::NoSuchEncoding(name.to_string())),
            (Some(_), Some(usual)) if usual != name => self.tell(Wrong::EncodingName {
                name: name.to_string(),
                usual,
            }),
            _ => {}
        }
    }

    fn enum_of(&mut self, path: Option<&Path>) {
        if let Some(path) = path {
            let found = self.typing.enum_named(self.ty, path);
            self.under(key("enum"), |check| check.hold(found.map(|_| ())));
        }
    }

    /// That what an enum is on is a whole number: a bit is one.
    fn names_whole(&mut self, is: &Kind<'a>) {
        if !is.is_whole() && !matches!(is, Kind::Bool) {
            let is = self.typing.said(is);
            self.under(key("enum"), |check| check.tell(Wrong::EnumOf(is)));
        }
    }

    /// A switch: what it looks at, that each key compares with it, and what
    /// each case holds, with what `_on` is there.
    fn switch<T>(
        &mut self,
        switch: &'a Switch<T>,
        mut held: impl FnMut(&mut Self, &'a T, &Scope<'a>),
    ) {
        let mut on = None;
        self.under(key("switch-on"), |check| {
            on = check.kind(&Scope::of(check.ty), &switch.on);
        });
        let mut scope = Scope::of(self.ty);
        scope.on = Some(on.unwrap_or(Kind::Unknown));
        self.at.push(key("cases"));
        for (index, (case, holds)) in switch.cases.iter().enumerate() {
            let shown = case.as_ref().map_or("_".into(), Expr::to_string);
            self.under(Step::Entry(index, shown), |check| {
                if let Some(case) = case {
                    check.compares(&scope, scope.on.as_ref(), case);
                }
                held(check, holds, &scope);
            });
        }
        self.at.pop();
    }

    /// That an expression is compared with a value of a kind.
    fn compares(&mut self, scope: &Scope<'a>, with: Option<&Kind<'a>>, expr: &Expr) {
        if let Some(kind) = self.kind(scope, expr) {
            let with = with.unwrap_or(&Kind::Unknown);
            self.hold(self.typing.compared(with, &kind, false));
        }
    }

    /// What a field holds.
    fn content(&mut self, what: &'a What, scope: &Scope<'a>, depth: usize) {
        match what {
            What::Number(Number::Default { .. })
                if self.typing.tree().endian(self.ty).is_none() =>
            {
                self.tell(Wrong::NoByteOrder);
            }
            What::User { path, args } => self.used(path, args, scope),
            What::Composite { args, .. } => {
                for arg in args {
                    self.kind(scope, arg);
                }
            }
            What::Switch(switch) => self.switch(switch, |check, case, scope| {
                // A case is never a switch itself.
                if !matches!(case, What::Switch(_)) {
                    check.content(case, scope, depth);
                }
            }),
            What::Text(text) => self.text(text, scope, depth + 1),
            _ => {}
        }
    }

    /// What a text holds, `depth` texts deep in the field.
    fn text(&mut self, text: &'a Text, scope: &Scope<'a>, depth: usize) {
        if depth > MAX_TEXT_DEPTH {
            return self.tell(Wrong::TooDeep);
        }
        match text {
            Text::Run { .. } => {}
            Text::Choice(among) => {
                for (index, one) in among.iter().enumerate() {
                    self.under(Step::Item(index), |check| check.field(one, depth));
                }
            }
            Text::Ahead(what) | Text::Not(what) => self.content(what, scope, depth),
        }
    }

    /// A type that is read, and what it is given.
    fn used(&mut self, path: &Path, args: &[Expr], scope: &Scope<'a>) {
        let found = match self.typing.type_named(self.ty, path) {
            Ok(Kind::Struct(found)) => Some(found),
            Ok(_) => None,
            Err(wrong) => {
                self.tell(wrong);
                None
            }
        };
        let params = found.map(|found| (found, &self.typing.tree().nodes()[found].ty.params));
        if let Some((_, params)) = params
            && params.len() != args.len()
        {
            return self.tell(Wrong::Count {
                wanted: params.len(),
                given: args.len(),
            });
        }
        for (index, arg) in args.iter().enumerate() {
            let Some(is) = self.kind(scope, arg) else {
                continue;
            };
            let Some((found, params)) = params else {
                continue;
            };
            let param = &params[index];
            let wanted = self.typing.param(found, param);
            if !self.typing.fits(&is, &wanted) {
                self.tell(Wrong::Param {
                    name: param.id.clone(),
                    wanted: self.typing.said(&wanted),
                    is: self.typing.said(&is),
                });
            }
        }
    }

    /// A field, or an instance that is read, `depth` texts deep.
    fn field(&mut self, attr: &'a Attr, depth: usize) {
        let scope = Scope::of(self.ty);
        self.strings(&attr.what);
        self.under(key("type"), |check| {
            check.content(&attr.what, &scope, depth)
        });
        if let Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) = &attr.extent
        {
            self.want("size", &scope, size, &WHOLE);
        }
        self.under(key("process"), |check| match &attr.process {
            Some(Process::Xor(by)) => check.wanted(&scope, by, &KEY),
            Some(Process::Rol(by) | Process::Ror(by)) => check.wanted(&scope, by, &WHOLE),
            Some(Process::Custom { args, .. }) => {
                for arg in args {
                    check.wanted(&scope, arg, &ANYTHING);
                }
            }
            Some(Process::Zlib) | None => {}
        });
        self.under(key("-layers"), |check| {
            for (index, layer) in attr.layers.iter().enumerate() {
                let Some(choice) = layer.codec.choice() else {
                    continue;
                };
                check.under(Step::Item(index), |check| {
                    check.switch(choice, |_, _, _| {});
                });
            }
        });
        if let Some(joined) = &attr.joined {
            self.under(key("-join"), |check| check.joined(joined));
        }
        self.enum_of(attr.enum_name.as_ref());
        if attr.enum_name.is_some() {
            let cases = match &attr.what {
                What::Switch(switch) => switch.cases.iter().map(|(_, case)| case).collect(),
                what => vec![what],
            };
            let mut kinds = cases
                .into_iter()
                .map(|what| self.typing.content(self.ty, what));
            let not_whole = |kind: &Kind| !kind.is_whole() && !matches!(kind, Kind::Bool);
            if let Some(kind) = kinds.find(not_whole) {
                self.names_whole(&kind);
            }
        }
        let element = Scope {
            element: Some(self.typing.element(self.ty, attr)),
            read: Some(attr),
            ..scope.clone()
        };
        match &attr.repeat {
            Some(Repeat::Times(count)) => self.want("repeat-expr", &scope, count, &WHOLE),
            Some(Repeat::Until(until)) => self.want("repeat-until", &element, until, &CONDITION),
            Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
        }
        if let Some(cond) = &attr.cond {
            self.want("if", &scope, cond, &CONDITION);
        }
        match &attr.parent {
            None | Some(Expr::Bool(false)) => {}
            Some(parent) => self.want("parent", &scope, parent, &PARENT),
        }
        if let Some(valid) = &attr.valid {
            self.under(key("valid"), |check| {
                check.valid(valid, &element, attr.enum_name.is_some());
            });
        }
    }

    /// The elements whose bytes are one stream.
    fn joined(&mut self, joined: &Joined) {
        let scope = Scope::of(self.ty);
        let mut element = Kind::Unknown;
        self.under(key("of"), |check| match check.kind(&scope, &joined.of) {
            Some(Kind::List(of)) => element = *of,
            Some(Kind::Unknown) | None => {}
            Some(kind) => check.tell(Wrong::Wanted {
                wanted: "a list",
                is: check.typing.said(&kind),
            }),
        });
        let element = Scope {
            element: Some(element),
            ..scope
        };
        self.want("each", &element, &joined.each, &BYTES);
        if let Some(cond) = &joined.cond {
            self.want("if", &element, cond, &CONDITION);
        }
    }

    /// The encodings of the strings that a field holds: that each has one,
    /// which is said where the field is, and how the field names it.
    fn strings(&mut self, what: &'a What) {
        let cases: Vec<&What> = match what {
            What::Switch(switch) => switch.cases.iter().map(|(_, case)| case).collect(),
            what => vec![what],
        };
        let mut encodings = cases.into_iter().filter_map(|what| match what {
            What::Str { encoding, .. } => Some(encoding.as_deref()),
            _ => None,
        });
        // The field says one for all its cases.
        match encodings.next() {
            Some(Some(name)) => {
                self.under(key("encoding"), |check| check.encoding(name));
            }
            Some(None) if self.typing.tree().encoding(self.ty).is_none() => {
                self.tell(Wrong::NoEncoding);
            }
            _ => {}
        }
    }

    fn valid(&mut self, valid: &Valid, scope: &Scope<'a>, has_enum: bool) {
        let with = scope.element.as_ref();
        for (name, bound) in [("eq", &valid.eq), ("min", &valid.min), ("max", &valid.max)] {
            if let Some(bound) = bound {
                self.under(key(name), |check| check.compares(scope, with, bound));
            }
        }
        self.at.push(key("any-of"));
        for (index, one) in valid.any_of.iter().enumerate() {
            self.under(Step::Item(index), |check| check.compares(scope, with, one));
        }
        self.at.pop();
        if let Some(expr) = &valid.expr {
            self.want("expr", scope, expr, &CONDITION);
        }
        if valid.in_enum && !has_enum {
            self.under(key("in-enum"), |check| check.tell(Wrong::InNoEnum));
        }
    }

    fn instance(&mut self, instance: &'a Instance) {
        let scope = Scope::of(self.ty);
        match &instance.body {
            InstanceBody::Value {
                value,
                enum_name,
                cond,
                ..
            } => {
                let mut kind = None;
                self.under(key("value"), |check| kind = check.kind(&scope, value));
                self.enum_of(enum_name.as_ref());
                if let (Some(_), Some(kind)) = (enum_name, &kind) {
                    self.names_whole(kind);
                }
                if let Some(cond) = cond {
                    self.want("if", &scope, cond, &CONDITION);
                }
            }
            InstanceBody::Read { pos, io, attr } => {
                if let Some(pos) = pos {
                    self.want("pos", &scope, pos, &WHOLE);
                }
                if let Some(io) = io {
                    self.want("io", &scope, io, &STREAM);
                }
                self.field(attr, 0);
            }
        }
    }

    /// The names of what is the size of a field, or how many times it is
    /// read, when the field names it alone: `len_` and `num_` before the
    /// name of the field is how the style guide of Kaitai writes them.
    fn better_names(&mut self, ty: &'a Type) {
        let read = ty.instances.iter().filter_map(|one| match &one.body {
            InstanceBody::Read { attr, .. } => Some((one.id.as_str(), &**attr)),
            InstanceBody::Value { .. } => None,
        });
        let fields = ty
            .seq
            .iter()
            .filter_map(|one| Some((one.id.as_deref()?, one)));
        let all: Vec<(&str, &Attr)> = fields.chain(read).collect();
        for &(field, attr) in &all {
            let size = match (&attr.extent, &attr.what) {
                (
                    Some(Extent::Sized {
                        size: Size::Bytes(size),
                        ..
                    }),
                    What::Bytes | What::User { .. },
                ) => Some(size),
                _ => None,
            };
            self.better_name(ty, size, "len", "the size of", field);
        }
        for &(field, attr) in &all {
            let count = match &attr.repeat {
                Some(Repeat::Times(count)) => Some(count),
                _ => None,
            };
            self.better_name(ty, count, "num", "the count of", field);
        }
    }

    fn better_name(
        &mut self,
        ty: &Type,
        by: Option<&Expr>,
        prefix: &str,
        why: &'static str,
        field: &str,
    ) {
        let Some(Expr::Name(name)) = by else {
            return;
        };
        let better = format!("{prefix}_{field}");
        let Some(at) = place_of(ty, name).filter(|_| *name != better) else {
            return;
        };
        self.at = at;
        self.tell(Wrong::BetterName {
            name: name.clone(),
            better,
            why,
            field: field.to_string(),
        });
        self.at.clear();
    }
}

/// Where a type gives a name.
fn place_of(ty: &Type, name: &str) -> Option<Vec<Step>> {
    let field = |one: &Attr| one.id.as_deref() == Some(name);
    if let Some(index) = ty.seq.iter().position(field) {
        return Some(vec![key("seq"), Step::Item(index), key("id")]);
    }
    if let Some(index) = ty.params.iter().position(|one| one.id == name) {
        return Some(vec![key("params"), Step::Item(index), key("id")]);
    }
    let instance = ty.instances.iter().find(|one| one.id == name)?;
    Some(vec![key("instances"), Step::Name(instance.id.clone())])
}

/// The name that descriptions usually give an encoding, for those that have
/// one: the style guide of Kaitai lists them.
fn usual_name(name: &str) -> Option<&'static str> {
    // Code page 932 is read as Shift_JIS is, and is not another name of it.
    if name.contains("932") || name.to_ascii_uppercase().contains("31J") {
        return None;
    }
    let found = Encoding::named(name)?;
    USUAL
        .iter()
        .find(|(encoding, _)| *encoding == found)
        .map(|(_, usual)| *usual)
}

const USUAL: [(Encoding, &str); 35] = [
    (Encoding::Ascii, "ASCII"),
    (Encoding::Utf8, "UTF-8"),
    (Encoding::Utf16Be, "UTF-16BE"),
    (Encoding::Utf16Le, "UTF-16LE"),
    (Encoding::Utf32Be, "UTF-32BE"),
    (Encoding::Utf32Le, "UTF-32LE"),
    (Encoding::Latin1, "ISO-8859-1"),
    (Encoding::Iso8859_2, "ISO-8859-2"),
    (Encoding::Iso8859_3, "ISO-8859-3"),
    (Encoding::Iso8859_4, "ISO-8859-4"),
    (Encoding::Iso8859_5, "ISO-8859-5"),
    (Encoding::Iso8859_6, "ISO-8859-6"),
    (Encoding::Iso8859_7, "ISO-8859-7"),
    (Encoding::Iso8859_8, "ISO-8859-8"),
    (Encoding::Iso8859_9, "ISO-8859-9"),
    (Encoding::Iso8859_10, "ISO-8859-10"),
    (Encoding::Iso8859_11, "ISO-8859-11"),
    (Encoding::Iso8859_13, "ISO-8859-13"),
    (Encoding::Iso8859_14, "ISO-8859-14"),
    (Encoding::Iso8859_15, "ISO-8859-15"),
    (Encoding::Iso8859_16, "ISO-8859-16"),
    (Encoding::Windows1250, "windows-1250"),
    (Encoding::Windows1251, "windows-1251"),
    (Encoding::Windows1252, "windows-1252"),
    (Encoding::Windows1253, "windows-1253"),
    (Encoding::Windows1254, "windows-1254"),
    (Encoding::Windows1255, "windows-1255"),
    (Encoding::Windows1256, "windows-1256"),
    (Encoding::Windows1257, "windows-1257"),
    (Encoding::Windows1258, "windows-1258"),
    (Encoding::Ibm437, "IBM437"),
    (Encoding::Ibm866, "IBM866"),
    (Encoding::ShiftJis, "Shift_JIS"),
    (Encoding::Big5, "Big5"),
    (Encoding::EucKr, "EUC-KR"),
];
