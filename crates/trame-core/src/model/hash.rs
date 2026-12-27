//! The content hash of each type of a library: of its structure, with no
//! data (brief, section 5.3). Two types with the same hash read the same
//! way. Two types that read the same may hash differently.
//!
//! What a hash covers is the parameters, the sequence and the instances of
//! a type, in order, with every name that an expression or the data can
//! use. It does not cover the evidence for any node, the id of the type,
//! the ids of types and enums (a reference is written as what it refers
//! to), the types and enums that nothing refers to, the imports, or the
//! file a type stands in. What a type inherits (byte order, bit order,
//! encoding) is written where it is used. A byte order chosen by a value is
//! also written for the type that declares it, which reads nothing when no
//! case holds.
//!
//! Of the type parameters of a composite, their number is covered, and not
//! their names: where one is used, its place among them is written. What a
//! use gives for them is written as a field would hold it, so that a type
//! is its content there too, under whatever name. A type given may lead back
//! to the composite that writes the use, by its name: they are then of one
//! component, as any types that refer to each other. By hash it cannot: the
//! hash would have to be known before what it is the hash of.
//!
//! Types that refer to each other, in cycles, form a component, and
//! components are hashed callees first. The hash of a type is that of the
//! version line, then of the writings of the types of its component that it
//! reaches, breadth first in the order they are referred to: a type outside
//! the component is written as its hash, one inside as its number in that
//! order. So the cost of a component grows as the square of its size: each
//! of its types has all of it written.
//!
//! Nothing recurses over the graph of the types or over their nesting. The
//! writing recurses over the nesting of one expression, which the parser of
//! [`crate::expr`] bounds by [`crate::expr::MAX_DEPTH`], and of one switch,
//! whose cases are never switches. A structure built by hand that nests
//! either deeper is recursed over as deep. Text that nests in one field
//! ([`super::Text`]) is recursed over to [`MAX_TEXT_DEPTH`], and types given
//! to composites inside one another to [`MAX_TYPE_ARG_DEPTH`]; what is
//! deeper is put aside and written after the type, in the order it was met.
//!
//! The writing is fixed: one byte says what comes, and whatever has a
//! length is preceded by it, so no two structures are written the same way.
//! Changing it changes every hash: what was cached then starts again from
//! nothing.

use std::collections::{HashMap, VecDeque};

use super::enrich::to_bitmap;
use super::store::{MAX_TEXT_DEPTH, MAX_TYPE_ARG_DEPTH};
use super::tree::Tree;
use super::{
    Alphabet, Attr, Codec, Coding, Constant, Endian, Enum, Extent, Instance, InstanceBody, Joined,
    Knob, Layer, Level, Library, Meaning, Number, Own, Param, Path, Process, Quantity, Region,
    Relation, Repeat, Setting, Size, Switch, Terminator, Text, Valid, ValueType, What,
};
use crate::expr::{BinOp, Expr, UnOp};
use crate::hash::Hash;
use crate::prim::{Kind, Order, Prim};

const VERSION: &[u8] = b"trame node 1\n";

/// Before a codec that a value chooses, where the tag of a fixed one stands.
const CHOSEN_CODEC: u8 = 11;

/// The hash of each type of a [`Tree`], at the same indices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hashes {
    of: Vec<Hash>,
}

impl Hashes {
    pub fn of(tree: &Tree) -> Hashes {
        let mut enums = HashMap::new();
        let writings: Vec<Writing> = (0..tree.nodes().len())
            .map(|ty| {
                let mut writer = Writer {
                    tree,
                    ty,
                    enums: &mut enums,
                    writing: Writing::default(),
                    depth: 0,
                    given: 0,
                    deeper: VecDeque::new(),
                };
                writer.ty();
                writer.writing
            })
            .collect();
        let refs: Vec<Vec<usize>> = writings
            .iter()
            .map(|writing| writing.holes.iter().map(|&(_, target)| target).collect())
            .collect();
        Hashes {
            of: hashed(&writings, &components(&refs)),
        }
    }

    pub fn get(&self, ty: usize) -> Hash {
        self.of[ty]
    }

    /// The description whose root has this hash: what a
    /// [`super::What::Composite`] refers to.
    pub fn root(&self, tree: &Tree, hash: Hash) -> Option<usize> {
        let is = |&root: &usize| self.of[root] == hash;
        tree.roots().iter().copied().find(is)
    }
}

impl Library {
    /// The hash of the first root. A library with no description hashes as
    /// nothing written.
    pub fn hash(&self) -> Hash {
        let tree = Tree::new(self);
        match tree.roots().first() {
            Some(&root) => Hashes::of(&tree).get(root),
            None => Hash::of(VERSION),
        }
    }
}

/// The type that `.as<...>` names from a type, when it names one: for
/// [`super::deps`], which resolves names as the hashes do.
pub(super) fn cast_target(tree: &Tree, ty: usize, written: &str) -> Option<usize> {
    let mut writer = Writer {
        tree,
        ty,
        enums: &mut HashMap::new(),
        writing: Writing::default(),
        depth: 0,
        given: 0,
        deeper: VecDeque::new(),
    };
    writer.cast(written);
    writer.writing.holes.first().map(|&(_, target)| target)
}

