//! From a type to the code that writes its structures.
//!
//! One function for each type, compiled as a unit: the code depends on the
//! body of its rule (`trame_core::write::writing::Body`) and on nothing else of
//! the description. It holds no address, no number of a type and no number of
//! a field: those are in the [`tie`] of the type, which its records lead to.
//!
//! Every function has the signature `(context, record, position, node) ->
//! result`, all 64-bit integers: the structure, where it starts in the
//! window that the context has, and the number of the field that it is. The
//! result is where it ends, or [`REFUSED`].
//!
//! A field is written after what is there, where the context says that no
//! value said anything yet. What is not as the code expects it, a value that
//! is told in another way, a number that does not fit, bytes that are said
//! already, no room, is no failure: the host is asked for that field alone,
//! from the same place, and the code goes on after it. So the code has
//! nothing to undo and nothing to explain.

use std::mem::{offset_of, size_of};

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    AbiParam, Block, Endianness, Function, InstBuilder, MemFlagsData, SigRef, Signature,
    UserFuncName, Value, types,
};
use cranelift_codegen::isa::{CallConv, TargetIsa};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Switch, Variable};
use trame_core::prim::{Kind, Order, Prim};
use trame_core::write::writing::{
    Absent, Bits, Body, Choice, Do, Held, Hop, Item, Key, Num, On, One, Order2, Other, Plain, Room,
    Same, Step, Way,
};

/// The host refused something: it says what.
pub(crate) const REFUSED: i64 = -1;

/// What is told of a text that is no number: one that is this number is not
/// known either.
pub(crate) const NO_DIGITS: i64 = i64::MIN;

/// The version of the code this module generates, and of all that it reads
/// and writes besides its arguments. Raise it with any change there: code
/// kept on disk under the version before is then left aside.
pub(crate) const CODE: u32 = 3;

/// A value of those that are given, by its place among them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cell {
    /// The ways in which it can be taken: [`kind`]. None for what is not
    /// given.
    pub kind: u32,
    /// How many bytes, or elements.
    pub long: u32,
    /// The address of its bytes or of the places of its elements, or of the
    /// record of a structure once there is one.
    pub word: u64,
    pub number: i64,
}

pub(crate) mod kind {
    pub const INT: u32 = 1;
    pub const TEXT: u32 = 2;
    pub const BYTES: u32 = 4;
    pub const LIST: u32 = 8;
    pub const MAP: u32 = 16;
    pub const BOOL: u32 = 32;
    pub const FLOAT: u32 = 64;
    /// It is given, and only the host looks at it.
    pub const OTHER: u32 = 128;
    /// With `LIST`: the cells of its elements are not filled yet.
    pub const LATE: u32 = 256;
}

/// A field that was written.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Noted {
    pub start: u64,
    pub end: u64,
    pub node: u64,
    pub window: u32,
    pub field: u32,
    /// Its place among the values: [`NOWHERE`] for one that is not given.
    pub at: u32,
    pub is_free: u32,
}

pub(crate) const NOWHERE: u32 = u32::MAX;

/// The structure that is written, for the code: its header, then the place of
/// the value of each field, four bytes each, 0 for one that is not given.
/// Before it, from the nearest on, whether each parameter is known and the
/// number that it is.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Record {
    pub tie: u64,
    /// The records of the structures that `_parent` and `_root` are, or 0.
    pub parent: u64,
    pub root: u64,
    /// That of the one that holds it.
    pub by: u64,
    pub at: u32,
    /// The order of its bytes, when a type chooses it: 1 for little, 2 for
    /// big, 0 when it is not known.
    pub order: u32,
    pub flags: u32,
    pub window: u32,
    pub place: u32,
    pub index: u32,
    pub deep: u32,
    pub unused: u32,
    /// Where it starts in what holds it, or -1: said by the code of a
    /// description that asks where a stream stands.
    pub start: i64,
}

pub(crate) const HAS_INSTANCES: u32 = 1;
pub(crate) const IS_TOLD: u32 = 2;

/// What differs from one use of a unit to the next: words, those of a type
/// one after the other.
pub(crate) mod tie {
    /// The address of its code: 0 when there is none.
    pub const CODE: usize = 0;
    pub const TABLES: usize = 1;
    /// The number of the type.
    pub const TYPE: usize = 2;
    /// The address of the tie of each type that it names, and after them the
    /// number of each field.
    pub const TYPES: usize = 3;
}

