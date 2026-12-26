//! From a plan to Cranelift's intermediate representation.
//!
//! One function per rule, compiled as a unit (`trame_core::plan::Unit`):
//! the code depends on the body of the rule and on nothing else of its
//! plan. It holds no address, no index of a rule and no index of a field.
//! What differs from one use of a unit to the next is in a record the
//! function is handed: the rules it calls, the fields it records. The same
//! unit gives the same text on every machine of one kind, and its machine
//! code calls nothing by name, so it runs wherever it is put.
//!
//! Every function has the signature
//! `(context, record, position, limit, depth, parameters...) -> result`,
//! all 64-bit integers. The result is the position after the rule, or one
//! of the negative codes below. The numbers a rule gives back do not go
//! through the result: the rule leaves them in the context where it ends,
//! and the call that has slots for them reads them there before anything
//! else is called.
//!
//! Inside a function the position and the slots are variables; the limit of
//! the current view is a value handed down, so leaving a sub-view restores
//! nothing. An operation that fails jumps to the block its caller gave it.
//! What catches failures puts the position and the number of spans back,
//! exactly where the reference engine does.
//!
//! Bytes are decoded by the host, not by generated code: `Op::Decode` calls
//! the function whose address the context holds, which makes the stream
//! and says in the context where it is. The code holds no address of it. A
//! function that is not in the plan is named, never pointed at: see
//! `crate::function`. Bytes are made by the host too, for `Op::Make`: see
//! `crate::make`.
//!
//! The host knows where every stream of the run is, and the context holds
//! the one being read alone. `Op::At` compares its addresses with that one,
//! and in a plan that neither decodes nor makes bytes that is all. In
//! another (`Unit::crosses`), when they are not of the stream being read,
//! the function that decodes is asked for the stream they are of, and says
//! in the context where it is.

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    AbiParam, Block, Endianness, Function, InstBuilder, MemFlagsData, SigRef, Signature, StackSlot,
    StackSlotData, StackSlotKind, UserFuncName, Value, types,
};
use cranelift_codegen::isa::{CallConv, TargetFrontendConfig, TargetIsa};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use std::cell::Cell;
use std::collections::HashMap;
use std::mem::{MaybeUninit, offset_of, size_of};
use trame_core::plan::{
    Bound, ByteSet, Decoder, Given, MAX_ARGS, MAX_CHANGES, MAX_DEPTH, MAX_PIECES, MAX_SLOTS, Make,
    NAN, Num, NumOp, Op, RUN_STEP, Rule, Span, Unit,
};
use trame_core::prim::{Kind, Order, Prim};

/// The rule does not match.
pub(crate) const FAIL: i64 = -1;
/// Operations nested deeper than the bound.
pub(crate) const TOO_DEEP: i64 = -2;
/// No room left for a span: the caller runs again with more.
pub(crate) const SPANS_FULL: i64 = -3;
/// No step left to take.
pub(crate) const TOO_LONG: i64 = -4;
/// The streams would hold more bytes than they may.
pub(crate) const TOO_MUCH: i64 = -5;
/// A function that decodes ended the run: the host says which and how.
pub(crate) const BROKEN: i64 = -6;
/// What reads a type gave up: the host says which and why.
pub(crate) const GAVE_UP: i64 = -7;

/// The version of what generated code reads and writes besides its
/// arguments: [`Context`], [`record`] and the spans. Code kept on disk goes
/// with one version and is not run by a program that has another. Raise it
/// with any change there.
pub(crate) const LAYOUT: u32 = 10;

/// The version of the code this module generates. Raise it with any change
/// to the code of a unit: code kept on disk under the version before is then
/// left aside. Without that, a unit compiled before the change goes on
/// running as it was.
pub(crate) const CODE: u32 = 20;

/// A number of so many operations is worked out once, where a slot takes it
/// ([`Emit::now`]).
const LONG: usize = 4;

/// What generated code reads and writes besides its arguments.
#[repr(C)]
pub(crate) struct Context {
    /// Where the byte at address 0 would be: the bytes of the stream being
    /// read are at this plus their address. It is the start of the input
    /// while the input is read.
    pub input: *const u8,
    pub spans: *mut Span,
    pub span_len: u64,
    pub span_cap: u64,
    /// How many bytes the stream being read holds.
    pub input_len: u64,
    /// How many steps the run may still take.
    pub steps: u64,
    /// The address of the first byte of the stream being read: 0 for the
    /// input.
    pub base: u64,
    /// What `Op::Decode` calls.
    pub decode: Decode,
    /// What that function works with. Generated code reads nothing of it.
    pub host: *mut (),
    /// What `NumOp::FRem` calls.
    pub remainder: Remainder,
    /// What `Op::Make` calls.
    pub make: Making,
    /// What is called where there is no room for more spans.
    pub grow: Grow,
    /// What the rule that last matched gives back to the one that called
    /// it. It comes after what the code of nearly every rule may read, so
    /// that no place of that depends on how many numbers a rule may give:
    /// what comes after it is for the few that try something, or say what
    /// they read. Nothing is written there before a run: a rule that matches
    /// writes each number it gives, and the call that follows reads those
    /// and no other.
    ///
    /// It is also where the numbers handed to a function that decodes are
    /// left for the host ([`decoding::FUNCTION`]), those that bytes are made
    /// with ([`Making`]) and those that go with what is read
    /// ([`decoding::OPEN`]): what a rule gave was taken from here before.
    pub given: MaybeUninit<[i64; MAX_SLOTS]>,
    /// How many steps the run may still take elsewhere: in what is tried,
    /// or while that is tried in what is not.
    pub apart: u64,
    /// Whether the run is in an `Op::Tried`, or is inside another run: 1, or
    /// 0. What is decoded meanwhile counts apart too.
    pub trying: u64,
    /// How many of the entries of the host are what is being read now
    /// ([`decoding::OPEN`]): those after them are over.
    pub opened: u64,
}

/// The function of the host that decodes the bytes of a view,
/// `(context, position, limit, kind, a, b) -> result`. The kind is one of
/// [`decoding`], and `a` and `b` what it says. It makes a stream of the
/// bytes from the position to the limit, sets `input`, `input_len` and
/// `base` of the context to those of that stream, takes the steps the
/// decoding costs from `steps`, and gives the address the stream starts
/// at; or one of the negative codes, and then the context is as it was but
/// for its steps. For [`decoding::VIEW`] it makes no stream and takes no
/// step: the stream is the one that both addresses are of. For
/// [`decoding::OPEN`] and [`decoding::AGAIN`] the stream being read stays.
pub(crate) type Decode = unsafe extern "C" fn(*mut Context, i64, i64, i64, i64, i64) -> i64;

/// The function of the host that works out `NumOp::FRem` of two numbers:
/// Cranelift has no instruction for it. It touches nothing else.
pub(crate) type Remainder = extern "C" fn(i64, i64) -> i64;

/// The function of the host that makes bytes, `(context, address, length)
/// -> result`. What it makes is said by so many bytes at that address of the
/// memory of the process, which `crate::make::written` wrote and which stand
/// among the tables of the unit; the numbers it works with are the first of
/// `given`, in the order of `Make::nums`. It makes a stream, takes the steps
/// that costs from `steps`, leaves how many bytes it made in the first place
/// of `given`, and gives the address the stream starts at; or one of the
/// negative codes. The stream being read is the same after as before.
pub(crate) type Making = unsafe extern "C" fn(*mut Context, i64, i64) -> i64;

/// The function of the host that makes room for so many more spans at least,
/// `(context, more) -> result`: 0, and `spans` and `span_cap` of the context
/// say where they are then and how many there is room for; or [`SPANS_FULL`]
/// when there may be no more of them.
pub(crate) type Grow = unsafe extern "C" fn(*mut Context, i64) -> i64;

/// What generated code asks the host to decode with.
pub(crate) mod decoding {
    /// Each byte xored with the low eight bits of `a`.
    pub const XOR: i64 = 0;
    /// Each byte xored with the `b` bytes at the address `a` of the memory
    /// of the process, in turn: a key that stands among the tables of the
    /// unit.
    pub const KEY: i64 = 1;
    /// As `KEY`, with the `b` bytes at the address `a` of the run.
    pub const KEY_AT: i64 = 2;
    /// Each byte rotated to the left by `a` bits.
    pub const ROTATE: i64 = 3;
    /// The codec whose number is `a`.
    pub const CODEC: i64 = 4;
    /// The function that the `b` bytes at the address `a` of the memory of
    /// the process name: what `crate::function::written` wrote, which stands
    /// among the tables of the unit. The numbers it is handed are the first
    /// of `given`, one or two for each argument, and two numbers more follow
    /// them: how deep the run is, and the first field that is read next.
    pub const FUNCTION: i64 = 5;
    /// As `FUNCTION`, what reads a type that is not in the plan: what
    /// `crate::function::written_type` wrote. The address where what the
    /// type read ends is then left in the first place of `given`.
    pub const TYPE: i64 = 6;
    /// Nothing is decoded: the stream of the run that the position and the
    /// limit are both of, its end included, in this order, is wanted.
    /// [`FAIL`](super::FAIL) when there is none.
    pub const VIEW: i64 = 7;
    /// Nothing is decoded: from the position to the limit is being read by
    /// the rule whose record is at the address `a`, with the `b` first
    /// numbers of `given`. It takes no step, `opened` of the context is one
    /// more, and the answer is 0.
    pub const OPEN: i64 = 8;
    /// Nothing is decoded: how many spans there were when what `OPEN` would
    /// say was said, by the innermost rule that still reads it.
    /// [`FAIL`](super::FAIL) when none does. It takes the steps that
    /// `Opened::find` says.
    pub const AGAIN: i64 = 9;
    /// All the bytes, through the codec whose number is `a`, or as they
    /// stand where it is that of none.
    pub const LAYER: i64 = 10;
}

