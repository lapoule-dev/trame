//! What may come next: at each byte that a run looks at, how many bytes the
//! description would go on with.
//!
//! A run of a plan looks at the bytes of a file one after the other. What it
//! does up to the first byte that it has not looked at yet depends on the
//! bytes that it has, on the length of the file and on the description: the
//! decoder has all of that, so it knows where the run stands. For each byte
//! that may come, it can also run on until the next byte that it does not
//! have: either the run ends there and refuses the file, whatever follows,
//! or it does not. The bytes of the second kind are those that **may come
//! next**. The byte of the file is one of them, all as likely, and costs the
//! logarithm of how many they are.
//!
//! This is one rule for text and for binary, for everything that a
//! description says and that a run checks: a constant leaves one byte, a set
//! of characters its bytes and those of what may follow the run, a choice
//! the first bytes of its alternatives, a repetition those of one more
//! element and those of what comes after, a terminator that must be there
//! one byte in the last place where it can be. Nothing in it knows a
//! construct, a syntax or a format: it knows the operations of plans
//! ([`trame_core::plan`]), as an engine does.
//!
//! # Why nothing is given away
//!
//! What may come next is worked out from what the decoder has, and the byte
//! of a file that is read is always one of them. So the files of one length
//! that a description reads share one: at each byte, those that go on are at
//! most as many as are counted, and the `2^-free` of the files add up to one
//! at most (Kraft). When a run refuses every wrong byte as soon as it sees
//! it, they add up to one exactly.
//!
//! What follows from it, whatever the description:
//!
//! - no byte costs more than 8 bits: a description determines nothing less
//!   than nothing;
//! - a description that only cuts a file determines nothing: where any byte
//!   may come, as the bytes of a line and the end of it are all of them,
//!   each costs 8 bits exactly;
//! - what is said twice determines once: bytes that are known cost nothing
//!   when they are read again, and what is checked of them then determines
//!   nothing more;
//! - a description that goes on wherever another one does leaves as much
//!   free or more.
//!
//! A run may see that a byte was wrong only later, as a choice does whose
//! alternatives start alike, or a check on a number once it has all its
//! bytes. The wrong bytes are then counted where they come, and what the run
//! refuses is counted where it refuses it: the count stays a code, and some
//! of what is said is not seen.
//!
//! # Whole numbers
//!
//! Where nothing catches a failure (no choice, no repetition of as many as
//! are there is being tried, nothing that must not be there), and nothing
//! is only looked at ahead, a number that is read is a field of the file or
//! the file is not read. A number of several bytes, and bits, are then
//! taken **whole** ([`Asks::wholes`]) and not byte by byte: which values
//! may come is told by the rules of what is said of a number
//! ([`crate::rules`], [`crate::fit`]), which see more than what one byte
//! after the other shows.
//!
//! Bits that are taken so are known, and the others of their byte are not:
//! a byte of which some bits are known is one of those that have them.
//!
//! # Bounds
//!
//! The run of the file is bounded by [`WORK`] and [`WORK_PER_BYTE`]
//! operations, past which the file is given up with an error. What would
//! follow a byte that is not that of the file is looked at for [`ASIDE`]
//! operations at most: past that the byte is counted among those that may
//! come, which gives nothing away.

use std::collections::HashMap;
use std::rc::Rc;

use trame_core::lower::{Lowered, Reading};
use trame_core::plan::{ByteSet, Num, Op, Plan};
use trame_core::prim::Order;

use crate::mask_of;

/// Operations that a run may take for each byte of a file, and beside them.
const WORK_PER_BYTE: u64 = 1 << 14;
const WORK: u64 = 1 << 22;

/// Operations that a run may take after a byte that is not that of the
/// file.
const ASIDE: u64 = 1 << 12;

/// Bytes that may come: a [`ByteSet`] that can be cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Set([u64; 4]);

impl Set {
    pub(crate) const NONE: Set = Set([0; 4]);
    const ANY: Set = Set([u64::MAX; 4]);

    fn one(byte: u8) -> Set {
        Set::span(byte, byte)
    }

    fn span(low: u8, high: u8) -> Set {
        let mut set = Set::NONE;
        (low..=high).for_each(|byte| set.0[usize::from(byte >> 6)] |= 1 << (byte & 63));
        set
    }

    /// The bytes whose bits under a mask are those of this one.
    fn like(byte: u8, mask: u8) -> Set {
        let mut set = Set::NONE;
        let its = (0..=255u8).filter(|other| (other ^ byte) & mask == 0);
        its.for_each(|byte| set = set.or(Set::one(byte)));
        set
    }

    fn of(bytes: ByteSet) -> Set {
        let mut set = Set::NONE;
        let its = (0..=255u8).filter(|byte| bytes.has(*byte));
        its.for_each(|byte| set = set.or(Set::one(byte)));
        set
    }

    pub(crate) fn has(self, byte: u8) -> bool {
        self.0[usize::from(byte >> 6)] >> (byte & 63) & 1 == 1
    }

    pub(crate) fn len(self) -> u32 {
        self.0.iter().map(|word| word.count_ones()).sum()
    }

    fn is_empty(self) -> bool {
        self == Set::NONE
    }

    fn or(self, other: Set) -> Set {
        Set(std::array::from_fn(|word| self.0[word] | other.0[word]))
    }

    /// The bytes that are in both.
    fn and(self, other: Set) -> Set {
        Set(std::array::from_fn(|word| self.0[word] & other.0[word]))
    }

    /// The bytes that are not in the other.
    fn less(self, other: Set) -> Set {
        Set(std::array::from_fn(|word| self.0[word] & !other.0[word]))
    }