macro_rules! functions {
    ($($(#[$doc:meta])* $name:ident($($arg:ident),*);)*) => {
        /// What the code asks the host for.
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub(crate) struct Asks {
            $($(#[$doc])* pub $name: unsafe extern "C" fn(*mut Context, $(functions!(@ $arg)),*) -> i64,)*
        }

        impl Asks {
            /// How many arguments each takes, and where it is.
            $(#[allow(non_upper_case_globals)] const $name: (usize, usize) =
                (offset_of!(Asks, $name), <[&str]>::len(&[$(stringify!($arg)),*]));)*
        }
    };
    (@ $arg:ident) => { i64 };
}
functions! {
    /// The record of a structure that the code comes to, or 0 when its value
    /// is not one that the code follows: its tie, the record of what holds
    /// it, its value, its place there and above 32 bits its number.
    open(tie, by, value, place);
    /// Has fields written: the record, the first place and above 32 bits the
    /// one after the last, where they start, and the number of the field that
    /// holds them.
    asked(record, places, at, node);
    /// The same for an element: its place and above 32 bits its number.
    element(record, place, at, node);
    /// The instances that are given.
    instances(record, at, node);
    /// A number that is not told as one: the record, its field, its value,
    /// where it stands and what holds it.
    value(record, field, value, at, node);
    /// A field that [`Rule::leaves`](trame_core::write::writing::Rule) tells: its
    /// number and above 32 bits how plain it is, its value, its room or -1.
    leaf(record, number, value, room, at, node);
    /// Numbers that follow one another: the number of the leaf and above 32
    /// bits that of the field.
    column(record, number, value, at, node);
    /// Opens a window for a structure: its record, the number of the window,
    /// how long it is or -1, and where it stands.
    enter(record, number, long, at);
    /// Closes it: the record of what holds it, the number, where its fields
    /// end, where it stands and the number of its field.
    leave(record, number, end, at, node);
    /// The order of the bytes of a structure, or 0.
    order(record);
    /// Whether two pieces of as many bytes are the same.
    same(one, other, long);
    /// Whether these bytes are all of ASCII.
    ascii(bytes, long);
    /// The number that a text is in digits of a base, or [`NO_DIGITS`].
    digits(bytes, long, radix);
    /// Makes room for the fields to come.
    more();
    /// Says where a field that was handed over ends.
    ends(node, end);
    /// Fills the cells of the elements of a list that has none yet.
    fill(list);
}

/// What the code reads and writes besides its arguments.
#[repr(C)]
pub(crate) struct Context {
    /// The first byte of the window that is written, and the bits of each
    /// that a value says.
    pub bytes: *mut u8,
    pub said: *mut u8,
    /// Up to where the window has room, and nothing that is said, from where
    /// the code is.
    pub limit: u64,
    pub window: u64,
    /// How long the window is, or -1.
    pub long: i64,
    /// Where the last field starts, or -1: said by the code of a description
    /// that asks for it.
    pub stands: i64,
    pub cells: *const Cell,
    /// The fields that were written and not handed over, and the number of
    /// the first.
    pub noted: *mut Noted,
    pub first: u64,
    /// The number of the next, and the first for which there is no room.
    pub next: u64,
    pub most: u64,
    pub asks: Asks,
    /// What the host works with, and who it runs for.
    pub state: *mut (),
    pub host: *mut (),
}

/// Constant bytes that the code points at.
#[derive(Default)]
struct Tables(Vec<u8>);

impl Tables {
    fn put(&mut self, bytes: &[u8]) -> usize {
        let at = self.0.len();
        self.0.extend_from_slice(bytes);
        at
    }
}

pub(crate) fn signature(conv: CallConv) -> Signature {
    asking(conv, 3)
}

/// The signature of a function that takes the context and so many numbers.
fn asking(conv: CallConv, count: usize) -> Signature {
    let mut signature = Signature::new(conv);
    let one = AbiParam::new(types::I64);
    signature.params.extend(vec![one; count + 1]);
    signature.returns.push(one);
    signature
}

/// The code of a type, and the constants that it reads.
pub(crate) fn function(body: &Body, machine: &dyn TargetIsa) -> (Function, Vec<u8>) {
    let conv = machine.default_call_conv();
    let mut tables = Tables::default();
    let mut context = FunctionBuilderContext::new();
    let name = UserFuncName::user(0, 0);
    let mut function = Function::with_name_signature(name, signature(conv));
    let mut b = FunctionBuilder::new(&mut function, &mut context);
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    b.seal_block(entry);
    let args = b.block_params(entry).to_vec();
    let at = b.declare_var(types::I64);
    b.def_var(at, args[2]);
    let leave = b.create_block();
    b.set_cold_block(leave);
    let linked = field().with_readonly(true);
    let tie = b.ins().load(types::I64, linked, args[1], 0);
    let mut emit = Emit {
        b,
        conv,
        asking: Vec::new(),
        context: args[0],
        record: args[1],
        tie,
        node: args[3],
        types: body.types,
        stands: body.stands,
        at,
        leave,
        tables: &mut tables,
    };
    emit.body(body);
    let Emit { mut b, .. } = emit;
    b.switch_to_block(leave);
    let refused = b.ins().iconst(types::I64, REFUSED);
    b.ins().return_(&[refused]);
    b.seal_all_blocks();
    b.finalize(machine.frontend_config());
    (function, tables.0)
}

/// Memory that is known to be there.
fn field() -> MemFlagsData {
    MemFlagsData::new().with_notrap().with_aligned(true)
}

/// Bytes of a window, where there is room for them.
fn bytes() -> MemFlagsData {
    MemFlagsData::new()
        .with_notrap()
        .with_endianness(Endianness::Little)
}

struct Emit<'t, 'b> {
    b: FunctionBuilder<'b>,
    conv: CallConv,
    /// The signatures of what is called, by how many numbers it takes.
    asking: Vec<(usize, SigRef)>,
    context: Value,
    record: Value,
    tie: Value,
    /// The number of the field that the structure is.
    node: Value,
    types: usize,
    /// Whether it says where each field starts.
    stands: bool,
    at: Variable,
    /// Where the host refused something.
    leave: Block,
    tables: &'t mut Tables,
}

/// What is written: a field, or an element of one.
#[derive(Clone, Copy)]
struct Site {
    place: usize,
    index: Option<Value>,
    /// Its place among the values: 0 when it is not given.
    value: Value,
    /// The number of the field that holds it.
    node: Value,
    /// Where the host is asked for it.
    slow: Block,
    /// Where it is done.
    done: Block,
}

/// The place of a thing of a record, from its start.
fn entry(place: usize) -> i32 {
    (size_of::<Record>() + 4 * place) as i32
}

/// The place of what is known of a parameter, before its number.
fn param(index: usize) -> i32 {
    -16 * (index as i32 + 1)
}

impl Emit<'_, '_> {
    fn number(&mut self, number: i64) -> Value {
        self.b.ins().iconst(types::I64, number)
    }

    fn word(&mut self, from: Value, at: usize) -> Value {
        self.b.ins().load(types::I64, field(), from, at as i32)
    }

    /// A field of four bytes, as eight.
    fn half(&mut self, from: Value, at: i32) -> Value {
        self.b.ins().uload32(field(), from, at)
    }

    fn of_context(&mut self, at: usize) -> Value {
        self.word(self.context, at)
    }

    /// A word of the tie, which nothing writes.
    fn tied(&mut self, word: usize) -> Value {
        let linked = field().with_readonly(true);
        (self.b.ins()).load(types::I64, linked, self.tie, 8 * word as i32)
    }

    fn type_of(&mut self, number: usize) -> Value {
        self.tied(tie::TYPES + number)
    }

    fn field_of(&mut self, number: usize) -> Value {
        self.tied(tie::TYPES + self.types + number)
    }

    fn at(&mut self) -> Value {
        self.b.use_var(self.at)
    }

    fn call(&mut self, count: usize, code: Value, args: &[Value]) -> Value {
        let known = self.asking.iter().find(|(known, _)| *known == count);
        let signature = match known {
            Some((_, signature)) => *signature,
            None => {
                let signature = self.b.import_signature(asking(self.conv, count));
                self.asking.push((count, signature));
                signature
            }
        };
        let mut all = vec![self.context];
        all.extend(args);
        let call = self.b.ins().call_indirect(signature, code, &all);
        self.b.inst_results(call)[0]
    }

    fn ask(&mut self, (at, count): (usize, usize), args: &[Value]) -> Value {
        debug_assert_eq!(count, args.len());
        let code = self.of_context(offset_of!(Context, asks) + at);
        self.call(count, code, args)
    }

    /// Goes on when `holds`, and to `otherwise` when it does not.
    fn guard(&mut self, holds: Value, otherwise: Block) {
        let on = self.b.create_block();
        self.b.ins().brif(holds, on, &[], otherwise, &[]);
        self.b.switch_to_block(on);
    }

    fn unless(&mut self, holds: Value, otherwise: Block) {
        let on = self.b.create_block();
        self.b.ins().brif(holds, otherwise, &[], on, &[]);
        self.b.switch_to_block(on);
    }

    /// Goes on from where the host says, unless it refused.
    fn goes_on(&mut self, at: Value) {
        let refused = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, at, 0);
        self.unless(refused, self.leave);
        self.b.def_var(self.at, at);
    }

    /// Says that a field starts so many bytes from here.
    fn starts(&mut self, past: usize) {
        if self.stands {
            let at = self.at();
            let at = self.b.ins().iadd_imm_s(at, past as i64);
            let to = offset_of!(Context, stands) as i32;
            self.b.ins().store(field(), at, self.context, to);
        }
    }

    /// Two numbers of 32 bits in one: the second above.
    fn pair(&mut self, low: usize, high: Option<Value>) -> Value {
        let low = low as i64;
        match high {
            None => self.number(low | -1 << 32),
            Some(high) => {
                let high = self.b.ins().ishl_imm_u(high, 32);
                self.b.ins().bor_imm_s(high, low)
            }
        }
    }

    fn body(&mut self, body: &Body) {
        for step in &body.steps {
            match step {
                Step::Asked(from, to) => self.asked(*from, *to),
                Step::One(one) => self.one(one),
                Step::Bits(bits) => self.bits(bits),
            }
        }
        if body.has_instances {
            let flags = self.half(self.record, offset_of!(Record, flags) as i32);
            let has = self.b.ins().band_imm_s(flags, i64::from(HAS_INSTANCES));
            let (some, over) = (self.b.create_block(), self.b.create_block());
            self.b.ins().brif(has, some, &[], over, &[]);
            self.b.switch_to_block(some);
            let at = self.at();
            let done = self.ask(Asks::instances, &[self.record, at, self.node]);
            self.goes_on(done);
            self.b.ins().jump(over, &[]);
            self.b.switch_to_block(over);
        }
        let at = self.at();
        self.b.ins().return_(&[at]);
    }

    fn asked(&mut self, from: usize, to: usize) {
        let places = self.number(from as i64 | (to as i64) << 32);
        let at = self.at();
        let done = self.ask(Asks::asked, &[self.record, places, at, self.node]);
        self.goes_on(done);
    }

    fn one(&mut self, one: &One) {
        self.starts(0);
        let value = self.half(self.record, entry(one.place));
        let (slow, done) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slow);
        let site = Site {
            place: one.place,
            index: None,
            value,
            node: self.node,
            slow,
            done,
        };
        if let Some(cond) = &one.cond {
            let holds = self.num(cond, None, slow);
            // One that is given and whose condition does not hold is
            // refused.
            let (on, not) = (self.b.create_block(), self.b.create_block());
            self.b.ins().brif(holds, on, &[], not, &[]);
            self.b.switch_to_block(not);
            self.b.ins().brif(value, slow, &[], done, &[]);
            self.b.switch_to_block(on);
        }
        match (one.array, &one.item) {
            (Some(array), Item::Column(leaf)) => {
                self.list(one, value, slow);
                let array = self.field_of(array);
                let array = self.b.ins().ishl_imm_u(array, 32);
                let number = self.b.ins().bor_imm_s(array, *leaf as i64);
                let at = self.at();
                let end = self.ask(Asks::column, &[self.record, number, value, at, self.node]);
                self.goes_on(end);
                self.b.ins().jump(done, &[]);
            }
            (Some(array), item) => {
                let cell = self.list(one, value, slow);
                self.elements(site, array, cell, item);
            }
            (None, item) => self.item(item, site),
        }
        self.b.switch_to_block(slow);
        self.asked(one.place, one.place + 1);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
    }

    /// The list that a repeated field is given. One that ends at an element
    /// and is given none is for the host, which refuses it.
    fn list(&mut self, one: &One, value: Value, slow: Block) -> Value {
        let cell = self.of_kind(value, kind::LIST, slow);
        if one.ends_at_one {
            let count = self.half(cell, offset_of!(Cell, long) as i32);
            self.guard(count, slow);
        }
        cell
    }

    /// The elements of a list.
    fn elements(&mut self, whole: Site, array: usize, list: Value, item: &Item) {
        self.filled(whole.value, list);
        let count = self.half(list, offset_of!(Cell, long) as i32);
        let items = self.word(list, offset_of!(Cell, word));
        let field = self.field_of(array);
        let at = self.at();
        let node = self.note(field, whole.value, whole.node, (at, at), false);
        let next = self.b.declare_var(types::I64);
        let zero = self.number(0);
        self.b.def_var(next, zero);
        let (top, over) = (self.b.create_block(), self.b.create_block());
        self.b.ins().jump(top, &[]);
        self.b.switch_to_block(top);
        let index = self.b.use_var(next);
        let more = self.b.ins().icmp(IntCC::UnsignedLessThan, index, count);
        self.guard(more, over);
        self.starts(0);
        let place = self.b.ins().ishl_imm_u(index, 2);
        let place = self.b.ins().iadd(items, place);
        let value = self.half(place, 0);
        // One that is null is not given.
        let cell = self.cell(value);
        let is = self.half(cell, offset_of!(Cell, kind) as i32);
        let value = self.b.ins().select(is, value, zero);
        let (slow, done) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slow);
        let site = Site {
            place: whole.place,
            index: Some(index),
            value,
            node,
            slow,
            done,
        };
        self.item(item, site);
        self.b.switch_to_block(slow);
        let place = self.pair(whole.place, Some(index));
        let at = self.at();
        let end = self.ask(Asks::element, &[self.record, place, at, node]);
        self.goes_on(end);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
        let index = self.b.ins().iadd_imm_s(index, 1);
        self.b.def_var(next, index);
        self.b.ins().jump(top, &[]);
        self.b.switch_to_block(over);
        let end = self.at();
        self.ends(node, end);
        self.b.ins().jump(whole.done, &[]);
    }

    /// Writes one thing, and goes where it is done.
    fn item(&mut self, item: &Item, site: Site) {
        match item {
            Item::Number(numbers, absent) => self.numbers(numbers, absent, site),
            Item::Leaf(number, plain, room) => {
                self.guard(site.value, site.slow);
                let room = self.room(room, site);
                let plain = match plain {
                    Plain::No => 0,
                    Plain::Bytes => kind::BYTES,
                    Plain::Text => kind::TEXT,
                };
                let number = self.number(*number as i64 | i64::from(plain) << 32);
                let at = self.at();
                let args = [self.record, number, site.value, room, at, site.node];
                let end = self.ask(Asks::leaf, &args);
                self.goes_on(end);
                self.b.ins().jump(site.done, &[]);
            }
            Item::Held(held) => self.held(held, site),
            Item::Choice(choice) => self.choice(choice, site),
            // One is never an element, and never in a choice.
            Item::Column(_) => _ = self.b.ins().jump(site.slow, &[]),
        }
    }

    /// The room that something has, or -1.
    fn room(&mut self, room: &Room, site: Site) -> Value {
        match room {
            Room::Open => self.number(-1),
            Room::Sized(size) => {
                let size = self.num(size, site.index, site.slow);
                let below = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, size, 0);
                self.unless(below, site.slow);
                size
            }
            Room::Left => {
                let long = self.of_context(offset_of!(Context, long));
                let at = self.at();
                let left = self.b.ins().isub(long, at);
                let none = self.number(-1);
                // That of a window that is of no length is below too.
                let is = self.b.ins().icmp(IntCC::SignedGreaterThanOrEqual, long, at);
                self.b.ins().select(is, left, none)
            }
        }
    }

    fn numbers(&mut self, numbers: &Order2, absent: &Absent, site: Site) {
        let (first, field) = numbers.first;
        let Some((other, second)) = numbers.other else {
            return self.prim(first, field, absent, site);
        };
        let order = self.half(self.record, offset_of!(Record, order) as i32);
        let (ask, on) = (self.b.create_block(), self.b.create_block());
        self.b.append_block_param(on, types::I64);
        self.b.set_cold_block(ask);
        self.b.ins().brif(order, on, &[order.into()], ask, &[]);
        self.b.switch_to_block(ask);
        let asked = self.ask(Asks::order, &[self.record]);
        (self.b.ins()).brif(asked, on, &[asked.into()], site.slow, &[]);
        self.b.switch_to_block(on);
        let order = self.b.block_params(on)[0];
        let is_first = self.b.ins().icmp_imm_s(IntCC::Equal, order, 1);
        let (one, two) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(is_first, one, &[], two, &[]);
        self.b.switch_to_block(one);
        self.prim(first, field, absent, site);
        self.b.switch_to_block(two);
        self.prim(other, second, absent, site);
    }

    fn prim(&mut self, prim: Prim, field_number: usize, absent: &Absent, site: Site) {
        let (given, not) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(site.value, given, &[], not, &[]);
        let is_float = prim.kind() == Kind::Float;

        self.b.switch_to_block(not);
        match absent {
            Absent::Free => {
                let zero = self.number(0);
                self.stored(prim, zero, field_number, site, true);
            }
            Absent::Is(num) if !is_float => {
                let word = self.num(num, site.index, site.slow);
                self.fits(prim, word, site.slow);
                self.stored(prim, word, field_number, site, false);
            }
            Absent::Is(_) | Absent::Asked => _ = self.b.ins().jump(site.slow, &[]),
        }

        self.b.switch_to_block(given);
        let cell = self.cell(site.value);
        let is = self.half(cell, offset_of!(Cell, kind) as i32);
        let wanted = if is_float { kind::FLOAT } else { kind::INT };
        let is = self.b.ins().band_imm_s(is, i64::from(wanted));
        let (told, ask) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(ask);
        self.b.ins().brif(is, told, &[], ask, &[]);
        self.b.switch_to_block(told);
        let word = self.word(cell, offset_of!(Cell, number));
        let word = match (is_float, prim.size()) {
            (true, 4) => self.single(word, site.slow),
            (true, _) => word,
            _ => {
                self.fits(prim, word, site.slow);
                word
            }
        };
        self.stored(prim, word, field_number, site, false);

        self.b.switch_to_block(ask);
        let number = self.field_of(field_number);
        let at = self.at();
        let args = [self.record, number, site.value, at, site.node];
        let end = self.ask(Asks::value, &args);
        self.goes_on(end);
        self.b.ins().jump(site.done, &[]);
    }

    /// Goes on when a number is one of those of a primitive.
    fn fits(&mut self, prim: Prim, word: Value, otherwise: Block) {
        let bits = 8 * prim.size() as i64;
        let is_out = match (prim.kind(), bits) {
            (Kind::Unsigned, 64) => self.b.ins().icmp_imm_s(IntCC::SignedLessThan, word, 0),
            (Kind::Unsigned, _) => self.b.ins().ushr_imm_u(word, bits),
            (_, 64) => return,
            _ => {
                let cut = self.b.ins().ishl_imm_u(word, 64 - bits);
                let cut = self.b.ins().sshr_imm_u(cut, 64 - bits);
                self.b.ins().icmp(IntCC::NotEqual, cut, word)
            }
        };
        self.unless(is_out, otherwise);
    }

    /// The bits of a float in four bytes: elsewhere when it would be infinite
    /// or zero there, and is not.
    fn single(&mut self, word: Value, otherwise: Block) -> Value {
        let double = self.b.ins().bitcast(types::F64, MemFlagsData::new(), word);
        let single = self.b.ins().fdemote(types::F32, double);
        let back = self.b.ins().fpromote(types::F64, single);
        for edge in [0.0, f64::INFINITY] {
            let edge = self.b.ins().f64const(edge);
            let (one, two) = (self.b.ins().fabs(double), self.b.ins().fabs(back));
            let one = self.b.ins().fcmp(FloatCC::Equal, one, edge);
            let two = self.b.ins().fcmp(FloatCC::Equal, two, edge);
            let is_same = self.b.ins().icmp(IntCC::Equal, one, two);
            self.guard(is_same, otherwise);
        }
        let bits = self
            .b
            .ins()
            .bitcast(types::I32, MemFlagsData::new(), single);
        self.b.ins().uextend(types::I64, bits)
    }

    /// Where the next so many bytes go, when there is room for them, and the
    /// place after them.
    fn next(&mut self, long: usize, otherwise: Block) -> (Value, Value) {
        let at = self.at();
        let end = self.b.ins().iadd_imm_s(at, long as i64);
        let limit = self.of_context(offset_of!(Context, limit));
        let fits = (self.b.ins()).icmp(IntCC::UnsignedLessThanOrEqual, end, limit);
        self.guard(fits, otherwise);
        (at, end)
    }

    /// Stores a word that fits as a primitive, and goes where it is done.
    fn stored(&mut self, prim: Prim, word: Value, number: usize, site: Site, is_free: bool) {
        let (at, end) = self.next(prim.size(), site.slow);
        let order = prim.order().unwrap_or(Order::Little);
        self.store(prim.size(), word, order, at, None);
        let field = self.field_of(number);
        self.note(field, site.value, site.node, (at, end), is_free);
        self.b.def_var(self.at, end);
        self.b.ins().jump(site.done, &[]);
    }

    /// Stores 1, 2, 4 or 8 bytes, and which bits of them a value says.
    fn store(&mut self, long: usize, word: Value, order: Order, at: Value, mask: Option<u64>) {
        let ty = match long {
            1 => types::I8,
            2 => types::I16,
            4 => types::I32,
            _ => types::I64,
        };
        let cut = |b: &mut FunctionBuilder<'_>, word| match ty {
            types::I64 => word,
            ty => b.ins().ireduce(ty, word),
        };
        for (to, word) in [
            (offset_of!(Context, bytes), word),
            (
                offset_of!(Context, said),
                match mask {
                    None => self.number(-1),
                    Some(mask) => self.number(mask as i64),
                },
            ),
        ] {
            let to = self.of_context(to);
            let to = self.b.ins().iadd(to, at);
            let word = cut(&mut self.b, word);
            let word = match order {
                Order::Big if long > 1 => self.b.ins().bswap(word),
                _ => word,
            };
            self.b.ins().store(bytes(), word, to, 0);
        }
    }

    fn cell(&mut self, value: Value) -> Value {
        let cells = self.of_context(offset_of!(Context, cells));
        let past = (self.b.ins()).imul_imm_s(value, size_of::<Cell>() as i64);
        self.b.ins().iadd(cells, past)
    }

    /// The cell of a value that is given and of a kind.
    fn of_kind(&mut self, value: Value, wanted: u32, otherwise: Block) -> Value {
        // The value 0 is that of the file, which no field is.
        self.guard(value, otherwise);
        let cell = self.cell(value);
        let is = self.half(cell, offset_of!(Cell, kind) as i32);
        let is = self.b.ins().band_imm_s(is, i64::from(wanted));
        self.guard(is, otherwise);
        cell
    }

    /// Adds a field that was written, and gives its number.
    fn note(
        &mut self,
        number: Value,
        value: Value,
        holder: Value,
        (start, end): (Value, Value),
        is_free: bool,
    ) -> Value {
        let node = self.of_context(offset_of!(Context, next));
        let most = self.of_context(offset_of!(Context, most));
        let is_full = self.b.ins().icmp(IntCC::Equal, node, most);
        let (full, on) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(full);
        self.b.ins().brif(is_full, full, &[], on, &[]);
        self.b.switch_to_block(full);
        self.ask(Asks::more, &[]);
        self.b.ins().jump(on, &[]);
        self.b.switch_to_block(on);
        let to = self.noted(node);
        let window = self.of_context(offset_of!(Context, window));
        let none = self.number(i64::from(NOWHERE));
        let value = self.b.ins().select(value, value, none);
        let is_free = self.number(i64::from(is_free));
        for (at, word) in [
            (offset_of!(Noted, start), start),
            (offset_of!(Noted, end), end),
            (offset_of!(Noted, node), holder),
        ] {
            self.b.ins().store(field(), word, to, at as i32);
        }
        for (at, word) in [
            (offset_of!(Noted, window), window),
            (offset_of!(Noted, field), number),
            (offset_of!(Noted, at), value),
            (offset_of!(Noted, is_free), is_free),
        ] {
            self.b.ins().istore32(field(), word, to, at as i32);
        }
        let next = self.b.ins().iadd_imm_s(node, 1);
        let to = offset_of!(Context, next) as i32;
        self.b.ins().store(field(), next, self.context, to);
        node
    }

    /// The address of a field that was not handed over.
    fn noted(&mut self, node: Value) -> Value {
        let first = self.of_context(offset_of!(Context, first));
        let all = self.of_context(offset_of!(Context, noted));
        let past = self.b.ins().isub(node, first);
        let past = self.b.ins().imul_imm_s(past, size_of::<Noted>() as i64);
        self.b.ins().iadd(all, past)
    }

    /// Says where a field ends.
    fn ends(&mut self, node: Value, end: Value) {
        let first = self.of_context(offset_of!(Context, first));
        let is_here = (self.b.ins()).icmp(IntCC::UnsignedGreaterThanOrEqual, node, first);
        let here = self.b.create_block();
        let (gone, on) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(gone);
        self.b.ins().brif(is_here, here, &[], gone, &[]);
        self.b.switch_to_block(here);
        let to = self.noted(node);
        let past = offset_of!(Noted, end) as i32;
        self.b.ins().store(field(), end, to, past);
        self.b.ins().jump(on, &[]);
        self.b.switch_to_block(gone);
        self.ask(Asks::ends, &[node, end]);
        self.b.ins().jump(on, &[]);
        self.b.switch_to_block(on);
    }

    fn held(&mut self, held: &Held, site: Site) {
        self.guard(site.value, site.slow);
        let long = held.window.as_ref().map(|(_, room)| self.room(room, site));
        let ty = self.type_of(held.ty);
        let place = self.pair(site.place, site.index);
        let opened = self.ask(Asks::open, &[ty, self.record, site.value, place]);
        self.guard(opened, site.slow);
        if self.stands {
            let at = self.at();
            let start = offset_of!(Record, start) as i32;
            self.b.ins().store(field(), at, opened, start);
        }
        for (index, num) in held.params.iter().enumerate() {
            let Some(num) = num else {
                continue;
            };
            // One that is not known stays so.
            let next = self.b.create_block();
            let word = self.num(num, site.index, next);
            let is = self.number(1);
            self.b.ins().store(field(), is, opened, param(index));
            self.b.ins().store(field(), word, opened, param(index) + 8);
            self.b.ins().jump(next, &[]);
            self.b.switch_to_block(next);
        }
        let number = self.field_of(held.field);
        let at = self.at();
        let linked = field().with_readonly(true);
        let code = 8 * tie::CODE as i32;
        let code = self.b.ins().load(types::I64, linked, ty, code);
        let end = match (&held.window, long) {
            (Some((window, _)), Some(long)) => {
                let window = self.number(*window as i64);
                let entered = self.ask(Asks::enter, &[opened, window, long, at]);
                let refused = (self.b.ins()).icmp_imm_s(IntCC::SignedLessThan, entered, 0);
                self.unless(refused, self.leave);
                let start = self.number(0);
                let node = self.note(number, site.value, site.node, (start, start), false);
                let end = self.call(3, code, &[opened, start, node]);
                let refused = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, end, 0);
                self.unless(refused, self.leave);
                self.ask(Asks::leave, &[self.record, window, end, at, node])
            }
            _ => {
                let node = self.note(number, site.value, site.node, (at, at), false);
                let end = self.call(3, code, &[opened, at, node]);
                let refused = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, end, 0);
                self.unless(refused, self.leave);
                self.ends(node, end);
                end
            }
        };
        self.goes_on(end);
        self.b.ins().jump(site.done, &[]);
    }

    fn choice(&mut self, choice: &Choice, site: Site) {
        let blocks: Vec<Block> = (choice.cases.iter())
            .map(|_| self.b.create_block())
            .collect();
        let other = self.b.create_block();
        match &choice.on {
            On::Number(on) => {
                let on = self.num(on, site.index, site.slow);
                let mut switch = Switch::new();
                let mut seen: Vec<i64> = Vec::new();
                for ((key, _), block) in choice.cases.iter().zip(&blocks) {
                    if let Key::Number(number) = key
                        && !seen.contains(number)
                    {
                        seen.push(*number);
                        switch.set_entry(u128::from(*number as u64), *block);
                    }
                }
                switch.emit(&mut self.b, on, other);
            }
            On::Text(way, place, is_ascii) => {
                let of = self.way(way, site.index, site.slow);
                let value = self.half(of, entry(*place));
                let wanted = if *is_ascii { kind::BYTES } else { kind::TEXT };
                let cell = self.of_kind(value, wanted, site.slow);
                for ((key, _), block) in choice.cases.iter().zip(&blocks) {
                    if let Key::Text(text) = key {
                        let is = self.is(cell, text);
                        self.unless(is, *block);
                    }
                }
                if *is_ascii {
                    let is = self.is_ascii(cell);
                    self.guard(is, site.slow);
                }
                self.b.ins().jump(other, &[]);
            }
        }
        for ((_, item), block) in choice.cases.iter().zip(blocks) {
            self.b.switch_to_block(block);
            match item {
                Some(item) => self.item(item, site),
                None => _ = self.b.ins().jump(site.slow, &[]),
            }
        }
        self.b.switch_to_block(other);
        match &choice.other {
            Other::Item(item) => self.item(item, site),
            Other::Asked => _ = self.b.ins().jump(site.slow, &[]),
            // One that is given is refused.
            Other::Nothing => {
                (self.b.ins()).brif(site.value, site.slow, &[], site.done, &[]);
            }
        }
    }

    /// Bits of whole bytes, all put together.
    fn bits(&mut self, bits: &Bits) {
        let (slow, done) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slow);
        let long = 8 * bits.bytes as i64;
        let (mut taken, mut all, mut mask) = (0, None, 0u64);
        let mut values = Vec::new();
        for bit in &bits.all {
            let width = i64::from(bit.width);
            let value = self.half(self.record, entry(bit.place));
            let wanted = if width == 1 { kind::BOOL } else { kind::INT };
            let cell = self.of_kind(value, wanted, slow);
            let word = self.word(cell, offset_of!(Cell, number));
            if width < 64 {
                let is_out = self.b.ins().ushr_imm_u(word, width);
                self.unless(is_out, slow);
            } else {
                let is_out = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, word, 0);
                self.unless(is_out, slow);
            }
            let past = match bits.order {
                Order::Big => long - taken - width,
                Order::Little => taken,
            };
            let word = self.b.ins().ishl_imm_u(word, past);
            all = Some(match all {
                None => word,
                Some(all) => self.b.ins().bor(all, word),
            });
            mask |= (u64::MAX >> (64 - width)) << past;
            values.push((value, taken, taken + width));
            taken += width;
        }
        let last = bits.all.last().expect("a step of bits has some");
        self.starts((taken as usize - usize::from(last.width)) / 8);
        let (at, end) = self.next(bits.bytes, slow);
        let all = all.expect("a step of bits has some");
        // In pieces of as many bytes as one store takes.
        let mut left = bits.bytes;
        while left > 0 {
            let piece = [8, 4, 2, 1].into_iter().find(|piece| *piece <= left);
            let piece = piece.expect("one byte at least");
            let done = bits.bytes - left;
            let past = 8 * match bits.order {
                Order::Big => left - piece,
                Order::Little => done,
            };
            let word = self.b.ins().ushr_imm_u(all, past as i64);
            let to = self.b.ins().iadd_imm_s(at, done as i64);
            self.store(piece, word, bits.order, to, Some(mask >> past));
            left -= piece;
        }
        for (bit, (value, from, to)) in bits.all.iter().zip(values) {
            let number = self.field_of(bit.field);
            let start = self.b.ins().iadd_imm_s(at, from / 8);
            let end = self.b.ins().iadd_imm_s(at, (to + 7) / 8);
            self.note(number, value, self.node, (start, end), false);
        }
        self.b.def_var(self.at, end);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(slow);
        self.asked(bits.all[0].place, last.place + 1);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
    }

    /// The record at the end of a way.
    fn way(&mut self, way: &Way, index: Option<Value>, fail: Block) -> Value {
        let mut here = self.record;
        for hop in &way.0 {
            let (next, to) = match hop {
                Hop::Parent(to) => (self.word(here, offset_of!(Record, parent)), to),
                Hop::Root(to) => (self.word(here, offset_of!(Record, root)), to),
                Hop::Field(place, to) => {
                    let value = self.half(here, entry(*place));
                    let cell = self.of_kind(value, kind::MAP, fail);
                    (self.word(cell, offset_of!(Cell, word)), to)
                }
                Hop::Element(place, at, to) => {
                    let value = self.element_of(here, *place, at, index, fail);
                    let cell = self.of_kind(value, kind::MAP, fail);
                    (self.word(cell, offset_of!(Cell, word)), to)
                }
            };
            self.guard(next, fail);
            // One of another type has its fields elsewhere.
            let is = self.word(next, offset_of!(Record, tie));
            let wanted = self.type_of(*to);
            let is_it = self.b.ins().icmp(IntCC::Equal, is, wanted);
            self.guard(is_it, fail);
            here = next;
        }
        here
    }

    /// The place among the values of an element of a list.
    fn element_of(
        &mut self,
        of: Value,
        place: usize,
        at: &Num,
        index: Option<Value>,
        fail: Block,
    ) -> Value {
        let value = self.half(of, entry(place));
        let list = self.of_kind(value, kind::LIST, fail);
        self.filled(value, list);
        let at = self.num(at, index, fail);
        let count = self.half(list, offset_of!(Cell, long) as i32);
        let is_there = self.b.ins().icmp(IntCC::UnsignedLessThan, at, count);
        self.guard(is_there, fail);
        let items = self.word(list, offset_of!(Cell, word));
        let past = self.b.ins().ishl_imm_u(at, 2);
        let item = self.b.ins().iadd(items, past);
        self.half(item, 0)
    }

    /// Sees to it that the elements of a list have their cells: a column goes
    /// without.
    fn filled(&mut self, value: Value, list: Value) {
        let is = self.half(list, offset_of!(Cell, kind) as i32);
        let is_late = self.b.ins().band_imm_s(is, i64::from(kind::LATE));
        let (late, on) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(late);
        self.b.ins().brif(is_late, late, &[], on, &[]);
        self.b.switch_to_block(late);
        self.ask(Asks::fill, &[value]);
        self.b.ins().jump(on, &[]);
        self.b.switch_to_block(on);
    }

    /// Whether the bytes of a cell are these: 1 or 0.
    fn is(&mut self, cell: Value, text: &[u8]) -> Value {
        let long = self.half(cell, offset_of!(Cell, long) as i32);
        let is_as_long = (self.b.ins()).icmp_imm_s(IntCC::Equal, long, text.len() as i64);
        let (same, done) = (self.b.create_block(), self.b.create_block());
        self.b.append_block_param(done, types::I64);
        let no = self.number(0);
        self.b.ins().brif(is_as_long, same, &[], done, &[no.into()]);
        self.b.switch_to_block(same);
        let one = self.word(cell, offset_of!(Cell, word));
        let past = self.tables.put(text);
        let tables = self.tied(tie::TABLES);
        let other = self.b.ins().iadd_imm_s(tables, past as i64);
        let is = self.ask(Asks::same, &[one, other, long]);
        self.b.ins().jump(done, &[is.into()]);
        self.b.switch_to_block(done);
        self.b.block_params(done)[0]
    }

    /// Whether the bytes of a cell are all of ASCII: 1 or 0.
    fn is_ascii(&mut self, cell: Value) -> Value {
        let bytes = self.word(cell, offset_of!(Cell, word));
        let long = self.half(cell, offset_of!(Cell, long) as i32);
        self.ask(Asks::ascii, &[bytes, long])
    }

    /// The number that an expression is. Where something of it is not known,
    /// or it leaves 64 bits, goes to `fail`.
    fn num(&mut self, num: &Num, index: Option<Value>, fail: Block) -> Value {
        match num {
            Num::Known(number) => self.number(*number),
            Num::Value(way, place) => {
                let of = self.way(way, index, fail);
                let value = self.half(of, entry(*place));
                let cell = self.of_kind(value, kind::INT, fail);
                self.word(cell, offset_of!(Cell, number))
            }
            Num::Truth(way, place) => {
                let of = self.way(way, index, fail);
                let value = self.half(of, entry(*place));
                let cell = self.of_kind(value, kind::BOOL, fail);
                self.word(cell, offset_of!(Cell, number))
            }
            Num::Element(way, place, at) => {
                let of = self.way(way, index, fail);
                let value = self.element_of(of, *place, at, index, fail);
                let cell = self.of_kind(value, kind::INT, fail);
                self.word(cell, offset_of!(Cell, number))
            }
            Num::Count(way, place) | Num::Long(way, place) => {
                let wanted = match num {
                    Num::Count(..) => kind::LIST,
                    _ => kind::BYTES,
                };
                let of = self.way(way, index, fail);
                let value = self.half(of, entry(*place));
                let cell = self.of_kind(value, wanted, fail);
                self.half(cell, offset_of!(Cell, long) as i32)
            }
            Num::Param(way, number) => {
                let of = self.way(way, index, fail);
                let at = param(*number);
                let is = self.b.ins().load(types::I64, field(), of, at);
                self.guard(is, fail);
                self.b.ins().load(types::I64, field(), of, at + 8)
            }
            Num::Is(way, place, same) => {
                let (wanted, bytes) = match same {
                    Same::Text(text) => (kind::TEXT, text),
                    Same::Bytes(bytes) | Same::Ascii(bytes) => (kind::BYTES, bytes),
                };
                let of = self.way(way, index, fail);
                let value = self.half(of, entry(*place));
                let cell = self.of_kind(value, wanted, fail);
                let is = self.is(cell, bytes);
                if let Same::Ascii(_) = same {
                    // Other bytes may be of no text.
                    let is_one = self.is_ascii(cell);
                    self.guard(is_one, fail);
                }
                is
            }
            Num::Digits(way, place, radix) => {
                let of = self.way(way, index, fail);
                let value = self.half(of, entry(*place));
                let cell = self.of_kind(value, kind::TEXT, fail);
                let bytes = self.word(cell, offset_of!(Cell, word));
                let long = self.half(cell, offset_of!(Cell, long) as i32);
                let radix = self.number(i64::from(*radix));
                let number = self.ask(Asks::digits, &[bytes, long, radix]);
                let is_one = (self.b.ins()).icmp_imm_s(IntCC::NotEqual, number, NO_DIGITS);
                self.guard(is_one, fail);
                number
            }
            Num::Among(of, least, most) => {
                let of = self.num(of, index, fail);
                for (bound, cc) in [
                    (*least, IntCC::SignedGreaterThanOrEqual),
                    (*most, IntCC::SignedLessThanOrEqual),
                ] {
                    if bound != i64::MIN && bound != i64::MAX {
                        let bound = self.number(bound);
                        let is_in = self.b.ins().icmp(cc, of, bound);
                        self.guard(is_in, fail);
                    }
                }
                of
            }
            Num::At => self.at(),
            Num::Size => {
                let long = self.of_context(offset_of!(Context, long));
                let none = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, long, 0);
                self.unless(none, fail);
                long
            }
            Num::Index => match index {
                Some(index) => index,
                None => {
                    self.b.ins().jump(fail, &[]);
                    let never = self.b.create_block();
                    self.b.switch_to_block(never);
                    self.number(0)
                }
            },
            Num::Negative(of) => {
                let zero = Num::Known(0);
                self.two(Do::Sub, [&zero, of], index, fail)
            }
            Num::Inverted(of) => {
                let of = self.num(of, index, fail);
                self.b.ins().bnot(of)
            }
            Num::Not(of) => {
                let of = self.num(of, index, fail);
                self.b.ins().bxor_imm_s(of, 1)
            }
            // What is not needed is not worked out: it may not be known.
            Num::And(both) => {
                let no = Num::Known(0);
                self.either(&both[0], &both[1], &no, index, fail)
            }
            Num::Or(both) => {
                let yes = Num::Known(1);
                self.either(&both[0], &yes, &both[1], index, fail)
            }
            Num::When(both) => {
                let is = self.num(&both[0], index, fail);
                self.guard(is, fail);
                self.num(&both[1], index, fail)
            }
            Num::If(all) => self.either(&all[0], &all[1], &all[2], index, fail),
            Num::Two(op, both) => self.two(*op, [&both[0], &both[1]], index, fail),
        }
    }

    fn either(
        &mut self,
        cond: &Num,
        then: &Num,
        other: &Num,
        index: Option<Value>,
        fail: Block,
    ) -> Value {
        let holds = self.num(cond, index, fail);
        let (one, two) = (self.b.create_block(), self.b.create_block());
        let done = self.b.create_block();
        self.b.append_block_param(done, types::I64);
        self.b.ins().brif(holds, one, &[], two, &[]);
        for (block, num) in [(one, then), (two, other)] {
            self.b.switch_to_block(block);
            let is = self.num(num, index, fail);
            self.b.ins().jump(done, &[is.into()]);
        }
        self.b.switch_to_block(done);
        self.b.block_params(done)[0]
    }

    fn two(&mut self, op: Do, both: [&Num; 2], index: Option<Value>, fail: Block) -> Value {
        let [a, b] = both.map(|one| self.num(one, index, fail));
        let compared = |this: &mut Self, how| {
            let is = this.b.ins().icmp(how, a, b);
            this.b.ins().uextend(types::I64, is)
        };
        match op {
            Do::Add => {
                let sum = self.b.ins().iadd(a, b);
                let (one, two) = (self.b.ins().bxor(a, sum), self.b.ins().bxor(b, sum));
                let lost = self.b.ins().band(one, two);
                self.not_below(lost, fail);
                sum
            }
            Do::Sub => {
                let less = self.b.ins().isub(a, b);
                let (one, two) = (self.b.ins().bxor(a, b), self.b.ins().bxor(a, less));
                let lost = self.b.ins().band(one, two);
                self.not_below(lost, fail);
                less
            }
            Do::Mul => {
                let (low, high) = (self.b.ins().imul(a, b), self.b.ins().smulhi(a, b));
                let sign = self.b.ins().sshr_imm_u(low, 63);
                let is_whole = self.b.ins().icmp(IntCC::Equal, high, sign);
                self.guard(is_whole, fail);
                low
            }
            Do::Div | Do::Rem => {
                let above = self.b.ins().icmp_imm_s(IntCC::SignedGreaterThan, b, 0);
                self.guard(above, fail);
                let (many, left) = (self.b.ins().sdiv(a, b), self.b.ins().srem(a, b));
                // Rounded down.
                let below = self.b.ins().sshr_imm_u(left, 63);
                match op {
                    Do::Div => self.b.ins().iadd(many, below),
                    _ => {
                        let more = self.b.ins().band(b, below);
                        self.b.ins().iadd(left, more)
                    }
                }
            }
            Do::Shl => {
                let few = self.b.ins().icmp_imm_s(IntCC::UnsignedLessThan, b, 63);
                self.guard(few, fail);
                let up = self.b.ins().ishl(a, b);
                let back = self.b.ins().sshr(up, b);
                let is_whole = self.b.ins().icmp(IntCC::Equal, back, a);
                self.guard(is_whole, fail);
                up
            }
            Do::Shr => {
                let few = self.b.ins().icmp_imm_s(IntCC::UnsignedLessThan, b, 64);
                self.guard(few, fail);
                self.b.ins().sshr(a, b)
            }
            Do::And => self.b.ins().band(a, b),
            Do::Or => self.b.ins().bor(a, b),
            Do::Xor => self.b.ins().bxor(a, b),
            Do::Eq => compared(self, IntCC::Equal),
            Do::Ne => compared(self, IntCC::NotEqual),
            Do::Lt => compared(self, IntCC::SignedLessThan),
            Do::Le => compared(self, IntCC::SignedLessThanOrEqual),
            Do::Gt => compared(self, IntCC::SignedGreaterThan),
            Do::Ge => compared(self, IntCC::SignedGreaterThanOrEqual),
        }
    }

    fn not_below(&mut self, lost: Value, fail: Block) {
        let is = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, lost, 0);
        self.unless(is, fail);
    }
}