/// What a function is handed besides the context: a record, made when a
/// program is put together. Words of eight bytes: the address of the tables
/// of the unit, then for each rule it calls the address of its code and
/// that of its record, then the field each of its field numbers stands for,
/// then for each counted repetition, in the order of `Op::counted`, how many
/// rounds it may have when that is more than the bytes left: 0 when a round
/// takes a byte at least, `i64::MAX` when it may take none. That depends on
/// the rules the unit calls, so it is not in its code.
pub(crate) mod record {
    /// The most rules a unit may call, the most fields it may record and the
    /// most counted repetitions it may hold: every place in a record is then
    /// well inside what an offset holds.
    pub const MOST: usize = 1 << 16;

    /// The word that holds the address of the tables.
    pub const TABLES: usize = 0;

    /// The word that holds the address of the code of a call. The address
    /// of its record is in the next one.
    pub fn code(call: usize) -> usize {
        1 + 2 * call
    }

    /// The word that holds the field of a field number, in a unit that
    /// calls `calls` rules.
    pub fn field(calls: usize, number: usize) -> usize {
        code(calls) + number
    }

    /// The word that holds the rounds of a counted repetition, in a unit
    /// that calls `calls` rules and records `fields` fields.
    pub fn rounds(calls: usize, fields: usize, number: usize) -> usize {
        field(calls, fields) + number
    }

    /// How many words the record of a unit takes.
    pub fn words(calls: usize, fields: usize, counted: usize) -> usize {
        rounds(calls, fields, counted)
    }
}

const INPUT: i32 = offset_of!(Context, input) as i32;
const SPANS: i32 = offset_of!(Context, spans) as i32;
const SPAN_LEN: i32 = offset_of!(Context, span_len) as i32;
const SPAN_CAP: i32 = offset_of!(Context, span_cap) as i32;
const GIVEN: i32 = offset_of!(Context, given) as i32;
const INPUT_LEN: i32 = offset_of!(Context, input_len) as i32;
const STEPS: i32 = offset_of!(Context, steps) as i32;
const BASE: i32 = offset_of!(Context, base) as i32;
const DECODE: i32 = offset_of!(Context, decode) as i32;
const REMAINDER: i32 = offset_of!(Context, remainder) as i32;
const MAKE: i32 = offset_of!(Context, make) as i32;
const GROW: i32 = offset_of!(Context, grow) as i32;
const APART: i32 = offset_of!(Context, apart) as i32;
const TRYING: i32 = offset_of!(Context, trying) as i32;
const OPENED: i32 = offset_of!(Context, opened) as i32;
const SPAN_SIZE: i64 = size_of::<Span>() as i64;
const SPAN_START: i32 = offset_of!(Span, start) as i32;
const SPAN_END: i32 = offset_of!(Span, end) as i32;
const SPAN_FIELD: i32 = offset_of!(Span, field) as i32;
const SPAN_INSIDE: i32 = offset_of!(Span, inside) as i32;

const I64: types::Type = types::I64;

/// How many bytes one vector instruction tests. A run counts a step for as
/// many, so each block of a run is a step.
const WIDE: i64 = 16;
const _: () = assert!(WIDE as u64 == RUN_STEP);

// The numbers that a function is handed, two for each argument at most and
// how deep the run is and a field after them, and those that bytes are made
// with, two for each piece and each change at most, have their places in
// `given`.
const _: () = assert!(2 * MAX_ARGS + 1 < MAX_SLOTS);
const _: () = assert!(2 * (MAX_PIECES + MAX_CHANGES) <= MAX_SLOTS);

/// The most ranges a vector of bytes is compared with.
const MAX_RANGES: usize = 4;

/// The fewest bytes a set holds for its runs to be read with vectors. Runs
/// of a small set (white space, digits, one separator) are short, and the
/// vector code of every run is paid for when the plan is compiled: without
/// this rule the code of the JSON plan is 66 % larger, with it 8 %.
const WIDE_SET: u32 = 16;

/// The ranges of bytes that make `set`, each with its first and last byte.
pub(crate) fn ranges(set: ByteSet) -> Vec<(u8, u8)> {
    let mut found: Vec<(u8, u8)> = Vec::new();
    for byte in (0..=u8::MAX).filter(|byte| set.has(*byte)) {
        match found.last_mut() {
            Some((_, last)) if *last + 1 == byte => *last = byte,
            _ => found.push((byte, byte)),
        }
    }
    found
}

/// What a vector of bytes is compared with to find the end of a run of
/// `set`: a few ranges, and whether they are the set or what is outside it.
/// `None` when the set is small, or when both take more than a few ranges,
/// or none.
pub(crate) fn few_ranges(set: ByteSet) -> Option<(Vec<(u8, u8)>, bool)> {
    if set.len() < WIDE_SET {
        return None;
    }
    let (within, outside) = (ranges(set), ranges(set.inverted()));
    // Fewer ranges are fewer comparisons.
    let (chosen, inside) = if outside.len() < within.len() {
        (outside, false)
    } else {
        (within, true)
    };
    (1..=MAX_RANGES)
        .contains(&chosen.len())
        .then_some((chosen, inside))
}

/// What the code of a unit reads and never writes: a table for each byte set
/// that is tested through one, what is constant in each call of a function
/// that decodes, and what is constant in bytes to make. They stand in the
/// order the code refers to them.
#[derive(Default)]
pub(crate) struct Tables {
    /// The sets, each with the place of its table.
    sets: Vec<(ByteSet, usize)>,
    bytes: Vec<u8>,
}

impl Tables {
    /// Where the table of a set is.
    fn set(&mut self, set: ByteSet) -> usize {
        match self.sets.iter().find(|(known, _)| *known == set) {
            Some((_, place)) => *place,
            None => {
                let place = self.put(&set.table());
                self.sets.push((set, place));
                place
            }
        }
    }

    /// Adds these bytes, and gives where they are.
    fn put(&mut self, bytes: &[u8]) -> usize {
        let place = self.bytes.len();
        self.bytes.extend_from_slice(bytes);
        place
    }

    /// All of it, one after the other.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }
}

/// The signature of a rule that takes `params` parameters.
pub(crate) fn signature(conv: CallConv, params: usize) -> Signature {
    let mut signature = Signature::new(conv);
    let count = 5 + params;
    signature
        .params
        .extend((0..count).map(|_| AbiParam::new(I64)));
    signature.returns.push(AbiParam::new(I64));
    signature
}

/// The function of a rule of a checked plan, as the unit it is, and the
/// tables it uses.
pub(crate) fn function(rule: &Rule, unit: &Unit, machine: &dyn TargetIsa) -> (Function, Tables) {
    let (conv, config) = (machine.default_call_conv(), machine.frontend_config());
    let mut tables = Tables::default();
    let mut context = FunctionBuilderContext::new();
    // Every unit has the same name: nothing refers to a function by name.
    let name = UserFuncName::user(0, 0);
    let mut function = Function::with_name_signature(name, signature(conv, rule.params));
    let builder = FunctionBuilder::new(&mut function, &mut context);
    Emit::rule(builder, config, conv, rule, unit, &mut tables);
    (function, tables)
}

struct Emit<'a, 'b> {
    b: FunctionBuilder<'b>,
    conv: CallConv,
    /// The number the unit gives each rule it calls, and how many it calls.
    calls: HashMap<usize, usize>,
    /// The number the unit gives each field it records.
    fields: HashMap<u32, usize>,
    /// How many counted repetitions were met so far.
    counted: usize,
    /// Whether an `Op::At` may be of another stream than the one being read:
    /// `Unit::crosses`.
    crosses: bool,
    /// The signatures of the rules called so far, by number of arguments.
    signatures: Vec<(usize, SigRef)>,
    /// How many fields its body has, each counted once.
    recorded: i64,
    /// Where the spans are, while there is room for each field that may come
    /// before the next place where this is forgotten: see [`Emit::op`].
    room: Option<Value>,
    /// Where numbers are put for nobody to read: see [`Emit::now`].
    aside: Option<StackSlot>,
    tables: &'a mut Tables,
    context: Value,
    record: Value,
    input: Value,
    table_base: Value,
    /// How deep the rule was called.
    depth: Value,
    /// The levels its slots count for: its operations stand below them.
    levels: i64,
    pos: Variable,
    slots: Vec<Variable>,
    /// Holds a negative result on its way out of the function.
    result: Variable,
    /// Returns what `result` holds.
    leave: Block,
    /// Gives up: no step is left.
    too_long: Block,
}

/// Memory that is known to be there: a field of the context or of a span.
fn field() -> MemFlagsData {
    MemFlagsData::new().with_notrap().with_aligned(true)
}

/// A word of the record, which nothing writes while a program runs.
fn linked() -> MemFlagsData {
    field().with_readonly(true)
}