    pub(crate) fn bytes(self) -> impl Iterator<Item = u8> {
        (0..=255u8).filter(move |byte| self.has(*byte))
    }

    /// The byte that it is, when it is one.
    fn single(self) -> Option<u8> {
        (self.len() == 1).then(|| self.bytes().next()).flatten()
    }
}

/// A list whose ends are shared.
type Link<T> = Option<Rc<T>>;

/// What is left to do.
#[derive(Clone)]
enum Todo<'p> {
    Op(&'p Op),
    Seq(&'p [Op]),
    /// The number that a field is.
    Number {
        field: u32,
        op: &'p Op,
    },
    /// A run of bytes that goes on, with how many it still must have.
    Run {
        op: &'p Op,
        set: ByteSet,
        least: u32,
    },
    /// A round of a repetition of as many as read matched: where it
    /// started, how many there were before, and what caught its failure.
    Round {
        op: &'p Op,
        rounds: u32,
        start: usize,
        found: i64,
        outer: Link<Catch<'p>>,
    },
    /// So many rounds are left.
    Times {
        body: &'p Op,
        left: u64,
    },
    /// The end of a view: it must have been read whole.
    Shut {
        end: usize,
        limit: usize,
    },
    /// Back to where the run was.
    Back {
        pos: usize,
        limit: usize,
        found: Option<i64>,
        ahead: bool,
    },
    /// An alternative matched: the others are not tried any more.
    Commit(Link<Catch<'p>>),
    /// What must not be there is there.
    Excluded(Link<Catch<'p>>),
    /// A rule matched.
    Return {
        gives: &'p [Num],
        into: &'p [Option<usize>],
    },
}

struct Frame<'p> {
    todo: Todo<'p>,
    then: Link<Frame<'p>>,
}

/// What catches a failure.
enum Caught<'p> {
    /// The alternatives that were not tried.
    Ways(&'p [Op]),
    /// The repetition ends before the round that failed: whether it had
    /// enough of them.
    Loop { enough: bool },
    /// What must not be there is not.
    Not,
}

struct Catch<'p> {
    what: Caught<'p>,
    pos: usize,
    limit: usize,
    found: i64,
    ahead: bool,
    /// How many rules were being run.
    depth: usize,
    then: Link<Frame<'p>>,
    outer: Link<Catch<'p>>,
}

/// The slots of a rule being run, and those of the rule that called it.
#[derive(Clone)]
struct Act {
    slots: Vec<i64>,
    up: Link<Act>,
    depth: usize,
}

// Lists are let go of one after the other: nothing recurses as deep as a
// run nests.
impl Drop for Frame<'_> {
    fn drop(&mut self) {
        let mut next = self.then.take();
        while let Some(mut frame) = next.and_then(Rc::into_inner) {
            next = frame.then.take();
        }
    }
}

impl Drop for Catch<'_> {
    fn drop(&mut self) {
        let mut next = self.outer.take();
        while let Some(mut catch) = next.and_then(Rc::into_inner) {
            next = catch.outer.take();
        }
    }
}

impl Drop for Act {
    fn drop(&mut self) {
        let mut next = self.up.take();
        while let Some(mut act) = next.and_then(Rc::into_inner) {
            next = act.up.take();
        }
    }
}

/// Where a run stands.
#[derive(Clone)]
struct State<'p> {
    pos: usize,
    limit: usize,
    found: i64,
    /// Whether what is read is only looked at: the run comes back.
    ahead: bool,
    then: Link<Frame<'p>>,
    catch: Link<Catch<'p>>,
    act: Rc<Act>,
}

impl<'p> State<'p> {
    fn push(&mut self, todo: Todo<'p>) {
        let then = self.then.take();
        self.then = Some(Rc::new(Frame { todo, then }));
    }

    fn catch(&mut self, what: Caught<'p>, then: Link<Frame<'p>>) {
        self.catch = Some(Rc::new(Catch {
            what,
            pos: self.pos,
            limit: self.limit,
            found: self.found,
            ahead: self.ahead,
            depth: self.act.depth,
            then,
            outer: self.catch.take(),
        }));
    }

    /// Tries the first of these ways. The last one has nothing to go to
    /// when it fails: its failure is that of the choice.
    fn ways(&mut self, ways: &'p [Op]) -> bool {
        match ways {
            [] => return false,
            [last] => self.push(Todo::Op(last)),
            [first, rest @ ..] => {
                let outer = self.catch.clone();
                self.catch(Caught::Ways(rest), self.then.clone());
                self.push(Todo::Commit(outer));
                self.push(Todo::Op(first));
            }
        }
        true
    }

    /// One more round of a repetition of as many as read.
    fn round(&mut self, op: &'p Op, rounds: u32) {
        let Op::Many { min, body } = op else {
            return;
        };
        let outer = self.catch.clone();
        let enough = rounds >= *min;
        self.catch(Caught::Loop { enough }, self.then.clone());
        self.push(Todo::Round {
            op,
            rounds,
            start: self.pos,
            found: self.found,
            outer,
        });
        self.push(Todo::Op(body));
    }

    /// Goes where a failure goes: false when nothing catches it.
    fn fail(&mut self) -> bool {
        while let Some(catch) = self.catch.take() {
            self.pos = catch.pos;
            self.limit = catch.limit;
            self.found = catch.found;
            self.ahead = catch.ahead;
            // The slots of the rule that catches keep what was put in them.
            while self.act.depth > catch.depth
                && let Some(up) = self.act.up.clone()
            {
                self.act = up;
            }
            self.then = catch.then.clone();
            self.catch = catch.outer.clone();
            let goes_on = match catch.what {
                Caught::Ways(ways) => self.ways(ways),
                Caught::Loop { enough } => enough,
                Caught::Not => true,
            };
            if goes_on {
                return true;
            }
        }
        false
    }