/// The type that `sizeof<...>` names, likewise.
pub(super) fn sizeof_target(tree: &Tree, ty: usize, name: &str) -> Option<usize> {
    let writer = Writer {
        tree,
        ty,
        enums: &mut HashMap::new(),
        writing: Writing::default(),
        depth: 0,
        given: 0,
        deeper: VecDeque::new(),
    };
    writer.named(name)
}

/// Whether a name is a number or bits, which no type of that name takes
/// the place of.
fn number_or_bits(name: &str) -> bool {
    let number = |order: &str| Prim::from_name(&format!("{name}{order}"));
    let bits = name.strip_prefix('b').is_some_and(|rest| {
        let order = rest.strip_suffix("le").or(rest.strip_suffix("be"));
        order.unwrap_or(rest).parse::<u64>().is_ok()
    });
    bits || number("").or_else(|| number("le")).is_some()
}

/// Whether `.as<...>` gives a name a meaning of its own, whatever types
/// there are.
fn cast_word(name: &str) -> bool {
    matches!(name, "bool" | "str" | "bytes" | "struct" | "io" | "any")
}

/// Whether a name is one of the language: for [`super::deps`], which does
/// not list such a name among those that name nothing.
pub(super) fn of_the_language(name: &str) -> bool {
    number_or_bits(name) || cast_word(name)
}

/// The writing of one type, but for its references to types: each is a
/// hole, filled according to the component it is written for.
#[derive(Default)]
struct Writing {
    out: Vec<u8>,
    /// Where each reference goes in `out`, and the type it is to.
    holes: Vec<(usize, usize)>,
}

/// The hash of each type, from its writing. `components` come callees
/// first.
fn hashed(writings: &[Writing], components: &[Vec<usize>]) -> Vec<Hash> {
    let mut hashes = vec![Hash::from_bytes([0; 32]); writings.len()];
    let mut component = vec![None; writings.len()];
    // The number of each type in the writing under way.
    let mut numbers: Vec<Option<usize>> = vec![None; writings.len()];
    let mut out = Vec::new();
    for (id, members) in components.iter().enumerate() {
        for &member in members {
            component[member] = Some(id);
        }
        for &first in members {
            out.clear();
            out.extend_from_slice(VERSION);
            let mut queue = vec![first];
            numbers[first] = Some(0);
            let mut next = 0;
            while let Some(&ty) = queue.get(next) {
                next += 1;
                let writing = &writings[ty];
                let mut done = 0;
                for &(at, target) in &writing.holes {
                    out.extend_from_slice(&writing.out[done..at]);
                    done = at;
                    if component[target] == Some(id) {
                        let number = *numbers[target].get_or_insert_with(|| {
                            queue.push(target);
                            queue.len() - 1
                        });
                        out.push(1);
                        out.extend_from_slice(&(number as u64).to_le_bytes());
                    } else {
                        out.push(0);
                        out.extend_from_slice(hashes[target].bytes());
                    }
                }
                out.extend_from_slice(&writing.out[done..]);
            }
            hashes[first] = Hash::of(&out);
            for &ty in &queue {
                numbers[ty] = None;
            }
        }
    }
    hashes
}

/// The strongly connected components of a graph given by the targets of
/// each node, each component after those it leads to. Tarjan's algorithm,
/// with its stack written out.
pub(crate) fn components(refs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut found = Vec::new();
    // When each node was reached, and the earliest node still open that it
    // leads back to.
    let mut reached: Vec<Option<usize>> = vec![None; refs.len()];
    let mut low = vec![0; refs.len()];
    let mut open = vec![false; refs.len()];
    let mut stack = Vec::new();
    // The nodes being walked, each with how many of its targets are done.
    let mut walk: Vec<(usize, usize)> = Vec::new();
    let mut count = 0;
    for start in 0..refs.len() {
        if reached[start].is_some() {
            continue;
        }
        let mut entering = Some(start);
        loop {
            if let Some(node) = entering.take() {
                reached[node] = Some(count);
                low[node] = count;
                count += 1;
                open[node] = true;
                stack.push(node);
                walk.push((node, 0));
            }
            let Some((node, done)) = walk.last_mut() else {
                break;
            };
            let node = *node;
            if let Some(&target) = refs[node].get(*done) {
                *done += 1;
                match reached[target] {
                    None => entering = Some(target),
                    Some(when) if open[target] => low[node] = low[node].min(when),
                    Some(_) => {}
                }
                continue;
            }
            walk.pop();
            if let Some(&(caller, _)) = walk.last() {
                low[caller] = low[caller].min(low[node]);
            }
            if reached[node] == Some(low[node]) {
                let mut members = Vec::new();
                while let Some(member) = stack.pop() {
                    open[member] = false;
                    members.push(member);
                    if member == node {
                        break;
                    }
                }
                found.push(members);
            }
        }
    }
    found
}

/// Writes one type.
struct Writer<'w, 'a> {
    tree: &'w Tree<'a>,
    /// The type that names are looked up from.
    ty: usize,
    /// The hash of each enum met, by its address in the library.
    enums: &'w mut HashMap<usize, Hash>,
    writing: Writing,
    /// How deep the text being written is in the texts of its field.
    depth: usize,
    /// How deep, likewise, in the types given to composites.
    given: usize,
    /// What is at a bound, still to be written.
    deeper: VecDeque<Deeper<'a>>,
}