/// Bytes of the input, read after a check against the limit of the view.
fn bytes() -> MemFlagsData {
    MemFlagsData::new()
        .with_notrap()
        .with_endianness(Endianness::Little)
}

/// What a function gives when it comes to a bound that `Op::Tried` goes on
/// past.
fn passed(bound: Bound) -> i64 {
    match bound {
        Bound::Depth => TOO_DEEP,
        Bound::Steps => TOO_LONG,
        Bound::Decoded => TOO_MUCH,
        Bound::Reader => GAVE_UP,
    }
}

/// Whether running `op` can add a span.
fn records(op: &Op) -> bool {
    op.holds(&|op| matches!(op, Op::Field { .. } | Op::Worth { .. } | Op::Call { .. }))
}

/// How many fields stand in `op`.
fn recorded(op: &Op) -> i64 {
    let count = Cell::new(0);
    op.holds(&|op| {
        let one = matches!(op, Op::Field { .. } | Op::Worth { .. });
        count.set(count.get() + i64::from(one));
        false
    });
    count.get()
}

impl<'a, 'b> Emit<'a, 'b> {
    fn rule(
        mut b: FunctionBuilder<'b>,
        config: TargetFrontendConfig,
        conv: CallConv,
        rule: &Rule,
        unit: &Unit,
        tables: &'a mut Tables,
    ) {
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let params = b.block_params(entry).to_vec();
        let (context, record, limit, depth) = (params[0], params[1], params[3], params[4]);
        let pos = b.declare_var(I64);
        b.def_var(pos, params[2]);
        let result = b.declare_var(I64);
        let zero = b.ins().iconst(I64, 0);
        b.def_var(result, zero);
        // The first slots hold the parameters, the others start at zero.
        let slots: Vec<Variable> = (0..rule.slots)
            .map(|slot| {
                let variable = b.declare_var(I64);
                b.def_var(variable, params.get(5 + slot).copied().unwrap_or(zero));
                variable
            })
            .collect();
        let (leave, too_long) = (b.create_block(), b.create_block());
        let mut emit = Emit {
            input: zero,
            table_base: zero,
            b,
            conv,
            calls: (unit.calls.iter().copied().zip(0..)).collect(),
            fields: (unit.fields.iter().copied().zip(0..)).collect(),
            counted: 0,
            crosses: unit.crosses,
            signatures: Vec::new(),
            recorded: recorded(&rule.body),
            room: None,
            aside: None,
            tables,
            context,
            record,
            depth,
            levels: rule.levels() as i64,
            pos,
            slots,
            result,
            leave,
            too_long,
        };
        // A rule is refused for the depth it could reach, as in the reference engine.
        let deepest = emit.b.ins().iadd_imm_s(depth, rule.depth() as i64);
        let shallow =
            emit.b
                .ins()
                .icmp_imm_s(IntCC::SignedLessThanOrEqual, deepest, MAX_DEPTH as i64);
        let too_deep = emit.b.create_block();
        emit.guard(shallow, too_deep);
        emit.step();
        emit.input = emit.b.ins().load(I64, field(), context, INPUT);
        emit.table_base = emit.word(record::TABLES);
        let fail = emit.b.create_block();
        emit.op(&rule.body, limit, fail, 1);
        // What the rule gives back is left in the context for its caller. A
        // checked rule gives `MAX_SLOTS` numbers at most.
        for (index, give) in rule.gives.iter().enumerate() {
            let value = emit.num(give, limit);
            let place = GIVEN + 8 * index as i32;
            emit.b.ins().store(field(), value, context, place);
        }
        let end = emit.b.use_var(pos);
        emit.b.ins().return_(&[end]);
        emit.leave_with(fail, FAIL);
        emit.leave_with(too_deep, TOO_DEEP);
        emit.leave_with(too_long, TOO_LONG);
        emit.b.switch_to_block(leave);
        let code = emit.b.use_var(result);
        emit.b.ins().return_(&[code]);
        emit.b.seal_all_blocks();
        emit.b.finalize(config);
    }

    /// A word of the record.
    fn word(&mut self, index: usize) -> Value {
        // In range: a unit calls and records `record::MOST` things at most.
        let offset = 8 * index as i32;
        self.b.ins().load(I64, linked(), self.record, offset)
    }

    /// The signature of a rule that takes `params` parameters, declared once.
    fn signature(&mut self, params: usize) -> SigRef {
        if let Some((_, known)) = self.signatures.iter().find(|(count, _)| *count == params) {
            return *known;
        }
        let declared = self.b.import_signature(signature(self.conv, params));
        self.signatures.push((params, declared));
        declared
    }

    /// Fills `block` so that it leaves the function with `code`.
    fn leave_with(&mut self, block: Block, code: i64) {
        self.b.switch_to_block(block);
        let code = self.b.ins().iconst(I64, code);
        self.b.ins().return_(&[code]);
    }

    /// Goes on when `holds` is not zero, to `otherwise` when it is.
    fn guard(&mut self, holds: Value, otherwise: Block) {
        let next = self.b.create_block();
        self.b.ins().brif(holds, next, &[], otherwise, &[]);
        self.b.switch_to_block(next);
    }

    /// Takes one step.
    fn step(&mut self) {
        let left = self.b.ins().load(I64, field(), self.context, STEPS);
        self.guard(left, self.too_long);
        let left = self.b.ins().iadd_imm_s(left, -1);
        self.b.ins().store(field(), left, self.context, STEPS);
    }

    /// Takes the steps of a run of `ran` bytes, all at once.
    fn steps(&mut self, ran: Value) {
        let count = self.b.ins().udiv_imm_u(ran, RUN_STEP as i64);
        let left = self.b.ins().load(I64, field(), self.context, STEPS);
        let enough = self
            .b
            .ins()
            .icmp(IntCC::UnsignedGreaterThanOrEqual, left, count);
        self.guard(enough, self.too_long);
        let left = self.b.ins().isub(left, count);
        self.b.ins().store(field(), left, self.context, STEPS);
    }

    fn pos(&mut self) -> Value {
        self.b.use_var(self.pos)
    }

    fn advance(&mut self, by: Value) {
        let pos = self.pos();
        let next = self.b.ins().iadd(pos, by);
        self.b.def_var(self.pos, next);
    }

    fn left(&mut self, limit: Value) -> Value {
        let pos = self.pos();
        self.b.ins().isub(limit, pos)
    }

    /// Fails unless at least `count` bytes are left in the view.
    fn need(&mut self, count: usize, limit: Value, fail: Block) {
        let left = self.left(limit);
        let enough = self
            .b
            .ins()
            .icmp_imm_u(IntCC::UnsignedGreaterThanOrEqual, left, count as i64);
        self.guard(enough, fail);
    }

    /// The address of the byte at the position.
    fn here(&mut self) -> Value {
        let pos = self.pos();
        self.b.ins().iadd(self.input, pos)
    }

    fn span_len(&mut self) -> Value {
        self.b.ins().load(I64, field(), self.context, SPAN_LEN)
    }

    /// Goes on where there is room for as many spans as the rule has fields,
    /// after `count` of them, and says where they are. The host makes it
    /// where there was not: [`Grow`].
    fn make_room(&mut self, count: Value) -> Value {
        let cap = self.b.ins().load(I64, field(), self.context, SPAN_CAP);
        let left = self.b.ins().isub(cap, count);
        let enough =
            (self.b.ins()).icmp_imm_u(IntCC::UnsignedGreaterThanOrEqual, left, self.recorded);
        let (short, write) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(enough, write, &[], short, &[]);
        self.b.switch_to_block(short);
        self.b.set_cold_block(short);
        let mut signature = Signature::new(self.conv);
        signature.params.extend([AbiParam::new(I64); 2]);
        signature.returns.push(AbiParam::new(I64));
        let signature = self.b.import_signature(signature);
        let host = self.b.ins().load(I64, field(), self.context, GROW);
        let more = self.b.ins().iconst(I64, self.recorded);
        let call = (self.b.ins()).call_indirect(signature, host, &[self.context, more]);
        let grown = self.b.inst_results(call)[0];
        self.b.def_var(self.result, grown);
        self.b.ins().brif(grown, self.leave, &[], write, &[]);
        self.b.switch_to_block(write);
        self.b.ins().load(I64, field(), self.context, SPANS)
    }

    /// Records a field at this address, which ends there as far as is known.
    /// Gives where the spans are, how far from there this one is, and how
    /// many there are with it.
    fn record(&mut self, index: u32, at: Value, inside: u32) -> (Value, Value, Value) {
        let count = self.span_len();
        let spans = match self.room {
            Some(spans) => spans,
            None => self.make_room(count),
        };
        self.room = Some(spans);
        let offset = self.b.ins().imul_imm_s(count, SPAN_SIZE);
        let span = self.b.ins().iadd(spans, offset);
        self.b.ins().store(field(), at, span, SPAN_START);
        self.b.ins().store(field(), at, span, SPAN_END);
        // Which field this is in the plan is in the record.
        let index = self.word(record::field(self.calls.len(), self.fields[&index]));
        let index = self.b.ins().ireduce(types::I32, index);
        self.b.ins().store(field(), index, span, SPAN_FIELD);
        let inside = self.b.ins().iconst(types::I32, i64::from(inside));
        self.b.ins().store(field(), inside, span, SPAN_INSIDE);
        let more = self.b.ins().iadd_imm_s(count, 1);
        self.b.ins().store(field(), more, self.context, SPAN_LEN);
        (spans, offset, more)
    }