    fn slot(&mut self, slot: usize, value: i64) {
        Rc::make_mut(&mut self.act).slots[slot] = value;
    }
}

/// What the run has of a byte.
enum Look {
    Is(u8),
    /// It is the byte being asked for, and is one of these.
    Among(Set),
    Unknown,
}

/// Why a number cannot be worked out.
enum Lacks {
    /// The byte at this place was not looked at yet.
    Byte(usize),
    /// The byte being asked for must be one byte and not one of several.
    One,
}

enum Step<'p> {
    Goes,
    Fails,
    /// The byte at this place is needed, which is so many bytes after what
    /// the operation starts with. What is left to do is this, or the
    /// operation from its start.
    Needs(usize, u32, Option<Todo<'p>>),
    /// The byte being asked for is one of these, or it is not.
    Splits(Set, Option<Todo<'p>>),
    /// The byte being asked for is each of those that it may be.
    Each,
    /// An operation that this machine does not have.
    Lost,
}

/// How a stretch of a run ended.
enum Ends {
    /// It needs this byte, first for this.
    Needs(usize, Key),
    /// The run ended, and read the file whole or did not.
    Whole(bool),
    /// It took more operations than it was given.
    Spent,
    Lost,
}

/// What first needs a byte: an operation of the plan, and how far into it
/// the byte is. It is where the decoder stands, in a word.
pub(crate) type Key = (usize, u32);

/// What a run says of a byte that it looked at: which bytes may come there,
/// which of its bits were not known, and what first needed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub at: usize,
    pub among: Set,
    pub fresh: u8,
    pub key: Key,
}

/// What a run of a file asked, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Asks {
    pub bytes: Vec<Asked>,
    /// The numbers and the bits that were taken whole: where each starts,
    /// its field, and how many bytes were asked for before it.
    pub wholes: Vec<(usize, u32, usize)>,
}

/// Why a run says nothing of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unasked {
    /// It takes too many operations.
    TooLong,
    /// It refuses the file, which an engine read.
    Refused,
    /// It has an operation that nothing is written for.
    Operation,
}

/// Runs a plan byte by byte.
pub(crate) struct Machine<'p> {
    plan: &'p Plan,
    /// For each field that is bits: how many bits of its first byte are
    /// before it, how many it has, and their order.
    bits: Vec<Option<(u8, u8, Order)>>,
    /// The operations that read each of several numbers that are one field,
    /// by where they stand in memory, with that field.
    rows: HashMap<usize, u32>,
    /// The fields that may be given up for another, whatever catches a
    /// failure when they are read.
    chosen: Vec<bool>,
    moves: Vec<bool>,
    /// The bytes of each operation that takes one of some, by where it
    /// stands in memory.
    sets: HashMap<usize, Set>,
}

/// A run that is left for later: with one of these bytes at the place being
/// asked for, and so many operations to take.
struct Later<'p> {
    state: State<'p>,
    set: Set,
    room: u64,
}

/// The bytes that a run has.
struct Bytes<'a> {
    input: &'a [u8],
    /// The bits of each byte that are known.
    known: Vec<u8>,
    /// The byte being asked for, and which it may be.
    asked: Option<AskedFor>,
}

#[derive(Clone, Copy)]
struct AskedFor {
    at: usize,
    among: Set,
    /// The byte that it is, when it may be no other.
    single: Option<u8>,
}

impl Bytes<'_> {
    fn look(&self, at: usize) -> Look {
        match self.asked {
            Some(asked) if asked.at == at => match asked.single {
                Some(is) => Look::Is(is),
                None => Look::Among(asked.among),
            },
            _ if self.known[at] == 0xff => Look::Is(self.input[at]),
            _ => Look::Unknown,
        }
    }

    /// The byte being asked for is one of these.
    fn ask(&mut self, at: usize, among: Set) {
        let single = among.single();
        self.asked = Some(AskedFor { at, among, single });
    }
}

/// What a plan has and this machine does not run, by name, and the rule
/// where it stands: none when it runs all of it.
pub(crate) fn lacking(plan: &Plan) -> Option<(&'static str, &str)> {
    for rule in &plan.rules {
        let mut left = vec![&rule.body];
        while let Some(op) = left.pop() {
            let what = match op {
                Op::Decode { .. } => "bytes that are decoded",
                Op::Make { .. } => "bytes or a text that an expression makes",
                Op::Tried { .. } | Op::Again { .. } => {
                    "an instance that comes back on what holds it"
                }
                _ => {
                    left.extend(op.parts());
                    continue;
                }
            };
            return Some((what, &rule.name));
        }
    }
    None
}