/// What nests too deep to be written where it stands.
enum Deeper<'a> {
    Text(&'a Text),
    /// The types given to a composite.
    Types(&'a [What]),
}

impl<'a> Writer<'_, 'a> {
    fn ty(&mut self) {
        let ty = self.tree.nodes()[self.ty].ty;
        // Under a tag that starts no type without them: such a type is
        // written as it always was.
        if !ty.type_params.is_empty() {
            self.tag(2);
            self.count(ty.type_params.len());
        }
        // A type that declares how the order is chosen chooses it, whatever
        // it reads.
        match &ty.endian {
            Some(Endian::Switch(choice)) => {
                self.tag(1);
                self.order_switch(choice);
            }
            Some(Endian::Fixed(_)) | None => self.tag(0),
        }
        self.list(&ty.params, Self::param);
        self.list(&ty.seq, Self::attr);
        self.list(&ty.instances, Self::instance);
        while let Some(deeper) = self.deeper.pop_front() {
            match deeper {
                Deeper::Text(text) => self.content(text),
                Deeper::Types(types) => self.types(types),
            }
        }
    }

    // Pieces.

    fn tag(&mut self, tag: u8) {
        self.writing.out.push(tag);
    }

    fn flag(&mut self, flag: bool) {
        self.tag(u8::from(flag));
    }

    fn word(&mut self, word: u64) {
        self.writing.out.extend_from_slice(&word.to_le_bytes());
    }

    fn count(&mut self, count: usize) {
        self.word(count as u64);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.count(bytes.len());
        self.writing.out.extend_from_slice(bytes);
    }

    fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    fn option<'x, T: ?Sized>(
        &mut self,
        value: Option<&'x T>,
        write: impl FnOnce(&mut Self, &'x T),
    ) {
        match value {
            None => self.tag(0),
            Some(value) => {
                self.tag(1);
                write(self, value);
            }
        }
    }

    fn list<'x, T>(&mut self, items: &'x [T], mut write: impl FnMut(&mut Self, &'x T)) {
        self.count(items.len());
        items.iter().for_each(|item| write(self, item));
    }

    // References.

    fn hole(&mut self, target: usize) {
        let at = self.writing.out.len();
        self.writing.holes.push((at, target));
    }

    /// A type by its path, or the path itself when it names none: one that
    /// is read by a function where the description says that it may be, and
    /// one that cannot be read where it does not.
    fn type_ref(&mut self, path: &[String]) {
        match self.tree.find_type(self.ty, path) {
            Some(target) => {
                self.tag(0);
                self.hole(target);
            }
            None => {
                self.tag(1 + u8::from(self.tree.may_be_opaque(self.ty)));
                self.list(path, |writer, part| writer.text(part));
            }
        }
    }

    /// An enum by its path, or the path itself when it names none.
    fn enum_ref(&mut self, path: &[String]) {
        match self.tree.find_enum(self.ty, path) {
            Some(found) => {
                self.tag(0);
                let hash = self.enum_hash(found);
                self.writing.out.extend_from_slice(hash.bytes());
            }
            None => {
                self.tag(1);
                self.list(path, |writer, part| writer.text(part));
            }
        }
    }

    /// The hash of the names an enum gives, whatever their order. A label
    /// given to two values names the first, so then the order stays.
    fn enum_hash(&mut self, found: &Enum) -> Hash {
        let address = std::ptr::from_ref(found) as usize;
        if let Some(&hash) = self.enums.get(&address) {
            return hash;
        }
        let mut labels: Vec<&str> = found.values.iter().map(|(_, label)| &**label).collect();
        labels.sort_unstable();
        let twice = labels.windows(2).any(|pair| pair[0] == pair[1]);
        let mut values: Vec<&(i128, String)> = found.values.iter().collect();
        if !twice {
            // Stable: of two names of one value, the first stays first.
            values.sort_by_key(|(value, _)| *value);
        }
        let mut writer = Writer {
            tree: self.tree,
            ty: self.ty,
            enums: &mut *self.enums,
            writing: Writing::default(),
            depth: 0,
            given: 0,
            deeper: VecDeque::new(),
        };
        writer.bytes(b"trame enum 1\n");
        writer.list(&values, |writer, (value, label)| {
            writer.integer(*value);
            writer.text(label);
        });
        let hash = Hash::of(&writer.writing.out);
        self.enums.insert(address, hash);
        hash
    }

    /// What `as<...>` names: a type, an array of one, or else its text.
    fn cast(&mut self, written: &str) {
        let (name, array) = match written.strip_suffix("[]") {
            Some(name) => (name, true),
            None => (written, false),
        };
        match self.named(name).filter(|_| !cast_word(name)) {
            Some(target) => {
                self.tag(if array { 2 } else { 1 });
                self.hole(target);
            }
            None => {
                self.tag(0);
                self.text(written);
            }
        }
    }

    /// The type that `sizeof` or `as` names: a number or bits are what they
    /// say, whatever types there are.
    fn named(&self, name: &str) -> Option<usize> {
        if number_or_bits(name) {
            return None;
        }
        let path: Path = name.split("::").map(str::to_string).collect();
        self.tree.find_type(self.ty, &path)
    }

    // The structure. Each value is taken apart whole, so that what is added
    // to the model is not left out of its hash unseen.

    fn param(&mut self, param: &Param) {
        let Param { id, ty, enum_name } = param;
        self.text(id);
        self.option(ty.as_ref(), Self::value_type);
        self.option(enum_name.as_deref(), Self::enum_ref);
    }

    fn value_type(&mut self, mut ty: &ValueType) {
        // Arrays of arrays go as deep as written: a loop.
        while let ValueType::Array(item) = ty {
            self.tag(9);
            ty = item;
        }
        match ty {
            ValueType::Number(number) => {
                self.tag(0);
                self.number(*number);
            }
            ValueType::Bits(width) => {
                self.tag(1);
                self.tag(*width);
            }
            ValueType::Bool => self.tag(2),
            ValueType::Str => self.tag(3),
            ValueType::Bytes => self.tag(4),
            ValueType::Struct => self.tag(5),
            ValueType::Io => self.tag(6),
            ValueType::Any => self.tag(7),
            ValueType::User(path) => {
                self.tag(8);
                self.type_ref(path);
            }
            ValueType::Array(_) => unreachable!("taken off above"),
        }
    }

    fn attr(&mut self, attr: &'a Attr) {
        let Attr {
            id,
            what,
            extent,
            process,
            enum_name,
            valid,
            repeat,
            cond,
            parent,
            relation,
            layers,
            joined,
            means,
            evidence: _,
        } = attr;
        // What Kaitai cannot say comes first, under tags that start no
        // field without it: such a field is written as it always was.
        if let Some(means) = means {
            self.tag(3);
            self.meaning(means);
        }
        if let Some(Joined { of, each, cond }) = joined {
            self.tag(4);
            self.expr(of);
            self.expr(each);
            self.option(cond.as_ref(), Self::expr);
        }
        if relation.is_some() || !layers.is_empty() {
            self.tag(2);
            self.option(relation.as_ref(), Self::relation);
            self.list(layers, Self::layer);
        }
        self.option(id.as_deref(), Self::text);
        self.what(what);
        self.option(extent.as_ref(), Self::extent);
        self.option(process.as_ref(), Self::process);
        self.option(enum_name.as_deref(), Self::enum_ref);
        self.option(valid.as_ref(), Self::valid);
        self.option(repeat.as_ref(), Self::repeat);
        self.option(cond.as_ref(), Self::expr);
        self.option(parent.as_ref(), Self::expr);
    }

    fn what(&mut self, what: &'a What) {
        match what {
            What::Magic(fixed) => {
                self.tag(0);
                self.bytes(fixed);
            }
            What::Bytes => self.tag(1),
            What::Str {
                encoding,
                zero_ended,
            } => {
                self.tag(2);
                let tree = self.tree;
                let encoding = encoding.as_deref().or_else(|| tree.encoding(self.ty));
                self.option(encoding, Self::text);
                self.flag(*zero_ended);
            }
            What::Number(number) => {
                self.tag(3);
                self.number(*number);
            }
            What::Bits { width, order } => {
                self.tag(4);
                self.tag(*width);
                let order = order.unwrap_or_else(|| self.tree.bit_order(self.ty));
                self.order(order);
            }
            What::User { path, args } => {
                self.tag(5);
                self.type_ref(path);
                self.list(args, Self::expr);
            }
            // As a use of a type that is written here is, its hash filled.
            What::Composite { hash, args, types } if types.is_empty() => {
                self.writing.out.extend_from_slice(&[5, 0, 0]);
                self.writing.out.extend_from_slice(hash.bytes());
                self.list(args, Self::expr);
            }
            What::Composite { hash, args, types } => {
                self.tag(9);
                self.writing.out.extend_from_slice(hash.bytes());
                self.list(args, Self::expr);
                if self.given < MAX_TYPE_ARG_DEPTH {
                    self.tag(0);
                    self.types(types);
                } else {
                    self.tag(1);
                    self.deeper.push_back(Deeper::Types(types));
                }
            }
            What::TypeParam(name) => {
                self.tag(10);
                match self.tree.type_param(self.ty, name) {
                    Some(at) => {
                        self.tag(0);
                        self.count(at);
                    }
                    None => {
                        self.tag(1);
                        self.text(name);
                    }
                }
            }
            What::Switch(choice) => {
                self.tag(6);
                self.switch(choice, Self::what);
            }
            What::Opaque => self.tag(7),
            What::Text(text) => {
                self.tag(8);
                if self.depth < MAX_TEXT_DEPTH {
                    self.content(text);
                } else {
                    self.tag(4);
                    self.deeper.push_back(Deeper::Text(text));
                }
            }
        }
    }

    /// What a use gives for the type parameters of a composite.
    fn types(&mut self, types: &'a [What]) {
        self.given += 1;
        self.list(types, Self::what);
        self.given -= 1;
    }

    fn content(&mut self, text: &'a Text) {
        self.depth += 1;
        match text {
            Text::Run { set, min, max } => {
                self.tag(0);
                self.writing.out.extend_from_slice(&to_bitmap(*set));
                self.word(*min);
                self.option(max.as_ref(), |writer, max| writer.word(*max));
            }
            Text::Choice(alternatives) => {
                self.tag(1);
                self.list(alternatives, Self::attr);
            }
            Text::Ahead(what) => {
                self.tag(2);
                self.what(what);
            }
            Text::Not(what) => {
                self.tag(3);
                self.what(what);
            }
        }
        self.depth -= 1;
    }

    fn switch<'x, T>(&mut self, choice: &'x Switch<T>, mut write: impl FnMut(&mut Self, &'x T)) {
        let Switch { on, cases } = choice;
        self.expr(on);
        self.list(cases, |writer, (key, case)| {
            writer.option(key.as_ref(), Self::expr);
            write(writer, case);
        });
    }

    fn order_switch(&mut self, choice: &Switch<Order>) {
        self.switch(choice, |writer, order| writer.order(*order));
    }

    fn order(&mut self, order: Order) {
        self.tag(match order {
            Order::Little => 0,
            Order::Big => 1,
        });
    }

    fn number(&mut self, number: Number) {
        let (kind, bytes) = match number {
            Number::Exact(prim) => return self.prim(prim),
            Number::Default { kind, bytes } => (kind, bytes),
        };
        let chosen = match self.tree.endian(self.ty) {
            Some((_, Endian::Fixed(order))) => return self.prim(number.prim(*order)),
            Some((by, Endian::Switch(choice))) => Some((by, choice)),
            None => None,
        };
        self.tag(if chosen.is_some() { 1 } else { 2 });
        self.tag(match kind {
            Kind::Unsigned => 0,
            Kind::Signed => 1,
            Kind::Float => 2,
        });
        self.count(bytes);
        if let Some((by, choice)) = chosen {
            // How many types outwards the choice is made, and what it says
            // there: its names are those of that type.
            let (mut at, mut outwards) = (self.ty, 0);
            while at != by {
                at = self.tree.nodes()[at].parent.expect("`by` is around");
                outwards += 1;
            }
            self.count(outwards);
            let here = std::mem::replace(&mut self.ty, by);
            self.order_switch(choice);
            self.ty = here;
        }
    }

    fn prim(&mut self, prim: Prim) {
        self.tag(0);
        self.text(prim.name());
    }

    fn extent(&mut self, extent: &Extent) {
        match extent {
            Extent::Sized {
                size,
                terminator,
                pad_right,
            } => {
                self.tag(0);
                match size {
                    Size::Bytes(len) => {
                        self.tag(0);
                        self.expr(len);
                    }
                    Size::ToEnd => self.tag(1),
                }
                self.option(terminator.as_ref(), Self::terminator);
                self.option(pad_right.as_ref(), |writer, pad| writer.tag(*pad));
            }
            Extent::Terminated(terminator) => {
                self.tag(1);
                self.terminator(terminator);
            }
        }
    }

    fn terminator(&mut self, terminator: &Terminator) {
        let Terminator {
            byte,
            include,
            consume,
            eos_error,
        } = *terminator;
        self.tag(byte);
        self.flag(include);
        self.flag(consume);
        self.flag(eos_error);
    }

    fn process(&mut self, process: &Process) {
        match process {
            Process::Xor(key) => {
                self.tag(0);
                self.expr(key);
            }
            Process::Rol(by) => {
                self.tag(1);
                self.expr(by);
            }
            Process::Ror(by) => {
                self.tag(2);
                self.expr(by);
            }
            Process::Zlib => self.tag(3),
            Process::Custom { name, args } => {
                self.tag(4);
                self.text(name);
                self.list(args, Self::expr);
            }
        }
    }

    fn valid(&mut self, valid: &Valid) {
        let Valid {
            eq,
            min,
            max,
            any_of,
            expr,
            in_enum,
        } = valid;
        self.option(eq.as_ref(), Self::expr);
        self.option(min.as_ref(), Self::expr);
        self.option(max.as_ref(), Self::expr);
        self.list(any_of, Self::expr);
        self.option(expr.as_ref(), Self::expr);
        self.flag(*in_enum);
    }

    fn repeat(&mut self, repeat: &Repeat) {
        match repeat {
            Repeat::Times(count) => {
                self.tag(0);
                self.expr(count);
            }
            Repeat::ToEnd => self.tag(1),
            Repeat::Until(ended) => {
                self.tag(2);
                self.expr(ended);
            }
            Repeat::Many { min } => {
                self.tag(3);
                self.word(*min);
            }
        }
    }

    fn meaning(&mut self, meaning: &Meaning) {
        match meaning {
            Meaning::Is(constant) => {
                self.tag(0);
                self.constant(constant);
            }
            Meaning::Number { base } => {
                self.tag(1);
                self.word(u64::from(*base));
            }
            Meaning::Text => self.tag(2),
            Meaning::Char => self.tag(3),
            Meaning::List => self.tag(4),
            Meaning::Map => self.tag(5),
        }
    }

    fn constant(&mut self, constant: &Constant) {
        match constant {
            Constant::Null => self.tag(0),
            Constant::Bool(value) => {
                self.tag(1);
                self.flag(*value);
            }
            Constant::Str(text) => {
                self.tag(2);
                self.text(text);
            }
            Constant::Infinite { negative } => {
                self.tag(3);
                self.flag(*negative);
            }
            Constant::NotANumber => self.tag(4),
        }
    }

    fn relation(&mut self, relation: &Relation) {
        let Relation {
            of,
            value,
            cond,
            base,
            evidence: _,
        } = relation;
        self.list(of, Self::quantity);
        self.expr(value);
        self.option(cond.as_ref(), Self::expr);
        self.option(base.as_ref(), |out, base| out.word(u64::from(*base)));
    }

    fn quantity(&mut self, quantity: &Quantity) {
        match quantity {
            Quantity::Len(region) => {
                self.tag(0);
                self.region(region);
            }
            Quantity::Count(of) => {
                self.tag(1);
                self.expr(of);
            }
            Quantity::Offset(of) => {
                self.tag(2);
                self.expr(of);
            }
            Quantity::Checksum {
                algorithm,
                region,
                own,
            } => {
                self.tag(3);
                self.tag(*algorithm as u8);
                self.region(region);
                self.option(own.as_ref(), |out, own| match own {
                    Own::Byte(byte) => {
                        out.tag(0);
                        out.tag(*byte);
                    }
                    Own::LeftOut => out.tag(1),
                });
            }
        }
    }

    fn layer(&mut self, layer: &Layer) {
        let Layer {
            codec,
            level,
            evidence: _,
        } = layer;
        self.coding(codec);
        match level {
            Level::Exact(settings) => {
                self.tag(0);
                self.list(settings, Self::setting);
            }
            Level::Tree => self.tag(1),
            Level::Frozen => self.tag(2),
        }
    }

    /// A codec that is fixed is written as one was before any could be
    /// chosen: the tag of a choice is that of no codec.
    fn coding(&mut self, coding: &Coding) {
        match coding {
            Coding::Fixed(codec) => self.codec(*codec),
            Coding::Switch(choice) => {
                self.tag(CHOSEN_CODEC);
                self.switch(choice, |writer, codec| {
                    writer.option(codec.as_ref(), |writer, codec| writer.codec(*codec));
                });
            }
        }
    }

    fn codec(&mut self, codec: Codec) {
        self.tag(match codec {
            Codec::Base64(_) => 0,
            Codec::Hex => 1,
            Codec::Zlib => 2,
            Codec::Gzip => 3,
            Codec::Deflate => 4,
            Codec::Lz4 => 5,
            Codec::Zstd => 6,
            Codec::Json => 7,
            Codec::Yaml => 8,
            Codec::Snappy => 9,
            Codec::Lz4Block => 10,
        });
        if let Codec::Base64(alphabet) = codec {
            self.tag(match alphabet {
                Alphabet::Standard => 0,
                Alphabet::Url => 1,
            });
        }
    }

    fn setting(&mut self, setting: &Setting) {
        let Setting { knob, value } = setting;
        self.tag(match knob {
            Knob::Padding => 0,
            Knob::LineWidth => 1,
            Knob::LineEnd => 2,
            Knob::Upper => 3,
            Knob::Effort => 4,
            Knob::Window => 5,
            Knob::Memory => 6,
            Knob::Strategy => 7,
        });
        self.option(value.as_ref(), Self::expr);
    }

    fn region(&mut self, region: &Region) {
        let Region {
            first,
            last,
            decoded,
        } = region;
        self.expr(first);
        self.expr(last);
        self.option(decoded.as_ref(), |out, codec| out.codec(*codec));
    }

    fn instance(&mut self, instance: &'a Instance) {
        let Instance { id, body } = instance;
        self.text(id);
        match body {
            InstanceBody::Value {
                value,
                enum_name,
                cond,
                evidence: _,
            } => {
                self.tag(0);
                self.expr(value);
                self.option(enum_name.as_deref(), Self::enum_ref);
                self.option(cond.as_ref(), Self::expr);
            }
            InstanceBody::Read { pos, io, attr } => {
                self.tag(1);
                self.option(pos.as_ref(), Self::expr);
                self.option(io.as_ref(), Self::expr);
                self.attr(attr);
            }
        }
    }

    // Expressions.

    fn integer(&mut self, value: i128) {
        self.writing.out.extend_from_slice(&value.to_le_bytes());
    }

    fn expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Int(value) => {
                self.tag(0);
                self.integer(*value);
            }
            Expr::Float(value) => {
                self.tag(1);
                let bits = value.to_bits().to_le_bytes();
                self.writing.out.extend_from_slice(&bits);
            }
            Expr::Str(value) => {
                self.tag(2);
                self.text(value);
            }
            Expr::Bool(value) => {
                self.tag(3);
                self.flag(*value);
            }
            Expr::Name(name) => {
                self.tag(4);
                self.text(name);
            }
            Expr::EnumLit { path, label } => {
                self.tag(5);
                self.enum_ref(path);
                self.text(label);
            }
            Expr::Array(items) => {
                self.tag(6);
                self.list(items, Self::expr);
            }
            Expr::Unary(op, inner) => {
                self.tag(7);
                self.tag(match op {
                    UnOp::Neg => 0,
                    UnOp::BitNot => 1,
                    UnOp::Not => 2,
                });
                self.expr(inner);
            }
            Expr::Binary(op, a, b) => {
                self.tag(8);
                self.tag(match op {
                    BinOp::Add => 0,
                    BinOp::Sub => 1,
                    BinOp::Mul => 2,
                    BinOp::Div => 3,
                    BinOp::Rem => 4,
                    BinOp::Shl => 5,
                    BinOp::Shr => 6,
                    BinOp::BitAnd => 7,
                    BinOp::BitOr => 8,
                    BinOp::BitXor => 9,
                    BinOp::Eq => 10,
                    BinOp::Ne => 11,
                    BinOp::Lt => 12,
                    BinOp::Le => 13,
                    BinOp::Gt => 14,
                    BinOp::Ge => 15,
                    BinOp::And => 16,
                    BinOp::Or => 17,
                });
                self.expr(a);
                self.expr(b);
            }
            Expr::Ternary(cond, then, other) => {
                self.tag(9);
                self.expr(cond);
                self.expr(then);
                self.expr(other);
            }
            Expr::Member(base, name) => {
                self.tag(10);
                self.expr(base);
                self.text(name);
            }
            Expr::Call(base, name, args) => {
                self.tag(11);
                self.expr(base);
                self.text(name);
                self.list(args, Self::expr);
            }
            Expr::Index(base, index) => {
                self.tag(12);
                self.expr(base);
                self.expr(index);
            }
            Expr::Cast(base, ty) => {
                self.tag(13);
                self.expr(base);
                self.cast(ty);
            }
            Expr::SizeOf { ty, bits } => {
                self.tag(14);
                self.flag(*bits);
                match self.named(ty) {
                    Some(target) => {
                        self.tag(1);
                        self.hole(target);
                    }
                    None => {
                        self.tag(0);
                        self.text(ty);
                    }
                }
            }
            Expr::Interp(parts) => {
                self.tag(15);
                self.list(parts, Self::expr);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Type;

    /// The components of a graph, each sorted.
    fn of(refs: &[&[usize]]) -> Vec<Vec<usize>> {
        let refs: Vec<Vec<usize>> = refs.iter().map(|to| to.to_vec()).collect();
        let mut found = components(&refs);
        found.iter_mut().for_each(|members| members.sort_unstable());
        found
    }

    #[test]
    fn a_component_is_what_leads_back_to_itself_and_comes_after_its_callees() {
        assert_eq!(of(&[]), Vec::<Vec<usize>>::new());
        assert_eq!(of(&[&[0]]), [[0]]);
        assert_eq!(of(&[&[1], &[2], &[]]), [[2], [1], [0]]);
        // Reached twice, by two ways: one component still.
        assert_eq!(of(&[&[1, 2], &[3], &[3], &[]]), [[3], [1], [2], [0]]);
        // A target that is done with is no part of what reaches it later.
        assert_eq!(of(&[&[], &[0]]), [[0], [1]]);
        assert_eq!(of(&[&[1, 2], &[], &[1]]), [[1], [2], [0]]);
        assert_eq!(of(&[&[1], &[2], &[0]]), [[0, 1, 2]]);
        // Two rings, one leading to the other, and a way back from deep in a
        // ring to its start.
        let rings: &[&[usize]] = &[&[1], &[0, 2], &[3], &[4], &[2]];
        assert_eq!(of(rings), [vec![2, 3, 4], vec![0, 1]]);
        let nested: &[&[usize]] = &[&[1], &[2], &[3, 1], &[0]];
        assert_eq!(of(nested), [[0, 1, 2, 3]]);
        // The way back is learnt from the second target.
        assert_eq!(of(&[&[1, 2], &[], &[0]]), [vec![1], vec![0, 2]]);
    }

    #[test]
    fn what_is_hashed_is_the_writings_with_their_references_filled() {
        let writing = |out: &[u8], holes: &[(usize, usize)]| Writing {
            out: out.to_vec(),
            holes: holes.to_vec(),
        };
        let of = |writings: &[Writing]| {
            let refs: Vec<Vec<usize>> = writings
                .iter()
                .map(|writing| writing.holes.iter().map(|hole| hole.1).collect())
                .collect();
            hashed(writings, &components(&refs))
        };
        let of_parts = |parts: &[&[u8]]| Hash::of(&[VERSION, &parts.concat()].concat());
        // Outside its component a type is its hash.
        let found = of(&[writing(b"xz", &[(1, 1)]), writing(b"y", &[])]);
        let y = of_parts(&[b"y"]);
        assert_eq!(found, [of_parts(&[b"x", &[0], y.bytes(), b"z"]), y]);
        // Inside, the number it is reached by, its writing following.
        let found = of(&[writing(b"x", &[(1, 1)]), writing(b"y", &[(1, 0)])]);
        let (one, zero) = (1u64.to_le_bytes(), 0u64.to_le_bytes());
        let from_x = of_parts(&[b"x", &[1], &one, b"y", &[1], &zero]);
        let from_y = of_parts(&[b"y", &[1], &one, b"x", &[1], &zero]);
        assert_eq!(found, [from_x, from_y]);
    }

    fn holding(id: &str, path: &[&str], types: Vec<Type>) -> Type {
        let path = path.iter().map(|part| part.to_string()).collect();
        Type {
            id: id.into(),
            seq: vec![Attr::new(What::User {
                path,
                args: Vec::new(),
            })],
            types,
            ..Type::default()
        }
    }

    #[test]
    fn a_library_hashes_as_its_first_root() {
        let root = holding("root", &["leaf"], Vec::new());
        let library = Library {
            roots: vec![root.clone(), Type::default()],
            imports: vec![vec![], vec![]],
        };
        let tree = Tree::new(&library);
        let hashes = Hashes::of(&tree);
        assert_eq!(library.hash(), hashes.get(0));
        assert_ne!(library.hash(), hashes.get(1));
        assert_eq!(library.hash(), Library::alone(root).hash());
        assert_eq!(Library::default().hash(), Hash::of(VERSION));
    }

    #[test]
    fn types_nested_very_deep_are_hashed_without_recursion() {
        let mut ty = holding("leaf", &["nowhere"], Vec::new());
        for _ in 0..2_000 {
            ty = holding("t", &["t"], vec![ty]);
        }
        let library = Library::alone(ty);
        let tree = Tree::new(&library);
        assert_eq!(tree.nodes().len(), 2_001);
        assert_ne!(Hashes::of(&tree).get(0), Hashes::of(&tree).get(1));
    }

    #[test]
    fn an_array_of_arrays_nested_very_deep_is_written_without_recursion() {
        let mut ty = ValueType::Bool;
        for _ in 0..3_000 {
            ty = ValueType::Array(Box::new(ty));
        }
        let library = Library::alone(Type {
            params: vec![Param {
                id: "deep".into(),
                ty: Some(ty),
                enum_name: None,
            }],
            ..Type::default()
        });
        assert_ne!(library.hash(), Library::alone(Type::default()).hash());
    }

    /// The writing of a type that holds these fields, alone.
    fn written(seq: Vec<Attr>) -> Vec<u8> {
        let library = Library::alone(Type {
            seq,
            ..Type::default()
        });
        let tree = Tree::new(&library);
        let mut writer = Writer {
            tree: &tree,
            ty: 0,
            enums: &mut HashMap::new(),
            writing: Writing::default(),
            depth: 0,
            given: 0,
            deeper: VecDeque::new(),
        };
        writer.ty();
        writer.writing.out
    }

    /// Where these bytes stand in a writing, each time they do.
    fn places(writing: &[u8], of: &[u8]) -> Vec<usize> {
        let starts = 0..writing.len().saturating_sub(of.len() - 1);
        starts.filter(|&at| writing[at..].starts_with(of)).collect()
    }

    /// A text that the writing shows: no other eight bytes of it are these.
    const LEAF: &[u8; 8] = b"the leaf";

    /// A field that holds [`LEAF`] under `depth` texts inside one another,
    /// itself included.
    fn nested(depth: usize) -> Attr {
        let leaf = What::Text(Text::Run {
            set: crate::plan::ByteSet::EMPTY,
            min: u64::from_le_bytes(*LEAF),
            max: None,
        });
        let ahead = |what, _| What::Text(Text::Ahead(Box::new(what)));
        Attr::new((1..depth).fold(leaf, ahead))
    }

    /// A field that the writing shows too.
    const NEXT: &[u8] = b"the next field";

    fn next() -> Attr {
        Attr::new(What::Magic(NEXT.to_vec()))
    }

    /// The bound is on the texts of one field that are inside one another.
    #[test]
    fn text_is_written_where_it_stands_to_its_bound_and_after_its_type_beyond() {
        let after = |depth| {
            let writing = written(vec![nested(depth), next()]);
            let (leaf, next) = (places(&writing, LEAF), places(&writing, NEXT));
            assert_eq!((leaf.len(), next.len()), (1, 1), "{depth}");
            leaf[0] > next[0]
        };
        for depth in [1, 2, MAX_TEXT_DEPTH - 1, MAX_TEXT_DEPTH] {
            assert!(!after(depth), "{depth}");
        }
        for depth in [
            MAX_TEXT_DEPTH + 1,
            MAX_TEXT_DEPTH + 2,
            2 * MAX_TEXT_DEPTH,
            100,
        ] {
            assert!(after(depth), "{depth}");
        }
    }

    /// Texts that follow one another are not inside one another: however
    /// many a type has, each is written where it stands.
    #[test]
    fn texts_one_after_the_other_are_each_written_where_they_stand() {
        // How many leaves are written before the field that follows them
        // all, and how many there are.
        let in_place = |mut seq: Vec<Attr>| {
            seq.push(next());
            let writing = written(seq);
            let next = places(&writing, NEXT);
            assert_eq!(next.len(), 1);
            let leaves = places(&writing, LEAF);
            let before = leaves.iter().filter(|&&leaf| leaf < next[0]).count();
            (before, leaves.len())
        };
        // Fields of one type, each a text or texts down to the bound.
        let fields = |count, depth| (0..count).map(|_| nested(depth)).collect::<Vec<_>>();
        assert_eq!(in_place(fields(100, 1)), (100, 100));
        assert_eq!(in_place(fields(3, MAX_TEXT_DEPTH)), (3, 3));
        // Alternatives of one choice.
        let choice = Attr::new(What::Text(Text::Choice(fields(100, 1))));
        assert_eq!(in_place(vec![choice]), (100, 100));
    }
}