    /// What a catcher keeps to put things back: the position and, when the
    /// body can add spans, how many there were.
    fn mark(&mut self, body: &Op) -> (Value, Option<Value>) {
        let pos = self.pos();
        (pos, records(body).then(|| self.span_len()))
    }

    fn restore(&mut self, (pos, spans): (Value, Option<Value>)) {
        self.b.def_var(self.pos, pos);
        if let Some(count) = spans {
            self.b.ins().store(field(), count, self.context, SPAN_LEN);
        }
    }

    /// Emits `op`. Control continues after it when it matches and reaches
    /// `fail` when it does not. `level` is how deep `op` stands in its rule.
    ///
    /// It may run more than once, or after others than those written before
    /// it, so nothing is known of the room there is for spans where it starts.
    fn op(&mut self, op: &Op, limit: Value, fail: Block, level: i64) {
        self.room = None;
        self.then(op, limit, fail, level);
    }

    /// Emits `op` where it runs once, right after what was emitted before
    /// it. What is known of the room for spans holds in it, and what it says
    /// of that holds after it.
    ///
    /// Room is made for as many spans as the rule has fields. Until it is
    /// forgotten each of them is recorded once at most, so there is room for
    /// each: what runs more than once is emitted by [`Emit::op`], and so is
    /// what calls a rule.
    fn then(&mut self, op: &Op, limit: Value, fail: Block, level: i64) {
        let room = self.room;
        self.emit(op, limit, fail, level);
        // The others may be gone through without their body, or their body
        // more than once: what it found of the room does not hold after it.
        let once = matches!(
            op,
            Op::Seq(_)
                | Op::Field { .. }
                | Op::Worth { .. }
                | Op::Sub { .. }
                | Op::Ahead(_)
                | Op::Also(_)
                | Op::At { .. }
                | Op::Open { .. }
                | Op::Decode { .. }
        );
        if !once {
            self.room = room.filter(|_| !records(op));
        }
    }

    fn emit(&mut self, op: &Op, limit: Value, fail: Block, level: i64) {
        let inside = level + 1;
        match op {
            Op::Seq(items) => items
                .iter()
                .for_each(|item| self.then(item, limit, fail, inside)),
            Op::Choice(alternatives) => {
                let done = self.b.create_block();
                for alternative in alternatives {
                    let mark = self.mark(alternative);
                    let next = self.b.create_block();
                    self.op(alternative, limit, next, inside);
                    self.b.ins().jump(done, &[]);
                    self.b.switch_to_block(next);
                    self.restore(mark);
                }
                self.b.ins().jump(fail, &[]);
                self.b.switch_to_block(done);
            }
            Op::Tried { ways, past } => self.tried(ways, past, limit, fail, inside),
            Op::Open {
                rule,
                numbers,
                body,
            } => {
                let zero = self.same(decoding::OPEN, (*rule, numbers), limit);
                self.settle(zero, fail);
                let (undo, done) = (self.b.create_block(), self.b.create_block());
                // It is no level of depth.
                self.then(body, limit, undo, level);
                self.close();
                self.b.ins().jump(done, &[]);
                self.b.switch_to_block(undo);
                self.close();
                self.b.ins().jump(fail, &[]);
                self.b.switch_to_block(done);
            }
            Op::Again {
                rule,
                numbers,
                into,
            } => {
                let found = self.same(decoding::AGAIN, (*rule, numbers), limit);
                self.settle(found, fail);
                self.b.def_var(self.slots[*into], found);
            }
            Op::Many { min, body } => {
                let rounds = self.b.declare_var(I64);
                let zero = self.b.ins().iconst(I64, 0);
                self.b.def_var(rounds, zero);
                let (head, again, stop) = (
                    self.b.create_block(),
                    self.b.create_block(),
                    self.b.create_block(),
                );
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                self.step();
                let mark = self.mark(body);
                self.op(body, limit, stop, inside);
                let pos = self.pos();
                let moved = self.b.ins().icmp(IntCC::UnsignedGreaterThan, pos, mark.0);
                self.b.ins().brif(moved, again, &[], stop, &[]);
                self.b.switch_to_block(again);
                if *min > 0 {
                    let count = self.b.use_var(rounds);
                    let count = self.b.ins().iadd_imm_s(count, 1);
                    self.b.def_var(rounds, count);
                }
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(stop);
                self.restore(mark);
                if *min > 0 {
                    let count = self.b.use_var(rounds);
                    let enough = self.b.ins().icmp_imm_u(
                        IntCC::UnsignedGreaterThanOrEqual,
                        count,
                        i64::from(*min),
                    );
                    self.guard(enough, fail);
                }
            }
            Op::Times { count, body } => {
                let rounds = self.rounds(count, limit, fail);
                let done = self.b.declare_var(I64);
                let zero = self.b.ins().iconst(I64, 0);
                self.b.def_var(done, zero);
                let (head, round, after) = (
                    self.b.create_block(),
                    self.b.create_block(),
                    self.b.create_block(),
                );
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                let so_far = self.b.use_var(done);
                let more = self.b.ins().icmp(IntCC::UnsignedLessThan, so_far, rounds);
                self.b.ins().brif(more, round, &[], after, &[]);
                self.b.switch_to_block(round);
                self.step();
                self.op(body, limit, fail, inside);
                let next = self.b.ins().iadd_imm_s(so_far, 1);
                self.b.def_var(done, next);
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(after);
            }
            Op::While { more, body } => {
                let (head, round, after) = (
                    self.b.create_block(),
                    self.b.create_block(),
                    self.b.create_block(),
                );
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                let more = self.num(more, limit);
                self.b.ins().brif(more, round, &[], after, &[]);
                self.b.switch_to_block(round);
                self.step();
                self.op(body, limit, fail, inside);
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(after);
            }
            Op::Lit(literal) => self.lit(literal, limit, fail),
            Op::Byte(set) => {
                self.need(1, limit, fail);
                let here = self.here();
                let byte = self.b.ins().load(types::I8, bytes(), here, 0);
                let member = self.member(*set, byte);
                self.guard(member, fail);
                let one = self.b.ins().iconst(I64, 1);
                self.advance(one);
            }
            Op::Run { set, min } => {
                let start = self.pos();
                self.run(*set, limit);
                if *min > 0 {
                    let pos = self.pos();
                    let run = self.b.ins().isub(pos, start);
                    let enough = self.b.ins().icmp_imm_u(
                        IntCC::UnsignedGreaterThanOrEqual,
                        run,
                        i64::from(*min),
                    );
                    self.guard(enough, fail);
                }
            }
            Op::Prim { prim, into } => {
                self.need(prim.size(), limit, fail);
                if let Some(slot) = into {
                    let word = self.read(*prim);
                    self.b.def_var(self.slots[*slot], word);
                }
                let size = self.b.ins().iconst(I64, prim.size() as i64);
                self.advance(size);
            }
            Op::Skip(len) => {
                let len = self.length(len, limit, fail);
                self.advance(len);
            }
            Op::Sub { len, body } => {
                let len = self.length(len, limit, fail);
                let pos = self.pos();
                let end = self.b.ins().iadd(pos, len);
                self.then(body, end, fail, inside);
                let pos = self.pos();
                let used_up = self.b.ins().icmp(IntCC::Equal, pos, end);
                self.guard(used_up, fail);
            }
            Op::Switch { on, cases, default } => {
                let value = self.num(on, limit);
                let done = self.b.create_block();
                for case in cases {
                    // lo <= value <= hi, as one unsigned comparison.
                    let offset = self.b.ins().iadd_imm_s(value, case.lo.wrapping_neg());
                    let width = case.hi.wrapping_sub(case.lo);
                    let width = self.b.ins().iconst(I64, width);
                    let taken = self
                        .b
                        .ins()
                        .icmp(IntCC::UnsignedLessThanOrEqual, offset, width);
                    let (hit, miss) = (self.b.create_block(), self.b.create_block());
                    self.b.ins().brif(taken, hit, &[], miss, &[]);
                    self.b.switch_to_block(hit);
                    self.op(&case.body, limit, fail, inside);
                    self.b.ins().jump(done, &[]);
                    self.b.switch_to_block(miss);
                }
                match default {
                    Some(body) => {
                        self.op(body, limit, fail, inside);
                        self.b.ins().jump(done, &[]);
                    }
                    None => {
                        self.b.ins().jump(fail, &[]);
                    }
                }
                self.b.switch_to_block(done);
            }
            Op::Ahead(body) => {
                let mark = self.mark(body);
                self.then(body, limit, fail, inside);
                self.restore(mark);
            }
            Op::Not(body) => {
                let mark = self.mark(body);
                let absent = self.b.create_block();
                self.op(body, limit, absent, inside);
                self.b.ins().jump(fail, &[]);
                self.b.switch_to_block(absent);
                self.restore(mark);
            }
            Op::Also(body) => {
                let pos = self.pos();
                self.then(body, limit, fail, inside);
                self.b.def_var(self.pos, pos);
            }
            Op::At { pos, end, body } => {
                let here = self.pos();
                let (from, end) = (self.num(pos, limit), self.num(end, limit));
                // Past the end there is nothing left, as there is at the end.
                let from = self.b.ins().smin(from, end);
                match self.crosses {
                    true => self.across([from, end], body, fail, inside),
                    false => {
                        self.within([from, end], fail);
                        self.b.def_var(self.pos, from);
                        self.then(body, end, fail, inside);
                    }
                }
                self.b.def_var(self.pos, here);
            }
            Op::Call { rule, args, into } => {
                // Which rule is called, and what it is handed, is in the record.
                let code = record::code(self.calls[rule]);
                let (code, theirs) = (self.word(code), self.word(code + 1));
                let pos = self.pos();
                let depth = self.b.ins().iadd_imm_s(self.depth, self.levels + level);
                let mut values = vec![self.context, theirs, pos, limit, depth];
                values.extend(args.iter().map(|arg| self.num(arg, limit)));
                let signature = self.signature(args.len());
                let call = self.b.ins().call_indirect(signature, code, &values);
                let end = self.b.inst_results(call)[0];
                self.settle(end, fail);
                self.b.def_var(self.pos, end);
                // What the rule gave back, before anything else is called.
                for (index, slot) in into.iter().enumerate() {
                    if let Some(slot) = slot {
                        let place = GIVEN + 8 * index as i32;
                        let given = self.b.ins().load(I64, field(), self.context, place);
                        self.b.def_var(self.slots[*slot], given);
                    }
                }
            }
            Op::Decode { decoder, body } => {
                let zero = self.b.ins().iconst(I64, 0);
                let (kind, a, b) = match decoder {
                    Decoder::Xor(key) => (decoding::XOR, self.num(key, limit), zero),
                    Decoder::XorBytes(key) => {
                        let (address, len) = self.constant(key);
                        (decoding::KEY, address, len)
                    }
                    Decoder::XorAt { pos, len } => {
                        (decoding::KEY_AT, self.num(pos, limit), self.num(len, limit))
                    }
                    Decoder::Rotate(by) => (decoding::ROTATE, self.num(by, limit), zero),
                    Decoder::Codec(codec) => {
                        let number = self.b.ins().iconst(I64, i64::from(*codec as u8));
                        (decoding::CODEC, number, zero)
                    }
                    Decoder::Layer(number) => (decoding::LAYER, self.num(number, limit), zero),
                    Decoder::Function { name, args } => {
                        let written = crate::function::written(name, args);
                        let (address, len) = self.function(&written, args, body, inside, limit);
                        (decoding::FUNCTION, address, len)
                    }
                    Decoder::Type { name, args, asked } => {
                        let written = crate::function::written_type(name, args, asked);
                        let (address, len) = self.function(&written, args, body, inside, limit);
                        (decoding::TYPE, address, len)
                    }
                };
                // The stream being read, to come back to.
                let base = self.b.ins().load(I64, field(), self.context, BASE);
                let len = self.b.ins().load(I64, field(), self.context, INPUT_LEN);
                let outer = (self.input, base, len);
                let start = self.host(limit, kind, [a, b]);
                self.settle(start, fail);
                // What follows is read past the view, or past what a type
                // read, which the host says.
                let after = match decoder {
                    Decoder::Type { .. } => self.b.ins().load(I64, field(), self.context, GIVEN),
                    _ => limit,
                };
                // The host has put the new stream in the context: the body
                // reads it, from its start to its end.
                self.input = self.b.ins().load(I64, field(), self.context, INPUT);
                let len = self.b.ins().load(I64, field(), self.context, INPUT_LEN);
                let end = self.b.ins().iadd(start, len);
                self.b.def_var(self.pos, start);
                let (undo, done) = (self.b.create_block(), self.b.create_block());
                self.then(body, end, undo, inside);
                let pos = self.pos();
                let used_up = self.b.ins().icmp(IntCC::Equal, pos, end);
                self.guard(used_up, undo);
                self.back_to(outer);
                self.b.ins().jump(done, &[]);
                // The stream that was being read is read again whether the
                // body matched or not.
                self.b.switch_to_block(undo);
                self.back_to(outer);
                self.b.ins().jump(fail, &[]);
                self.b.switch_to_block(done);
                self.input = outer.0;
                self.b.def_var(self.pos, after);
            }
            Op::Field { field: index, body } => {
                let pos = self.pos();
                // The host may look at the span before the field ends.
                let (spans, offset, more) = self.record(*index, pos, Span::OPEN);
                let span = self.b.ins().iadd(spans, offset);
                self.then(body, limit, fail, inside);
                // Making room for what it holds may have moved them all.
                let span = match self.room {
                    Some(same) if same == spans => span,
                    _ => {
                        let spans = self.b.ins().load(I64, field(), self.context, SPANS);
                        self.b.ins().iadd(spans, offset)
                    }
                };
                let pos = self.pos();
                self.b.ins().store(field(), pos, span, SPAN_END);
                // Every span recorded since is inside this one. There are
                // never more than `span_cap` of them, which fits 32 bits.
                let now = self.span_len();
                let held = self.b.ins().isub(now, more);
                let held = self.b.ins().ireduce(types::I32, held);
                self.b.ins().store(field(), held, span, SPAN_INSIDE);
            }
            Op::Worth { field, value } => {
                let value = self.num(value, limit);
                self.record(*field, value, 0);
            }
            Op::Let { slot, value } => {
                let long = value.operations(LONG) == LONG;
                let value = self.num(value, limit);
                if long {
                    self.now(value);
                }
                self.b.def_var(self.slots[*slot], value);
            }
            Op::Make { make, pos, len } => {
                let (address, size) = self.making(make, limit);
                let mut signature = Signature::new(self.conv);
                signature.params.extend([AbiParam::new(I64); 3]);
                signature.returns.push(AbiParam::new(I64));
                let signature = self.b.import_signature(signature);
                let host = (self.b.ins()).load(I64, field(), self.context, MAKE);
                let values = [self.context, address, size];
                let call = self.b.ins().call_indirect(signature, host, &values);
                let start = self.b.inst_results(call)[0];
                self.settle(start, fail);
                let made = (self.b.ins()).load(I64, field(), self.context, GIVEN);
                self.b.def_var(self.slots[*pos], start);
                self.b.def_var(self.slots[*len], made);
            }
            Op::Check(value) => {
                let value = self.num(value, limit);
                self.guard(value, fail);
            }
            Op::End => {
                let pos = self.pos();
                let at_end = self.b.ins().icmp(IntCC::Equal, pos, limit);
                self.guard(at_end, fail);
            }
        }
    }