impl<'p> Machine<'p> {
    /// The plan that a description was lowered to. `chosen` says of each of
    /// its fields whether it may be given up for another.
    pub(crate) fn new(lowered: &'p Lowered, chosen: &[bool]) -> Machine<'p> {
        let bits = lowered.fields.iter().map(|field| match field.reading {
            Reading::Bits {
                taken,
                width,
                order,
            } => Some((taken, width, order)),
            _ => None,
        });
        let mut machine = Machine::of(&lowered.plan, bits.collect(), chosen.to_vec());
        let bodies = lowered.plan.rules.iter().map(|rule| (&rule.body, None));
        let mut left: Vec<(&Op, Option<u32>)> = bodies.collect();
        while let Some((op, inside)) = left.pop() {
            let inside = match op {
                Op::Field { field, .. } => {
                    let reading = lowered.fields.get(*field as usize);
                    let row = reading.map(|field| &field.reading);
                    matches!(row, Some(Reading::Column { .. })).then_some(*field)
                }
                _ => inside,
            };
            if let (Op::Prim { .. }, Some(field)) = (op, inside) {
                machine.rows.insert(place_of(op), field);
            }
            left.extend(op.parts().map(|part| (part, inside)));
        }
        machine
    }

    /// For a plan that passes its check.
    fn of(plan: &'p Plan, bits: Vec<Option<(u8, u8, Order)>>, chosen: Vec<bool>) -> Machine<'p> {
        let mut sets = HashMap::new();
        let mut left: Vec<&Op> = plan.rules.iter().map(|rule| &rule.body).collect();
        while let Some(op) = left.pop() {
            if let Op::Byte(set) | Op::Run { set, .. } = op {
                sets.insert(place_of(op), Set::of(*set));
            }
            left.extend(op.parts());
        }
        Machine {
            plan,
            bits,
            chosen,
            rows: HashMap::new(),
            moves: plan.moves(),
            sets,
        }
    }

    /// What the run of a file asks, in the order of the run.
    pub(crate) fn ask(&self, input: &[u8]) -> Result<Asks, Unasked> {
        self.ask_within(input, WORK + WORK_PER_BYTE * input.len() as u64)
    }

    fn ask_within(&self, input: &[u8], mut work: u64) -> Result<Asks, Unasked> {
        let mut bytes = Bytes {
            input,
            known: vec![0; input.len()],
            asked: None,
        };
        let mut asks = Asks::default();
        let Some(first) = self.plan.rules.first() else {
            return Err(Unasked::Refused);
        };
        let mut state = State {
            pos: 0,
            limit: input.len(),
            found: 0,
            ahead: false,
            then: None,
            catch: None,
            act: Rc::new(Act {
                slots: vec![0; first.slots],
                up: None,
                depth: 0,
            }),
        };
        state.push(Todo::Op(&first.body));
        loop {
            let (at, key) = match self.run(&mut state, &mut bytes, &mut vec![], &mut work) {
                Ends::Whole(true) => return Ok(asks),
                Ends::Whole(false) => return Err(Unasked::Refused),
                Ends::Spent => return Err(Unasked::TooLong),
                Ends::Lost => return Err(Unasked::Operation),
                Ends::Needs(at, key) => (at, key),
            };
            if let Some(field) = self.whole(&mut state, &mut bytes) {
                asks.wholes.push((state.pos, field, asks.bytes.len()));
                continue;
            }
            let fresh = !bytes.known[at];
            let (among, next) = self.next(state, &mut bytes, at, &mut work)?;
            state = next;
            asks.bytes.push(Asked {
                at,
                among,
                fresh,
                key,
            });
            bytes.known[at] = 0xff;
        }
    }

    /// The field that a run is about to read, when it is a number or bits
    /// that are taken whole, and nothing of it is known. Its bits are then
    /// known; those of a field of bits are read.
    ///
    /// The decoder knows as much: which field it is, what catches a
    /// failure, and what it has of the bytes.
    fn whole(&self, state: &mut State<'p>, bytes: &mut Bytes) -> Option<u32> {
        if state.catch.is_some() || state.ahead {
            return None;
        }
        let frame = state.then.clone()?;
        let pos = state.pos;
        let chosen = |field: u32| self.chosen.get(field as usize) == Some(&true);
        let number = match &frame.todo {
            Todo::Number { field, op } => Some((field, *op)),
            Todo::Op(op) => self.rows.get(&place_of(op)).map(|field| (field, *op)),
            _ => None,
        };
        if let Some((field, Op::Prim { prim, .. })) = number {
            let its = bytes.known.get_mut(pos..pos + prim.size())?;
            if chosen(*field) || its.iter().any(|known| *known != 0) {
                return None;
            }
            its.fill(0xff);
            return Some(*field);
        }
        match &frame.todo {
            // Bits are worked out from the bytes ahead, then found.
            Todo::Op(Op::Let { .. }) => {
                let field = match &frame.then.as_ref()?.todo {
                    Todo::Seq([Op::Field { field, .. }, ..]) => *field,
                    Todo::Seq([Op::Also(inside), ..]) => match &**inside {
                        Op::Field { field, .. } => *field,
                        _ => return None,
                    },
                    _ => return None,
                };
                if chosen(field) {
                    return None;
                }
                let (taken, width, order) = (*self.bits.get(field as usize)?)?;
                let size = (usize::from(taken) + usize::from(width)).div_ceil(8);
                let before = bytes.known.get(pos..pos + size)?.to_vec();
                let masks: Vec<u8> = (0..size)
                    .map(|place| mask_of(place, taken, width, order))
                    .collect();
                if before
                    .iter()
                    .zip(&masks)
                    .any(|(known, mask)| known & mask != 0)
                {
                    return None;
                }
                // What is worked out is made of these bits alone.
                bytes.known[pos..pos + size].fill(0xff);
                state.then = frame.then.clone();
                let step = self.step(&frame.todo, state, bytes);
                let its = bytes.known[pos..pos + size].iter_mut();
                for ((known, before), mask) in its.zip(&before).zip(&masks) {
                    *known = before | mask;
                }
                if !matches!(step, Step::Goes) {
                    bytes.known[pos..pos + size].copy_from_slice(&before);
                    state.then = Some(frame);
                    return None;
                }
                Some(field)
            }
            _ => None,
        }
    }

    /// The bytes that may come at the place that a run needs, and the run
    /// with that of the file.
    ///
    /// What is found of a byte does not depend on which one the file has:
    /// each is looked at within the same bound.
    fn next(
        &self,
        state: State<'p>,
        bytes: &mut Bytes,
        at: usize,
        work: &mut u64,
    ) -> Result<(Set, State<'p>), Unasked> {
        let is = bytes.input[at];
        let (mut among, mut next) = (Set::NONE, None);
        let mut left = vec![Later {
            state,
            set: Set::like(is, bytes.known[at]),
            room: ASIDE,
        }];
        while let Some(Later {
            mut state,
            set,
            room,
        }) = left.pop()
        {
            bytes.ask(at, set);
            let mut rest = room;
            let ends = self.run(&mut state, bytes, &mut left, &mut rest);
            *work = work.saturating_sub(room - rest);
            if *work == 0 {
                return Err(Unasked::TooLong);
            }
            match ends {
                Ends::Whole(false) => continue,
                Ends::Lost => return Err(Unasked::Operation),
                // One that was not looked at to the end may come.
                Ends::Needs(..) | Ends::Whole(true) | Ends::Spent => {}
            }
            let set = bytes.asked.map_or(Set::NONE, |asked| asked.among);
            among = among.or(set);
            if set.has(is) {
                next = Some(state);
            }
        }
        bytes.asked = None;
        next.map(|next| (among, next)).ok_or(Unasked::Refused)
    }

    /// Runs until a byte is needed or the run ends. What the byte being asked
    /// for would be otherwise is left for later.
    fn run(
        &self,
        state: &mut State<'p>,
        bytes: &mut Bytes,
        later: &mut Vec<Later<'p>>,
        work: &mut u64,
    ) -> Ends {
        loop {
            if *work == 0 {
                return Ends::Spent;
            }
            *work -= 1;
            let Some(frame) = state.then.take() else {
                let whole = state.pos == bytes.input.len();
                return Ends::Whole(whole);
            };
            state.then = frame.then.clone();
            match self.step(&frame.todo, state, bytes) {
                Step::Goes => {}
                Step::Fails => {
                    if !state.fail() {
                        return Ends::Whole(false);
                    }
                }
                Step::Needs(at, offset, todo) => {
                    let key = (key_of(todo.as_ref().unwrap_or(&frame.todo)), offset);
                    match todo {
                        Some(todo) => state.push(todo),
                        None => state.then = Some(frame),
                    }
                    return Ends::Needs(at, key);
                }
                Step::Splits(set, todo) => {
                    match todo {
                        Some(todo) => state.push(todo),
                        None => state.then = Some(frame),
                    }
                    if let Some(AskedFor { at, among, .. }) = bytes.asked {
                        later.push(Later {
                            state: state.clone(),
                            set: among.less(set),
                            room: *work,
                        });
                        bytes.ask(at, among.and(set));
                    }
                }
                Step::Each => {
                    state.then = Some(frame);
                    if let Some(AskedFor { at, among, .. }) = bytes.asked {
                        let mut each = among.bytes().map(Set::one);
                        let first = each.next().unwrap_or(Set::NONE);
                        later.extend(each.map(|set| Later {
                            state: state.clone(),
                            set,
                            room: *work,
                        }));
                        bytes.ask(at, first);
                    }
                }
                Step::Lost => return Ends::Lost,
            }
        }
    }

    /// What a number is worth where the run stands.
    fn num(&self, value: &Num, state: &State, bytes: &Bytes) -> Result<i64, Lacks> {
        Ok(match value {
            Num::Const(value) => *value,
            Num::Slot(slot) => state.act.slots[*slot],
            Num::Pos => state.pos as i64,
            Num::Left => (state.limit - state.pos) as i64,
            Num::Found => state.found,
            Num::Peek(ahead) => {
                let at = state.pos + *ahead as usize;
                if at >= state.limit {
                    return Ok(-1);
                }
                match bytes.look(at) {
                    Look::Is(byte) => i64::from(byte),
                    Look::Among(_) => return Err(Lacks::One),
                    Look::Unknown => return Err(Lacks::Byte(at)),
                }
            }
            Num::Bin(op, a, b) => {
                let (a, b) = (self.num(a, state, bytes)?, self.num(b, state, bytes)?);
                op.apply(a, b)
            }
        })
    }

    /// One thing to do. It changes nothing of the run when it needs a byte.
    fn step(&self, todo: &Todo<'p>, state: &mut State<'p>, bytes: &Bytes) -> Step<'p> {
        // Works a number out, or says what it lacks.
        macro_rules! num {
            ($value:expr) => {
                match self.num($value, state, bytes) {
                    Ok(value) => value,
                    Err(Lacks::Byte(at)) => return Step::Needs(at, 0, None),
                    Err(Lacks::One) => return Step::Each,
                }
            };
        }
        let goes = |goes: bool| match goes {
            true => Step::Goes,
            false => Step::Fails,
        };
        let op = match todo {
            Todo::Op(op) | Todo::Number { op, .. } => *op,
            Todo::Seq(ops) => {
                if let [first, rest @ ..] = *ops {
                    if !rest.is_empty() {
                        state.push(Todo::Seq(rest));
                    }
                    state.push(Todo::Op(first));
                }
                return Step::Goes;
            }
            Todo::Run { op, set, least } => return self.bytes_of(op, *set, *least, state, bytes),
            Todo::Round {
                op,
                rounds,
                start,
                found,
                outer,
            } => {
                state.catch = outer.clone();
                if state.pos > *start {
                    state.round(op, rounds.saturating_add(1));
                    return Step::Goes;
                }
                // It matched and did not move: it is no round.
                state.pos = *start;
                state.found = *found;
                let Op::Many { min, .. } = op else {
                    return Step::Lost;
                };
                return goes(rounds >= min);
            }
            Todo::Times { body, left } => {
                if *left > 0 {
                    state.push(Todo::Times {
                        body,
                        left: left - 1,
                    });
                    state.push(Todo::Op(body));
                }
                return Step::Goes;
            }
            Todo::Shut { end, limit } => {
                state.limit = *limit;
                return goes(state.pos == *end);
            }
            Todo::Back {
                pos,
                limit,
                found,
                ahead,
            } => {
                (state.pos, state.limit) = (*pos, *limit);
                state.found = found.unwrap_or(state.found);
                state.ahead = *ahead;
                return Step::Goes;
            }
            Todo::Commit(outer) => {
                state.catch = outer.clone();
                return Step::Goes;
            }
            Todo::Excluded(outer) => {
                state.catch = outer.clone();
                return Step::Fails;
            }
            Todo::Return { gives, into } => {
                let mut given = Vec::with_capacity(gives.len());
                for give in *gives {
                    given.push(num!(give));
                }
                let Some(up) = state.act.up.clone() else {
                    return Step::Lost;
                };
                state.act = up;
                for (value, into) in given.iter().zip(*into) {
                    if let Some(slot) = into {
                        state.slot(*slot, *value);
                    }
                }
                return Step::Goes;
            }
        };
        let (pos, limit) = (state.pos, state.limit);
        match op {
            Op::Seq(ops) => {
                state.push(Todo::Seq(ops));
                Step::Goes
            }
            // No bound of the run is met: an engine read the file.
            Op::Choice(ways) => goes(state.ways(ways)),
            Op::Many { .. } => {
                state.round(op, 0);
                Step::Goes
            }
            Op::Times { count, body } => {
                let Ok(left) = u64::try_from(num!(count)) else {
                    return Step::Fails;
                };
                if left > (limit - pos) as u64 && body.moves(&self.moves) {
                    return Step::Fails;
                }
                state.push(Todo::Times { body, left });
                Step::Goes
            }
            Op::While { more, body } => {
                if num!(more) != 0 {
                    state.push(Todo::Op(op));
                    state.push(Todo::Op(body));
                }
                Step::Goes
            }
            Op::Lit(fixed) => {
                if limit - pos < fixed.len() {
                    return Step::Fails;
                }
                for (offset, byte) in fixed.iter().enumerate() {
                    match bytes.look(pos + offset) {
                        Look::Is(is) if is == *byte => {}
                        Look::Is(_) => return Step::Fails,
                        Look::Among(among) if among.has(*byte) => {
                            return Step::Splits(Set::one(*byte), None);
                        }
                        Look::Among(_) => return Step::Fails,
                        Look::Unknown => return Step::Needs(pos + offset, offset as u32, None),
                    }
                }
                state.pos += fixed.len();
                Step::Goes
            }
            Op::Byte(set) => {
                if pos >= limit {
                    return Step::Fails;
                }
                let has = match bytes.look(pos) {
                    // Which byte it is changes nothing.
                    _ if self.set(op, *set) == Set::ANY => true,
                    Look::Is(is) => set.has(is),
                    Look::Unknown => return Step::Needs(pos, 0, None),
                    Look::Among(among) => {
                        let inside = among.and(self.set(op, *set));
                        if !inside.is_empty() && inside != among {
                            return Step::Splits(inside, None);
                        }
                        !inside.is_empty()
                    }
                };
                state.pos += usize::from(has);
                goes(has)
            }
            Op::Run { set, min } => self.bytes_of(op, *set, *min, state, bytes),
            Op::Prim { prim, into } => {
                let size = prim.size();
                if limit - pos < size {
                    return Step::Fails;
                }
                if let Some(slot) = into {
                    let mut read = [0u8; 8];
                    let mut one = false;
                    for (offset, byte) in read[..size].iter_mut().enumerate() {
                        match bytes.look(pos + offset) {
                            Look::Is(is) => *byte = is,
                            Look::Among(_) => one = true,
                            Look::Unknown => return Step::Needs(pos + offset, offset as u32, None),
                        }
                    }
                    if one {
                        return Step::Each;
                    }
                    let Some(word) = prim.read(&read[..size]) else {
                        return Step::Lost;
                    };
                    state.slot(*slot, word as i64);
                }
                state.pos += size;
                Step::Goes
            }
            Op::Skip(len) => match usize::try_from(num!(len)) {
                Ok(len) if len <= limit - pos => {
                    state.pos += len;
                    Step::Goes
                }
                _ => Step::Fails,
            },
            Op::Sub { len, body } => match usize::try_from(num!(len)) {
                Ok(len) if len <= limit - pos => {
                    let end = pos + len;
                    state.push(Todo::Shut { end, limit });
                    state.push(Todo::Op(body));
                    state.limit = end;
                    Step::Goes
                }
                _ => Step::Fails,
            },
            Op::Switch { on, cases, default } => {
                // A choice by a byte ahead is one of sets of bytes: it needs
                // which of them the byte is in, and not which byte it is.
                if let Num::Peek(ahead) = on
                    && pos + (*ahead as usize) < limit
                    && let Look::Among(among) = bytes.look(pos + *ahead as usize)
                {
                    let mut left = among;
                    let mut taken = default.as_deref();
                    for case in cases {
                        let (low, high) = (case.lo.max(0), case.hi.min(255));
                        if low > high {
                            continue;
                        }
                        let inside = left.and(Set::span(low as u8, high as u8));
                        if inside == among {
                            (left, taken) = (inside, Some(&case.body));
                            break;
                        }
                        if !inside.is_empty() {
                            return Step::Splits(inside, None);
                        }
                        left = left.less(inside);
                    }
                    debug_assert!(left == among, "every other set was split off");
                    if let Some(body) = taken {
                        state.push(Todo::Op(body));
                    }
                    return goes(taken.is_some());
                }
                let value = num!(on);
                let mut cases = cases.iter();
                let case = cases.find(|case| case.lo <= value && value <= case.hi);
                let body = case.map(|case| &case.body).or(default.as_deref());
                if let Some(body) = body {
                    state.push(Todo::Op(body));
                }
                goes(body.is_some())
            }
            Op::Ahead(body) => {
                state.push(Todo::Back {
                    pos,
                    limit,
                    found: Some(state.found),
                    ahead: state.ahead,
                });
                state.push(Todo::Op(body));
                state.ahead = true;
                Step::Goes
            }
            Op::Also(body) => {
                state.push(Todo::Back {
                    pos,
                    limit,
                    found: None,
                    ahead: state.ahead,
                });
                state.push(Todo::Op(body));
                Step::Goes
            }
            Op::Not(body) => {
                let outer = state.catch.clone();
                state.catch(Caught::Not, state.then.clone());
                state.push(Todo::Excluded(outer));
                state.push(Todo::Op(body));
                Step::Goes
            }
            Op::At {
                pos: from,
                end,
                body,
            } => {
                let (from, end) = (num!(from), num!(end));
                // Nothing is left past the end, as there is nothing at it.
                let place = |value: i64| usize::try_from(value).ok();
                let (Some(from), Some(end)) = (place(from.min(end)), place(end)) else {
                    return Step::Fails;
                };
                if end > bytes.input.len() {
                    return Step::Fails;
                }
                state.push(Todo::Back {
                    pos,
                    limit,
                    found: None,
                    ahead: state.ahead,
                });
                state.push(Todo::Op(body));
                (state.pos, state.limit) = (from, end);
                Step::Goes
            }
            Op::Call { rule, args, into } => {
                let rule = &self.plan.rules[*rule];
                let mut slots = vec![0; rule.slots];
                for (slot, arg) in slots.iter_mut().zip(args) {
                    *slot = num!(arg);
                }
                state.push(Todo::Return {
                    gives: &rule.gives,
                    into,
                });
                let depth = state.act.depth + 1;
                let up = Some(state.act.clone());
                state.act = Rc::new(Act { slots, up, depth });
                state.push(Todo::Op(&rule.body));
                Step::Goes
            }
            Op::Field { field, body } => {
                state.found += 1;
                state.push(match &**body {
                    op @ Op::Prim { .. } => Todo::Number { field: *field, op },
                    op => Todo::Op(op),
                });
                Step::Goes
            }
            Op::Worth { .. } => {
                state.found += 1;
                Step::Goes
            }
            Op::Let { slot, value } => {
                let value = num!(value);
                state.slot(*slot, value);
                Step::Goes
            }
            Op::Check(value) => goes(num!(value) != 0),
            Op::End => goes(pos == limit),
            Op::Open { body, .. } => {
                state.push(Todo::Op(body));
                Step::Goes
            }
            Op::Tried { .. } | Op::Again { .. } | Op::Decode { .. } | Op::Make { .. } => Step::Lost,
        }
    }

    /// The bytes that an operation takes one of.
    fn set(&self, op: &Op, bytes: ByteSet) -> Set {
        let known = self.sets.get(&place_of(op)).copied();
        known.unwrap_or_else(|| Set::of(bytes))
    }

    /// The longest run of bytes of a set, of which so many must still come.
    fn bytes_of(
        &self,
        op: &'p Op,
        set: ByteSet,
        mut least: u32,
        state: &mut State<'p>,
        bytes: &Bytes,
    ) -> Step<'p> {
        let mut at = state.pos;
        let any = self.set(op, set) == Set::ANY;
        // Where the run goes back to where it was, how long these bytes go on
        // changes nothing once there are enough of them.
        let next = state.then.as_ref().map(|frame| &frame.todo);
        let comes_back = matches!(next, Some(Todo::Back { .. } | Todo::Excluded(_)));
        while at < state.limit && !(least == 0 && comes_back) {
            match bytes.look(at) {
                _ if any => {}
                Look::Is(is) if set.has(is) => {}
                Look::Is(_) => break,
                Look::Unknown => {
                    state.pos = at;
                    return Step::Needs(at, 0, Some(Todo::Run { op, set, least }));
                }
                Look::Among(among) => {
                    let inside = among.and(self.set(op, set));
                    if inside.is_empty() {
                        break;
                    }
                    if inside != among {
                        state.pos = at;
                        return Step::Splits(inside, Some(Todo::Run { op, set, least }));
                    }
                }
            }
            at += 1;
            least = least.saturating_sub(1);
        }
        state.pos = at;
        match least {
            0 => Step::Goes,
            _ => Step::Fails,
        }
    }
}