    /// Tells the host what is being read, or asks it whether it is. A rule is
    /// said by its record, which no other rule of the program has.
    fn same(&mut self, kind: i64, (rule, numbers): (usize, &[Num]), limit: Value) -> Value {
        // A checked plan has `MAX_SLOTS` of them at most.
        self.leave_numbers(numbers.iter(), limit);
        let record = self.word(record::code(self.calls[&rule]) + 1);
        let count = self.b.ins().iconst(I64, numbers.len() as i64);
        self.host(limit, kind, [record, count])
    }

    /// What was last said to be read is over.
    fn close(&mut self) {
        let opened = self.b.ins().load(I64, field(), self.context, OPENED);
        let around = self.b.ins().iadd_imm_s(opened, -1);
        self.b.ins().store(field(), around, self.context, OPENED);
    }

    /// `Op::Tried`: a choice, whose ways do not leave the function when they
    /// pass a bound. They come here instead, whatever called them had begun:
    /// the position, the spans, what is being read and the stream it is in
    /// are put back, and the operation for that bound is run.
    fn tried(&mut self, ways: &[Op], past: &[Op; 4], limit: Value, fail: Block, level: i64) {
        let (pos, spans) = (self.pos(), self.span_len());
        let base = self.b.ins().load(I64, field(), self.context, BASE);
        let len = self.b.ins().load(I64, field(), self.context, INPUT_LEN);
        let outer = (self.input, base, len);
        let opened = self.b.ins().load(I64, field(), self.context, OPENED);
        // Inside another one, or in a run inside another, the steps are
        // those it was turned to already.
        let trying = self.b.ins().load(I64, field(), self.context, TRYING);
        self.unless(trying, |emit| emit.turn(1));
        let (done, failed) = (self.b.create_block(), self.b.create_block());
        let (stopped, too_long) = (self.b.create_block(), self.b.create_block());
        let leave = std::mem::replace(&mut self.leave, stopped);
        let out_of_steps = std::mem::replace(&mut self.too_long, too_long);
        for way in ways {
            let next = self.b.create_block();
            self.op(way, limit, next, level);
            self.b.ins().jump(done, &[]);
            self.b.switch_to_block(next);
            self.restore((pos, Some(spans)));
        }
        self.b.ins().jump(failed, &[]);
        (self.leave, self.too_long) = (leave, out_of_steps);
        self.b.switch_to_block(too_long);
        let code = self.b.ins().iconst(I64, TOO_LONG);
        self.b.def_var(self.result, code);
        self.b.ins().jump(stopped, &[]);
        self.b.switch_to_block(stopped);
        let code = self.b.use_var(self.result);
        self.restore((pos, Some(spans)));
        self.back_to(outer);
        self.b.ins().store(field(), opened, self.context, OPENED);
        for (bound, op) in Bound::ALL.into_iter().zip(past) {
            let (this, next) = (self.b.create_block(), self.b.create_block());
            let passed = self.b.ins().icmp_imm_s(IntCC::Equal, code, passed(bound));
            self.b.ins().brif(passed, this, &[], next, &[]);
            self.b.switch_to_block(this);
            if bound == Bound::Steps {
                // More may have been asked for at once than there were.
                let none = self.b.ins().iconst(I64, 0);
                self.b.ins().store(field(), none, self.context, STEPS);
            }
            self.op(op, limit, failed, level);
            self.b.ins().jump(done, &[]);
            self.b.switch_to_block(next);
        }
        // Whatever else ends the run.
        self.b.ins().jump(self.leave, &[]);
        self.b.switch_to_block(failed);
        self.unless(trying, |emit| emit.turn(0));
        self.b.ins().jump(fail, &[]);
        self.b.switch_to_block(done);
        self.unless(trying, |emit| emit.turn(0));
    }

    /// Turns to the steps of what is tried, or back to the others: the host
    /// reads the same word to know where what it decodes counts.
    fn turn(&mut self, trying: i64) {
        let here = self.b.ins().load(I64, field(), self.context, STEPS);
        let there = self.b.ins().load(I64, field(), self.context, APART);
        self.b.ins().store(field(), there, self.context, STEPS);
        self.b.ins().store(field(), here, self.context, APART);
        let trying = self.b.ins().iconst(I64, trying);
        self.b.ins().store(field(), trying, self.context, TRYING);
    }

    /// Emits what is done when `holds` is zero, then goes on.
    fn unless(&mut self, holds: Value, what: impl FnOnce(&mut Self)) {
        let (then, after) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(holds, after, &[], then, &[]);
        self.b.switch_to_block(then);
        what(self);
        self.b.ins().jump(after, &[]);
        self.b.switch_to_block(after);
    }

    /// Goes on when two addresses are of the stream being read and in
    /// order, to `otherwise` when they are not:
    /// start <= from <= end <= start + length. They are counted from the
    /// start of the stream: a number below it is a large one when it is read
    /// as unsigned. What reads from the first to the second then reads that
    /// stream.
    fn within(&mut self, [from, end]: [Value; 2], otherwise: Block) {
        let base = self.b.ins().load(I64, field(), self.context, BASE);
        let (from_start, end_start) = (self.b.ins().isub(from, base), self.b.ins().isub(end, base));
        let ordered = self
            .b
            .ins()
            .icmp(IntCC::UnsignedLessThanOrEqual, from_start, end_start);
        self.guard(ordered, otherwise);
        let len = self.b.ins().load(I64, field(), self.context, INPUT_LEN);
        let within = self
            .b
            .ins()
            .icmp(IntCC::UnsignedLessThanOrEqual, end_start, len);
        self.guard(within, otherwise);
    }

    /// The body of an `Op::At` in a plan that has streams, between two
    /// addresses that may be of another stream than the one being read:
    /// when they are not of this one, the host is asked for the stream that
    /// they are of, and puts it in the context. The body is there once, and
    /// reads the stream that is. The one that was being read is read again
    /// after it, whether it matched or not.
    fn across(&mut self, [from, end]: [Value; 2], body: &Op, fail: Block, level: i64) {
        let base = self.b.ins().load(I64, field(), self.context, BASE);
        let len = self.b.ins().load(I64, field(), self.context, INPUT_LEN);
        let outer = (self.input, base, len);
        let (away, read) = (self.b.create_block(), self.b.create_block());
        let input = self.b.declare_var(I64);
        self.b.def_var(input, self.input);
        self.b.def_var(self.pos, from);
        self.within([from, end], away);
        self.b.ins().jump(read, &[]);
        self.b.switch_to_block(away);
        let zero = self.b.ins().iconst(I64, 0);
        let found = self.host(end, decoding::VIEW, [zero, zero]);
        self.settle(found, fail);
        let there = self.b.ins().load(I64, field(), self.context, INPUT);
        self.b.def_var(input, there);
        self.b.ins().jump(read, &[]);
        self.b.switch_to_block(read);
        self.input = self.b.use_var(input);
        let (undo, done) = (self.b.create_block(), self.b.create_block());
        self.then(body, end, undo, level);
        self.back_to(outer);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(undo);
        self.back_to(outer);
        self.b.ins().jump(fail, &[]);
        self.b.switch_to_block(done);
        self.input = outer.0;
    }

    /// Calls the host, over the bytes from the position to `limit`: what it
    /// is asked is one of [`decoding`], which says what the two other
    /// numbers are.
    fn host(&mut self, limit: Value, kind: i64, [a, b]: [Value; 2]) -> Value {
        let host = self.b.ins().load(I64, field(), self.context, DECODE);
        let pos = self.pos();
        let kind = self.b.ins().iconst(I64, kind);
        // Six numbers and one back: as a rule with one parameter.
        let signature = self.signature(1);
        let values = [self.context, pos, limit, kind, a, b];
        let call = self.b.ins().call_indirect(signature, host, &values);
        self.b.inst_results(call)[0]
    }