/// Where an operation of a plan stands in memory, which is where the plan
/// is for as long as it is run.
fn place_of(op: &Op) -> usize {
    std::ptr::from_ref(op) as usize
}

/// Which operation of the plan is to be done.
fn key_of(todo: &Todo) -> usize {
    match todo {
        Todo::Op(op)
        | Todo::Number { op, .. }
        | Todo::Run { op, .. }
        | Todo::Round { op, .. }
        | Todo::Times { body: op, .. } => place_of(op),
        Todo::Seq(ops) => ops.as_ptr() as usize,
        Todo::Return { gives, .. } => gives.as_ptr() as usize,
        Todo::Shut { .. } | Todo::Back { .. } | Todo::Commit(_) | Todo::Excluded(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use trame_core::plan::run;
    use trame_testing::drawn::drawn;
    use trame_testing::{inputs, plans};

    use super::*;

    /// Whether an engine reads a file to its last byte: none when it gives
    /// up.
    fn reads(plan: &Plan, input: &[u8]) -> Option<bool> {
        let parsed = run(plan, input).ok()?;
        Some(parsed.is_some_and(|parsed| parsed.end == input.len()))
    }

    #[test]
    fn the_run_reads_what_an_engine_reads() {
        let compared = std::cell::Cell::new([0; 2]);
        drawn(3000, 300, |c| {
            let plan = plans::plan(c);
            let input = plans::input(c);
            if lacking(&plan).is_some() {
                return;
            }
            let chosen = vec![true; plan.fields.len()];
            let machine = Machine::of(&plan, vec![None; plan.fields.len()], chosen);
            let Some(read) = reads(&plan, &input) else {
                return;
            };
            match machine.ask_within(&input, 1 << 16) {
                Ok(asks) => {
                    assert!(read, "{plan:?} on {input:?}");
                    let [files, bytes] = compared.get();
                    compared.set([files + 1, bytes + asks.bytes.len()]);
                    let mut seen = vec![false; input.len()];
                    for ask in &asks.bytes {
                        assert!(ask.among.has(input[ask.at]));
                        assert!(!std::mem::replace(&mut seen[ask.at], true));
                    }
                }
                Err(Unasked::Refused) => assert!(!read, "{plan:?} on {input:?}"),
                // A step here is less than one of the engine.
                Err(Unasked::TooLong) => {}
                Err(Unasked::Operation) => panic!("{plan:?}"),
            }
        });
        let [files, bytes] = compared.get();
        assert!(files > 50 && bytes > 100, "{files} files, {bytes} bytes");
    }

    #[test]
    fn the_files_of_one_length_share_one_whatever_the_plan() {
        // Some files of each length: those that are left out only make the
        // sum greater.
        let files = inputs::words(b"\0\x01\x02ab", 3);
        drawn(300, 300, |c| {
            let plan = plans::plan(c);
            if lacking(&plan).is_some() {
                return;
            }
            let chosen = vec![true; plan.fields.len()];
            let machine = Machine::of(&plan, vec![None; plan.fields.len()], chosen);
            let mut shares = [0.0; 4];
            for file in &files {
                let Ok(asks) = machine.ask_within(file, 1 << 10) else {
                    continue;
                };
                let asked = asks.bytes.iter();
                let asked: f64 = asked.map(|ask| f64::from(ask.among.len()).log2()).sum();
                let others = file.len() - asks.bytes.len();
                shares[file.len()] += (-asked - 8.0 * others as f64).exp2();
            }
            let most = shares.iter().copied().fold(0.0, f64::max);
            assert!(most <= 1.0 + 1e-9, "{plan:?}: {shares:?}");
        });
    }

    /// What may follow a byte is looked at for a bounded number of steps. A
    /// byte whose end was not seen counts among those that may come: were
    /// it left out unless it is that of the file, each file would be alone
    /// where it was looked at, and the files would share two.
    #[test]
    fn a_byte_that_is_not_looked_at_to_the_end_may_come() {
        let byte = |first, last| Op::Byte(ByteSet::span(first, last));
        for steps in [50, 2 * ASIDE] {
            let mut body = vec![Op::Choice(vec![byte(1, 3), byte(4, 255)])];
            body.extend((0..steps).map(|_| Op::Not(Box::new(byte(3, 3)))));
            let plan = Plan {
                rules: vec![trame_core::plan::Rule {
                    name: "r".into(),
                    params: 0,
                    slots: 0,
                    body: Op::Seq(body),
                    gives: Vec::new(),
                }],
                fields: Vec::new(),
            };
            let machine = Machine::of(&plan, Vec::new(), Vec::new());
            assert_eq!(machine.ask(&[0]), Err(Unasked::Refused));
            let shares = (1..=255u8).map(|byte| {
                let asks = machine.ask(&[byte]).expect("a file that is read");
                1.0 / f64::from(asks.bytes[0].among.len())
            });
            let shares: f64 = shares.sum();
            assert!((shares - 1.0).abs() < 1e-9, "{steps} steps: {shares}");
        }
    }

    #[test]
    fn a_run_that_takes_too_long_is_an_error() {
        // A loop that reads a byte a round, over so many bytes.
        let set = ByteSet::span(b'a', b'z');
        let round = Op::Seq(vec![Op::Byte(set)]);
        let many = Op::Many {
            min: 0,
            body: Box::new(round),
        };
        let plan = Plan {
            rules: vec![trame_core::plan::Rule {
                name: "r".into(),
                params: 0,
                slots: 0,
                body: many,
                gives: Vec::new(),
            }],
            fields: Vec::new(),
        };
        let machine = Machine::of(&plan, Vec::new(), Vec::new());
        let file = [b'a'; 100];
        assert_eq!(machine.ask_within(&file, 100), Err(Unasked::TooLong));
        let asks = machine.ask(&file).expect("within the bound");
        assert_eq!(asks.bytes.len(), 100);
        assert!(asks.bytes.iter().all(|ask| ask.among.len() == 26));
        assert_eq!(machine.ask(b"aA"), Err(Unasked::Refused));
    }
}