    /// Goes on when the result of a call is not negative. A negative one
    /// is a failure, or something that ends the run.
    fn settle(&mut self, result: Value, fail: Block) {
        let matched = self
            .b
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, result, 0);
        let negative = self.b.create_block();
        self.b.def_var(self.result, result);
        let after = self.b.create_block();
        self.b.ins().brif(matched, after, &[], negative, &[]);
        self.b.switch_to_block(negative);
        let failed = self.b.ins().icmp_imm_s(IntCC::Equal, result, FAIL);
        self.b.ins().brif(failed, fail, &[], self.leave, &[]);
        self.b.switch_to_block(after);
    }

    /// The address and the length of bytes that are constant, which are put
    /// among the tables of the unit: the host reads them during the call
    /// that follows, and the code holds no address. In the frame they would
    /// be there once for every call of the rule, and nothing bounds how
    /// many of them a rule has.
    fn constant(&mut self, bytes: &[u8]) -> (Value, Value) {
        let place = self.tables.put(bytes) as i64;
        let address = self.b.ins().iadd_imm_s(self.table_base, place);
        (address, self.b.ins().iconst(I64, bytes.len() as i64))
    }

    /// Leaves the numbers that a function is handed in the context, then how
    /// deep the run is and which field `body` reads first, and gives the
    /// address and the length of what names it and is constant, among the
    /// tables of the unit.
    fn function(
        &mut self,
        written: &[u8],
        args: &[Given],
        body: &Op,
        inside: i64,
        limit: Value,
    ) -> (Value, Value) {
        let count = self.leave_numbers(args.iter().flat_map(Given::nums), limit);
        let depth = self.b.ins().iadd_imm_s(self.depth, self.levels + inside);
        // A checked plan hands `MAX_ARGS` arguments at most, of two numbers
        // each at most.
        let place = GIVEN + 8 * count;
        self.b.ins().store(field(), depth, self.context, place);
        let called_for = match body.first_field() {
            Some(index) => self.word(record::field(self.calls.len(), self.fields[&index])),
            None => (self.b.ins()).iconst(I64, crate::function::NO_FIELD),
        };
        self.b
            .ins()
            .store(field(), called_for, self.context, place + 8);
        self.constant(written)
    }

    /// The same for bytes to make.
    fn making(&mut self, make: &Make, limit: Value) -> (Value, Value) {
        // A checked plan has `MAX_PIECES` pieces and `MAX_CHANGES` changes
        // at most, with two numbers each.
        self.leave_numbers(make.nums(), limit);
        self.constant(&crate::make::written(make))
    }

    /// Leaves these numbers in the context for the host, in their order, and
    /// says how many they are.
    fn leave_numbers<'n>(&mut self, nums: impl Iterator<Item = &'n Num>, limit: Value) -> i32 {
        let mut count = 0;
        for num in nums {
            let value = self.num(num, limit);
            let place = GIVEN + 8 * count;
            self.b.ins().store(field(), value, self.context, place);
            count += 1;
        }
        count
    }

    /// Makes the stream that was read before an operation that went to
    /// another the one being read: where its bytes are, the address of its
    /// first and how many.
    fn back_to(&mut self, (input, base, len): (Value, Value, Value)) {
        self.b.ins().store(field(), input, self.context, INPUT);
        self.b.ins().store(field(), base, self.context, BASE);
        self.b.ins().store(field(), len, self.context, INPUT_LEN);
    }

    /// A number used as a length: it fails when negative or past the view.
    fn length(&mut self, value: &Num, limit: Value, fail: Block) -> Value {
        let value = self.num(value, limit);
        let left = self.left(limit);
        // A negative number is a huge one when read as unsigned.
        let fits = self
            .b
            .ins()
            .icmp(IntCC::UnsignedLessThanOrEqual, value, left);
        self.guard(fits, fail);
        value
    }

    /// The number of rounds of the counted repetition that comes next: it
    /// fails when negative, or past what is left of the view and what the
    /// record allows.
    fn rounds(&mut self, count: &Num, limit: Value, fail: Block) -> Value {
        let count = self.num(count, limit);
        let left = self.left(limit);
        let word = record::rounds(self.calls.len(), self.fields.len(), self.counted);
        self.counted += 1;
        let allowed = self.word(word);
        let most = self.b.ins().umax(left, allowed);
        // A negative number is a huge one when read as unsigned: past
        // `i64::MAX`, so past whatever is allowed.
        let fits = self
            .b
            .ins()
            .icmp(IntCC::UnsignedLessThanOrEqual, count, most);
        self.guard(fits, fail);
        count
    }

    /// Works out a number here. Cranelift does so where one is first used,
    /// in each of the branches that use it when none comes before the others.
    /// What writes it stays where it stands, so the number is there for all
    /// that follows. Nobody reads what is written.
    fn now(&mut self, value: Value) {
        let word = || StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3);
        let aside = *(self.aside).get_or_insert_with(|| self.b.create_sized_stack_slot(word()));
        self.b.ins().stack_store(I64, value, aside, 0);
    }

    fn num(&mut self, value: &Num, limit: Value) -> Value {
        match value {
            Num::Const(value) => self.b.ins().iconst(I64, *value),
            Num::Slot(slot) => self.b.use_var(self.slots[*slot]),
            Num::Pos => self.pos(),
            Num::Left => self.left(limit),
            Num::Found => self.span_len(),
            Num::Peek(ahead) => {
                let peeked = self.b.declare_var(I64);
                let none = self.b.ins().iconst(I64, -1);
                self.b.def_var(peeked, none);
                let left = self.left(limit);
                let ahead = self.b.ins().iconst(I64, i64::from(*ahead));
                let there = self.b.ins().icmp(IntCC::UnsignedGreaterThan, left, ahead);
                let (read, after) = (self.b.create_block(), self.b.create_block());
                self.b.ins().brif(there, read, &[], after, &[]);
                self.b.switch_to_block(read);
                let here = self.here();
                let at = self.b.ins().iadd(here, ahead);
                let byte = self.b.ins().load(types::I8, bytes(), at, 0);
                let byte = self.b.ins().uextend(I64, byte);
                self.b.def_var(peeked, byte);
                self.b.ins().jump(after, &[]);
                self.b.switch_to_block(after);
                self.b.use_var(peeked)
            }
            Num::Bin(op, a, b) => {
                let (a, b) = (self.num(a, limit), self.num(b, limit));
                let compare = |emit: &mut Self, how| {
                    let flag = emit.b.ins().icmp(how, a, b);
                    emit.b.ins().uextend(I64, flag)
                };
                // The same results as `NumOp::apply`: wrapping, shifts by the
                // low six bits, comparisons worth 0 or 1, divisions rounded
                // down and total, floats rounded to the nearest with one
                // writing of what is not a number.
                match op {
                    NumOp::Add => self.b.ins().iadd(a, b),
                    NumOp::Sub => self.b.ins().isub(a, b),
                    NumOp::Mul => self.b.ins().imul(a, b),
                    NumOp::And => self.b.ins().band(a, b),
                    NumOp::Or => self.b.ins().bor(a, b),
                    NumOp::Xor => self.b.ins().bxor(a, b),
                    NumOp::Shl => self.b.ins().ishl(a, b),
                    NumOp::Shr => self.b.ins().sshr(a, b),
                    NumOp::Eq => compare(self, IntCC::Equal),
                    NumOp::Ne => compare(self, IntCC::NotEqual),
                    NumOp::Lt => compare(self, IntCC::SignedLessThan),
                    NumOp::Le => compare(self, IntCC::SignedLessThanOrEqual),
                    NumOp::Div | NumOp::Rem => self.divide(*op, a, b),
                    NumOp::FAdd | NumOp::FSub | NumOp::FMul | NumOp::FDiv => self.float(*op, a, b),
                    NumOp::FRem => self.remainder(a, b),
                    NumOp::FEq => self.compare_floats(FloatCC::Equal, a, b),
                    NumOp::FNe => self.compare_floats(FloatCC::NotEqual, a, b),
                    NumOp::FLt => self.compare_floats(FloatCC::LessThan, a, b),
                    NumOp::FLe => self.compare_floats(FloatCC::LessThanOrEqual, a, b),
                    NumOp::FromInt => {
                        // Nearest, as the machine rounds: never what is
                        // not a number.
                        let float = self.b.ins().fcvt_from_sint(types::F64, a);
                        self.b.ins().bitcast(I64, MemFlagsData::new(), float)
                    }
                    NumOp::FromSingle => {
                        let low = self.b.ins().ireduce(types::I32, a);
                        let single = self.b.ins().bitcast(types::F32, MemFlagsData::new(), low);
                        let float = self.b.ins().fpromote(types::F64, single);
                        self.float_bits(float)
                    }
                    NumOp::ToInt => {
                        // Toward zero, held within 64 bits, 0 for what is
                        // not a number: this instruction never traps.
                        let float = self.as_float(a);
                        self.b.ins().fcvt_to_sint_sat(I64, float)
                    }
                    NumOp::ULt => compare(self, IntCC::UnsignedLessThan),
                    NumOp::ULe => compare(self, IntCC::UnsignedLessThanOrEqual),
                    NumOp::UDiv | NumOp::URem => self.divide_unsigned(*op, a, b),
                    NumOp::UShr => self.b.ins().ushr(a, b),
                    NumOp::UMulHigh => self.b.ins().umulhi(a, b),
                    NumOp::FromUnsigned => {
                        let float = self.b.ins().fcvt_from_uint(types::F64, a);
                        self.b.ins().bitcast(I64, MemFlagsData::new(), float)
                    }
                }
            }
        }
    }

    /// `NumOp::Div` or `NumOp::Rem`. `sdiv` and `srem` trap on a zero
    /// divisor and on the lowest number by -1: both divide by 1 instead,
    /// which already gives what the second is to give.
    fn divide(&mut self, op: NumOp, a: Value, b: Value) -> Value {
        let zero = self.b.ins().icmp_imm_s(IntCC::Equal, b, 0);
        let lowest = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
        let minus = self.b.ins().icmp_imm_s(IntCC::Equal, b, -1);
        let wraps = self.b.ins().band(lowest, minus);
        let trapping = self.b.ins().bor(zero, wraps);
        let one = self.b.ins().iconst(I64, 1);
        let by = self.b.ins().select(trapping, one, b);
        // Both instructions cut toward zero: a remainder that is left and
        // has not the sign of the divisor moves the result down. By 1
        // nothing is left.
        let left = self.b.ins().srem(a, by);
        let some = self.b.ins().icmp_imm_s(IntCC::NotEqual, left, 0);
        let signs = self.b.ins().bxor(left, b);
        let opposed = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, signs, 0);
        let down = self.b.ins().band(some, opposed);
        if op == NumOp::Rem {
            let moved = self.b.ins().iadd(left, b);
            return self.b.ins().select(down, moved, left);
        }
        let quotient = self.b.ins().sdiv(a, by);
        let down = self.b.ins().uextend(I64, down);
        let floored = self.b.ins().isub(quotient, down);
        let none = self.b.ins().iconst(I64, 0);
        self.b.ins().select(zero, none, floored)
    }

    /// `NumOp::UDiv` or `NumOp::URem`. `udiv` and `urem` trap on a zero
    /// divisor: both divide by 1 instead, which leaves the 0 that the
    /// remainder is to be.
    fn divide_unsigned(&mut self, op: NumOp, a: Value, b: Value) -> Value {
        let zero = self.b.ins().icmp_imm_s(IntCC::Equal, b, 0);
        let one = self.b.ins().iconst(I64, 1);
        let by = self.b.ins().select(zero, one, b);
        if op == NumOp::URem {
            return self.b.ins().urem(a, by);
        }
        let quotient = self.b.ins().udiv(a, by);
        let none = self.b.ins().iconst(I64, 0);
        self.b.ins().select(zero, none, quotient)
    }

    /// The float whose bits a number is.
    fn as_float(&mut self, bits: Value) -> Value {
        self.b.ins().bitcast(types::F64, MemFlagsData::new(), bits)
    }

    /// The number that holds a float an operation gave: its bits, or those
    /// of `NAN` for what is not a number, as `NumOp::apply` writes it. The
    /// machine has a writing of its own, and so has what works constants
    /// out when the code is compiled: neither is kept.
    fn float_bits(&mut self, float: Value) -> Value {
        let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), float);
        // Only what is not a number differs from itself.
        let none = self.b.ins().fcmp(FloatCC::Unordered, float, float);
        let one = self.b.ins().iconst(I64, NAN);
        self.b.ins().select(none, one, bits)
    }

    /// `NumOp::FAdd`, `FSub`, `FMul` or `FDiv`: the instruction of the
    /// machine, which rounds as `NumOp::apply` does and never traps.
    fn float(&mut self, op: NumOp, a: Value, b: Value) -> Value {
        let (a, b) = (self.as_float(a), self.as_float(b));
        let result = match op {
            NumOp::FAdd => self.b.ins().fadd(a, b),
            NumOp::FSub => self.b.ins().fsub(a, b),
            NumOp::FMul => self.b.ins().fmul(a, b),
            _ => self.b.ins().fdiv(a, b),
        };
        self.float_bits(result)
    }

    /// `NumOp::FRem`, which the host works out as `NumOp::apply` does.
    fn remainder(&mut self, a: Value, b: Value) -> Value {
        let mut signature = Signature::new(self.conv);
        signature.params.extend([AbiParam::new(I64); 2]);
        signature.returns.push(AbiParam::new(I64));
        let signature = self.b.import_signature(signature);
        let host = (self.b.ins()).load(I64, field(), self.context, REMAINDER);
        let call = self.b.ins().call_indirect(signature, host, &[a, b]);
        self.b.inst_results(call)[0]
    }

    /// A comparison of floats, worth 0 or 1. What is not a number is
    /// unordered: equal to nothing, below nothing, and not equal to all.
    fn compare_floats(&mut self, how: FloatCC, a: Value, b: Value) -> Value {
        let (a, b) = (self.as_float(a), self.as_float(b));
        let flag = self.b.ins().fcmp(how, a, b);
        self.b.ins().uextend(I64, flag)
    }

    /// The word of a primitive at the position, which is known to hold it.
    fn read(&mut self, prim: Prim) -> Value {
        let here = self.here();
        let narrow = types::Type::int_with_byte_size(prim.size() as u16)
            .expect("a primitive of 1, 2, 4 or 8 bytes");
        let raw = self.b.ins().load(narrow, bytes(), here, 0);
        let ordered = match prim.order() {
            Some(Order::Big) => self.b.ins().bswap(raw),
            _ => raw,
        };
        match (prim.size(), prim.kind()) {
            (8, _) => ordered,
            (_, Kind::Signed) => self.b.ins().sextend(I64, ordered),
            (_, Kind::Unsigned | Kind::Float) => self.b.ins().uextend(I64, ordered),
        }
    }

    /// Matches a literal: the widest loads that cover it, each compared with
    /// a constant.
    fn lit(&mut self, literal: &[u8], limit: Value, fail: Block) {
        if literal.is_empty() {
            return;
        }
        self.need(literal.len(), limit, fail);
        let here = self.here();
        let mut offset = 0;
        while offset < literal.len() {
            let left = literal.len() - offset;
            // The last load of a long literal overlaps the one before.
            let (at, width) = match left {
                8.. => (offset, 8),
                _ if literal.len() >= 8 => (literal.len() - 8, 8),
                4.. => (offset, 4),
                2..4 => (offset, 2),
                _ => (offset, 1),
            };
            let mut wanted = [0u8; 8];
            wanted[..width].copy_from_slice(&literal[at..at + width]);
            let narrow = types::Type::int_with_byte_size(width as u16)
                .expect("a load of 1, 2, 4 or 8 bytes");
            let loaded = self.b.ins().load(narrow, bytes(), here, at as i32);
            let same = self
                .b
                .ins()
                .icmp_imm_u(IntCC::Equal, loaded, i64::from_le_bytes(wanted));
            self.guard(same, fail);
            offset = at + width;
        }
        let len = self.b.ins().iconst(I64, literal.len() as i64);
        self.advance(len);
    }

    /// Moves the position past the bytes of `set` that follow it in the view,
    /// and takes a step for each [`RUN_STEP`] of them.
    ///
    /// The first byte is looked at by itself: most runs are empty, optional
    /// white space above all, and an empty run is over there. Measured with
    /// the bench `compare`, more bytes read one at a time before sixteen are
    /// read at once is slower on JSON, YAML, lines of ASCII and the scan of
    /// a JPEG alike. A run that is not empty is read from its first byte,
    /// sixteen bytes at a time while the view has as many, and what is left
    /// one byte at a time again.
    fn run(&mut self, set: ByteSet, limit: Value) {
        if set.is_empty() {
            return;
        }
        let start = self.pos();
        if set.inverted().is_empty() {
            // Every byte is in the set: the run is what is left of the view.
            self.b.def_var(self.pos, limit);
            let ran = self.b.ins().isub(limit, start);
            self.steps(ran);
            return;
        }
        let after = self.b.create_block();
        match few_ranges(set) {
            Some((ranges, inside)) => {
                self.in_run(set, limit, after);
                self.blocks_of_run(&ranges, inside, limit, after);
                // Fewer than sixteen bytes are left: no step.
                let head = self.b.create_block();
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                self.in_run(set, limit, after);
                let one = self.b.ins().iconst(I64, 1);
                self.advance(one);
                self.b.ins().jump(head, &[]);
            }
            None => {
                let (head, step) = (self.b.create_block(), self.b.create_block());
                self.b.ins().jump(head, &[]);
                self.b.switch_to_block(head);
                self.in_run(set, limit, after);
                let one = self.b.ins().iconst(I64, 1);
                self.advance(one);
                let pos = self.pos();
                let ran = self.b.ins().isub(pos, start);
                let short = self.b.ins().band_imm_u(ran, RUN_STEP as i64 - 1);
                self.b.ins().brif(short, head, &[], step, &[]);
                self.b.switch_to_block(step);
                self.step();
                self.b.ins().jump(head, &[]);
            }
        }
        self.b.switch_to_block(after);
    }

    /// Goes to `over` unless there is a byte of `set` at the position.
    fn in_run(&mut self, set: ByteSet, limit: Value, over: Block) {
        let pos = self.pos();
        let more = self.b.ins().icmp(IntCC::UnsignedLessThan, pos, limit);
        self.guard(more, over);
        let here = self.here();
        let byte = self.b.ins().load(types::I8, bytes(), here, 0);
        let member = self.member(set, byte);
        self.guard(member, over);
    }

    /// Moves past the bytes of a run sixteen at a time, a step each time,
    /// while the view has as many. Goes to `over` when the run ends in one
    /// of these blocks, on when fewer than sixteen bytes are left. The set
    /// is `ranges`, or what is outside them when `inside` does not hold.
    fn blocks_of_run(&mut self, ranges: &[(u8, u8)], inside: bool, limit: Value, over: Block) {
        let (rest, block, whole, part, last) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        self.b.ins().jump(rest, &[]);
        self.b.switch_to_block(rest);
        let left = self.left(limit);
        let enough = self
            .b
            .ins()
            .icmp_imm_u(IntCC::UnsignedGreaterThanOrEqual, left, WIDE);
        self.b.ins().brif(enough, block, &[], last, &[]);
        // One comparison per range says which of sixteen bytes are in it.
        self.b.switch_to_block(block);
        let here = self.here();
        let bytes = self.b.ins().load(types::I8X16, bytes(), here, 0);
        let found = self.in_ranges(ranges, bytes);
        let found = self.b.ins().vhigh_bits(types::I32, found);
        let all = if inside { (1 << WIDE) - 1 } else { 0 };
        let through = self.b.ins().icmp_imm_u(IntCC::Equal, found, all);
        self.b.ins().brif(through, whole, &[], part, &[]);
        // The whole block is in the run. The next position does not wait
        // for the comparison: it is sixteen further.
        self.b.switch_to_block(whole);
        self.step();
        let sixteen = self.b.ins().iconst(I64, WIDE);
        self.advance(sixteen);
        self.b.ins().jump(rest, &[]);
        // The run ends in this block, at the first byte that is not in it.
        self.b.switch_to_block(part);
        let ends = if inside {
            self.b.ins().bnot(found)
        } else {
            found
        };
        let ran = self.b.ins().ctz(ends);
        let ran = self.b.ins().uextend(I64, ran);
        self.advance(ran);
        self.b.ins().jump(over, &[]);
        self.b.switch_to_block(last);
    }

    /// For sixteen bytes at once, which of them are in one of `ranges`.
    fn in_ranges(&mut self, ranges: &[(u8, u8)], block: Value) -> Value {
        let mut found = None;
        for (first, last) in ranges {
            let splat = |emit: &mut Self, byte: u8| {
                let byte = emit.b.ins().iconst(types::I8, i64::from(byte));
                emit.b.ins().splat(types::I8X16, byte)
            };
            let within = if first == last {
                let wanted = splat(self, *first);
                self.b.ins().icmp(IntCC::Equal, block, wanted)
            } else {
                // As for one byte: moved down to zero, then one comparison.
                let offset = match *first {
                    0 => block,
                    first => {
                        let from = splat(self, first);
                        self.b.ins().isub(block, from)
                    }
                };
                let width = splat(self, last - first);
                self.b
                    .ins()
                    .icmp(IntCC::UnsignedLessThanOrEqual, offset, width)
            };
            found = Some(match found {
                Some(found) => self.b.ins().bor(found, within),
                None => within,
            });
        }
        found.expect("at least one range")
    }

    /// Not zero when `byte` is in `set`.
    fn member(&mut self, set: ByteSet, byte: Value) -> Value {
        let byte = self.b.ins().uextend(I64, byte);
        let outside = set.inverted();
        // One comparison when the set, or what is outside it, is a range. The
        // empty set and the full one are such ranges.
        let (range, inside) = match (set.as_span(), outside.as_span()) {
            (Some(range), _) => (Some(range), true),
            (None, Some(range)) => (Some(range), false),
            (None, None) => (None, true),
        };
        if let Some((lo, hi)) = range {
            let offset = self.b.ins().iadd_imm_s(byte, -i64::from(lo));
            let how = if inside {
                IntCC::UnsignedLessThanOrEqual
            } else {
                IntCC::UnsignedGreaterThan
            };
            return self.b.ins().icmp_imm_u(how, offset, i64::from(hi - lo));
        }
        let table = self.tables.set(set) as i32;
        let entry = self.b.ins().iadd(self.table_base, byte);
        self.b.ins().load(types::I8, field(), entry, table)
    }
}
