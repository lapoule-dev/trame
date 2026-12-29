//! Writing a file back: a file that was read, with other values.
//!
//! A [`Writer`] starts from a file, from what an engine found in it, whichever
//! engine it was, and from changes: a field and its new value. What no change
//! touches is copied.
//!
//! # What follows from a change
//!
//! A description says how a size, a count or a position is used. Each one of
//! the file is worked out again once the change is made. Where it is not what
//! it has to be, the expression is turned round: with `size: len - 4`, a body
//! of 10 bytes asks for a `len` of 14. That moves other things in turn, and
//! it is done again until nothing moves.
//!
//! - A field that was changed by hand is never changed again, and neither is
//!   one that chooses with `switch-on`: a description does not say what it
//!   comes from.
//! - A field that is there says that its condition holds, and one that is not
//!   that it does not. So does the last element of a list of what ends it
//!   (`repeat-until`), and each before it that it does not hold yet. When one
//!   number alone, or one bit, makes it so, it is that. Else the change is
//!   refused.
//! - Several numbers may give the size that is wanted, once divided as in
//!   `size: len / 2`. The one that is there stays when it does. Else the
//!   least is taken, and it is told ([`Written::chosen`]).
//! - A number may be said by the elements of a list together, some bits in
//!   each, that goes on until one says that it ends. When it is too great for
//!   them the list gets one more, like its last. It never gets one less: the
//!   form that was there still says it.
//! - Where an expression cannot be turned round, or could be in two ways,
//!   the change is refused ([`Refused`]).
//! - Bytes that are all the same and whose size cannot be turned round, or
//!   comes from a number that is rounded, are padding: they take the size
//!   that they are to have.
//! - Where a description states what a field has to be, a checksum among
//!   others, the field follows too (`sums`).
//! - Bytes that decode to others are encoded again when these change.
//!   Compressed ones are written with the settings that give those of the
//!   file back, when some do.
//!
//! What is written keeps the order that it had. Nothing says that it is the
//! file that is asked for but reading it again: it has to give the fields
//! that are expected ([`Writer::differs`]). Who writes
//! a file does so before giving it to anyone.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

pub use crate::computed::Among;
use crate::computed::{
    ALL, At, Becomes, HeldBits, Known, Leaf, Looked, Numbers, Of, Place, Reads, Short, Spans,
    Truth, Turned, Unturned, Values, Worked,
};
use crate::contents::Item;
use crate::expr::{Expr, Value};
use crate::hash::Hash;
use crate::lower::{Cut, Lowered, Reading, trees};
use crate::model::{Extent, Library, Process, Repeat, Size};
use crate::plan::{Arg, Functions, Parsed, Span};
use trame_codec::{Codec, Settings};

mod beside;
mod given;
mod joined;
mod kept;
mod layers;
mod layout;
mod leaf;
mod list;
mod make;
mod rest;
mod same;
mod seen;
mod spliced;
mod sums;
mod swapped;
mod text;
mod views;
pub mod writing;

pub use given::DEEPEST;
use given::Given;
pub use kept::Kept;
pub use layers::{DEEPEST as DEEPEST_LAYERS, MORE as LAYER_MORE, Recoded, TIMES as LAYER_TIMES};
use layout::{Patch, Source};
pub use list::List;
pub use make::code;
pub use rest::{Gap, Left, Piece, Rest, Run};
use seen::Seen;
use spliced::Moved;
use sums::Stays;
pub use sums::Unheld;
pub use swapped::{Came, Comes, Edited, Spot, Swap};
use views::{Compared, Views};

/// How many times what follows from a change is worked out at most: each
/// time, something that the time before moved asks for another number.
pub const ROUNDS: usize = 64;

/// The longest that padding becomes when its size is worked out again, unless
/// it was longer.
pub const PADDING: usize = 1 << 16;

/// A new value for a field.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Put {
    Int(i128),
    Float(f64),
    Bool(bool),
    /// A text, or the name of a value of an enum.
    Str(String),
    Bytes(Vec<u8>),
    /// A value written as text, which the field that takes it says how to
    /// read: a number, `true` or `false`, the name of a value of an enum,
    /// bytes in hexadecimal, or the text.
    Said(String),
    /// The same without quotes around it. For what has no type of its own, as
    /// a value of JSON, it is what the core schema of YAML has it: a number,
    /// a truth, nothing, or else a text.
    Word(String),
    /// The elements of a repeated field.
    List(List),
    /// What a structure holds, by the names of its fields. A number may be
    /// told so with its `name` and its `value`, and a text that is not text
    /// in its encoding with its `encoding` and its `bytes`.
    Map(Vec<(String, Put)>),
    /// What is not said.
    #[default]
    Null,
}

impl Put {
    /// How many values it is made of, itself included.
    pub fn count(&self) -> u64 {
        let (mut count, mut left) = (0, vec![self]);
        while let Some(one) = left.pop() {
            count += 1;
            match one {
                Put::List(items) if items.is_numbers() => count += items.len() as u64,
                Put::List(items) => left.extend(items),
                Put::Map(items) => left.extend(items.iter().map(|(_, one)| one)),
                _ => {}
            }
        }
        count
    }

    /// Whether it has more than so many levels.
    fn nests_deeper(&self, than: usize) -> bool {
        let mut left = vec![(self, than)];
        while let Some((one, than)) = left.pop() {
            let Some(than) = than.checked_sub(1) else {
                return true;
            };
            match one {
                Put::List(items) if items.is_numbers() => {
                    if than == 0 && !items.is_empty() {
                        return true;
                    }
                }
                Put::List(items) => left.extend(items.iter().map(|one| (one, than))),
                Put::Map(items) => left.extend(items.iter().map(|(_, one)| (one, than))),
                _ => {}
            }
        }
        false
    }

    /// What is written, for one that is.
    fn written(&self) -> Option<&str> {
        match self {
            Put::Said(text) | Put::Word(text) => Some(text),
            _ => None,
        }
    }

    /// The same, or a text.
    fn as_text(&self) -> Option<&str> {
        match self {
            Put::Str(text) => Some(text),
            value => value.written(),
        }
    }
}

/// A field, by its place in [`Parsed::spans`], and its new value.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub field: usize,
    /// Which number, for an array of numbers that is one field
    /// ([`Reading::Column`]).
    pub number: Option<usize>,
    pub to: Put,
}

/// What a file is once it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub bytes: Vec<u8>,
    /// What an engine has to find in it: the fields of the file it was,
    /// where they stand now.
    pub fields: Parsed,
    /// The fields that changed because of others, by their places among
    /// those of the run, in order: what follows from them, and what reads
    /// bytes of theirs.
    pub followed: Vec<usize>,
    /// The numbers that follow from others and that could be different ones:
    /// nothing in the file says which.
    pub chosen: Vec<Chosen>,
    /// The relations that did not hold before the change. The field of each
    /// is as it was, unless it is among those that followed or was given a
    /// value.
    pub unheld: Vec<Unheld>,
    /// The sizes, counts and positions that the file says and that are not
    /// so: no engine looks at them. In a file that changed, they are as they
    /// were or as they were asked to be.
    pub not_so: Vec<NotSo>,
    /// The layers that are not encoded as the file had them, beyond what
    /// changed under them: nothing that is known gives its bytes back.
    pub recoded: Vec<Recoded>,
    /// The instances that join bytes of elements and in which nothing was
    /// changed: a run says what they are, from what these elements hold now.
    views: Views,
}

/// A number that was taken where others would do as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// Its field, by its place among those of the run, and which number for
    /// an array of numbers that is one field.
    pub field: usize,
    pub number: Option<usize>,
    pub is: i128,
    pub among: Among,
}

/// A size, a count or a position that is not what a file says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotSo {
    /// The field that it is of, by its place among those of the run.
    pub field: usize,
    pub of: Said,
    pub said: i128,
    pub is: i128,
}

/// What a size, a count or a position is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Said {
    Size,
    Count,
    Position,
    /// The condition of a field, which holds when it is there.
    Condition,
    /// What ends a list, which holds for its last element.
    End,
}

impl Said {
    /// Whether it is so or not, and no number.
    fn is_truth(self) -> bool {
        matches!(self, Said::Condition | Said::End)
    }
}

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Said::Size => "size",
            Said::Count => "number of elements",
            Said::Position => "position",
            Said::Condition => "condition",
            Said::End => "end of a list",
        })
    }
}

/// Why a file is not written. Each field is its place among those of the
/// run ([`Parsed::path`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// The field cannot be worth that.
    Value { field: usize, why: String },
    /// A file is not made from these values, for one of them: the names that
    /// lead to it, as [`Writer::find`] takes them.
    Given { path: String, why: String },
    /// Nothing says the value of this field, which was not given.
    Missing { field: usize },
    /// Something of a field has to be another number, and what says it
    /// cannot say that.
    Stuck {
        field: usize,
        said: Said,
        is: i128,
        wanted: i128,
        why: &'static str,
    },
    /// The field that says it is asked to be two things at once: it was
    /// changed by hand, or something else says what it is.
    Twice {
        field: usize,
        said: Said,
        by: usize,
        wanted: i128,
    },
    /// A field is there and its condition does not hold, or an element is the
    /// last and what ends its list does not: or the other way round.
    Untrue {
        /// The field, or what holds the one that is not there: nothing for
        /// the first structure.
        field: Option<usize>,
        number: Option<usize>,
        /// The name of the one that is not there.
        name: Option<String>,
        said: Said,
        holds: bool,
        /// The expression, and what it names is worth.
        expr: String,
        /// Why what it names does not follow, when nobody said it.
        why: Option<&'static str>,
    },
    /// What it has to be, by its relation, is not what it is said to be:
    /// by who gave it a value, or by the expressions that use it.
    Unlike {
        field: usize,
        number: Option<usize>,
        is_checksum: bool,
        is_given: bool,
        is: Put,
        wanted: Put,
    },
    /// Its bytes are also those of another field, which would change.
    Overlap { field: usize },
    /// Its bytes are made of others by what cannot be undone.
    Made { field: usize },
    /// It still moves after [`ROUNDS`].
    Endless,
    /// What the values do not say of the file is of other values.
    OtherRest,
    /// What the description says of the file is not all worked out: the
    /// steps that a file has ([`most_work`](crate::computed::most_work)) ran
    /// out at this field, as [`Refused::Untrue`] names one, or at none that
    /// is known. A file is held to all that is said of it, or it is not
    /// written.
    TooMuch {
        field: Option<usize>,
        number: Option<usize>,
        name: Option<String>,
    },
    /// The length that is given for the file ([`Rest::long`]) is not one that
    /// it can have, with the bytes that its values `made`: it is shorter, and
    /// nothing says which of them go, or it is longer than `most`, which is
    /// as far as the zeros that no value says may go. That is no further than
    /// `made` where no piece is given: nothing says what would follow.
    Length {
        given: usize,
        made: usize,
        most: usize,
    },
    /// The length that is given for the file is not that of what its values
    /// make with the pieces that are given for it in their places, which is
    /// `made`: one of them is not as long as what it stands for, so that they
    /// say how long the file is.
    Pieces { given: usize, made: usize },
}

/// A file that was made from its values.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub written: Written,
    /// The bytes that no value says and that are not given beside them: they
    /// are zeros.
    pub unsaid: Option<Unsaid>,
    /// What was given beside a value ([`Rest::left`]) and does not go with it
    /// any more: it is not in the file.
    pub dropped: Vec<Dropped>,
    /// The values that were given and that follow from others, each by its
    /// place in a walk ([`given::Together::walked`]).
    follow: HashSet<At>,
    /// The values that are not what their relation says, for an array which of
    /// its numbers, with what each is and should be.
    unheld: Vec<(At, Option<usize>, (String, String))>,
    /// Of a text, of which no field is said: those of its description.
    text: Option<Arc<text::Fields>>,
    /// Whether its bytes are those that its values make, and no others were
    /// put in them.
    is_whole: bool,
    /// How many bytes that no value says could still be made when its values
    /// had made it: what is put in it after them adds no more.
    room: usize,
}

/// Bytes that no value says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaid {
    pub count: usize,
    /// The structure that the first is in, by the names that lead to it, and
    /// where it is there: in the file for its first structure.
    pub path: String,
    pub at: usize,
}

/// What no value says of a structure or of a value, and that has no place in
/// what is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    /// The names that lead to it.
    pub path: String,
    /// Whether it is how a value that holds no others is written
    /// ([`Left::spelled`]), and not bytes of a structure.
    pub is_spelled: bool,
    pub why: String,
}

impl Dropped {
    /// Says it, by the name that what no value says is given under.
    pub fn told(&self, name: &str) -> String {
        let Dropped { path, why, .. } = self;
        let and = if path.is_empty() { "" } else { "." };
        match self.is_spelled {
            true => format!("{path}: {why} ({name}.written)"),
            false => format!("{path}{and}{name}: {why}"),
        }
    }
}

pub use same::Other;

impl Made {
    /// Whether the values of the file, once it is read, are those that it
    /// was made from: the first that is not. Those that follow from others
    /// and are not what was given are told apart.
    pub fn same(&self, data: &Put, read: Item<'_>) -> Result<Vec<Other>, Box<Other>> {
        if let Some(fields) = &self.text {
            return text::other(data, read, fields).map_or(Ok(Vec::new()), Err);
        }
        let given = given::Given::new(data).expect("values that a file was made from");
        let mut same = same::Same {
            given: &given,
            follow: given.placed(&self.follow),
            others: Vec::new(),
        };
        same.look(read)?;
        Ok(same.others)
    }

    /// Whether what is told of the relations that do not hold
    /// ([`Written::unheld`]) is what [`Writer::unheld`] finds once the file is
    /// read again: when the fields that are found in it are those that it was
    /// made with, and no byte was put in it since they were looked at.
    pub fn is_as_made(&self, parsed: &Parsed) -> bool {
        self.is_whole && self.written.fields == *parsed
    }
}

/// Why no file was made from values.
#[derive(Clone, Debug, PartialEq)]
pub struct Unmade {
    pub refused: Refused,
    /// The fields that it names, when they were all written.
    pub fields: Parsed,
}

impl Unmade {
    /// Before its fields are known.
    fn early(refused: Refused) -> Box<Unmade> {
        let fields = no_fields(0);
        Box::new(Unmade { refused, fields })
    }
}

/// Why a field whose bytes are read by a syntax is not written, nor anything
/// that is said of the tree that they write.
const UNDER_A_SYNTAX: &str = "a value under a syntax is not written yet";

/// A file of so many bytes, of which no field is said.
fn no_fields(end: usize) -> Parsed {
    Parsed {
        end,
        spans: Vec::new(),
        streams: Vec::new(),
    }
}

/// What writes the files of a description.
#[derive(Clone)]
pub struct Writer<'a> {
    library: &'a Library,
    lowered: &'a Lowered,
    known: Arc<Known>,
    kept: Arc<Kept>,
    /// The types of what it writes, when that is a text and nothing else.
    texts: Option<Arc<text::Types<'a>>>,
    /// Those that `process` names.
    functions: Functions,
    /// What makes the files, when it is not this.
    code: Option<&'a dyn code::Code>,
    /// Whether all that a file says of itself is worked out by the evaluator.
    by_evaluator: bool,
    /// Whether each text is written with each way tried in turn: see
    /// [`Writer::trying_all`].
    tries_all: bool,
}

/// Why a field has other bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    Hand,
    /// Something of this field says so.
    Rule(Of, Said),
    /// Its own relation says so.
    Relation,
}

#[derive(Clone, Default)]
struct Edit {
    to: Put,
    /// What asks for that: several do when each leaves a choice.
    asked: Vec<Asked>,
}

/// What asks for a value, and which others it would take as well.
#[derive(Clone)]
struct Asked {
    by: By,
    to: i128,
    among: Option<Among>,
}

impl Edit {
    /// One that takes no other value.
    fn new(to: Put, by: By) -> Edit {
        let mut edit = Edit::default();
        edit.takes(by, to, 0, None);
        edit
    }

    fn is_by_hand(&self) -> bool {
        self.is_by(By::Hand)
    }

    fn is_by(&self, by: By) -> bool {
        self.asked.iter().any(|one| one.by == by)
    }

    /// Takes another value, which is asked by `by`: a number that others
    /// take too, or the only one that asks.
    fn takes(&mut self, by: By, to: Put, number: i128, among: Option<Among>) {
        self.to = to;
        self.asked.retain(|one| one.by != by);
        let to = number;
        self.asked.push(Asked { by, to, among });
    }

    /// What asks for a value and does not take this one, but for `by`.
    fn against(&self, by: By, to: i128) -> Option<By> {
        let takes = |one: &Asked| one.among.is_some_and(|among| among.takes(one.to, to));
        let mut others = self.asked.iter().filter(|one| one.by != by);
        others.find(|one| !takes(one)).map(|one| one.by)
    }

    /// Which bits of the number are asked for, but for what is by `by`.
    fn held(&self, by: By) -> i128 {
        let others = self.asked.iter().filter(|one| one.by != by);
        let held = others.map(|one| match one.among {
            None => ALL,
            Some(Among::Bits(mask)) => mask,
            Some(Among::To(_) | Among::Any) => 0,
        });
        held.fold(0, |all, one| all | one)
    }
}

/// The bytes of a file, and the fields that a run finds in it.
type File = (Vec<u8>, Parsed);

/// What is told of a file once all that follows is in it.
struct Settled {
    /// The file: nothing when it is as it was.
    file: Option<File>,
    /// As in [`Written`].
    followed: Vec<usize>,
    chosen: Vec<Chosen>,
    unheld: Vec<Unheld>,
    not_so: Vec<NotSo>,
    views: Views,
}

impl Settled {
    /// The file that was written, where it is this one when it is as it was.
    fn written(self, was: impl FnOnce() -> File) -> Written {
        let (bytes, fields) = self.file.unwrap_or_else(was);
        Written {
            bytes,
            fields,
            followed: self.followed,
            chosen: self.chosen,
            unheld: self.unheld,
            not_so: self.not_so,
            recoded: Vec::new(),
            views: self.views,
        }
    }
}

/// How many elements a list whose elements say a number together gets at most
/// ([`ROUNDS`] is for all the lists of a file): as many as a number of 128
/// bits takes, at 7 bits each.
const LONGER: usize = 18;

/// Why what follows from a change is not there.
enum Stop {
    Refused(Refused),
    /// Nothing says what nobody gave, in these fields when they are not those
    /// that were read.
    Unsaid(Box<(Refused, Option<Parsed>)>),
    /// The elements of a list say a number together, and one greater than
    /// the greatest that they hold is asked for.
    Short {
        list: usize,
        most: i128,
        why: Box<Refused>,
    },
}

impl From<Refused> for Stop {
    fn from(refused: Refused) -> Stop {
        Stop::Refused(refused)
    }
}

/// What nobody gave of a file that is made, by its place among its fields.
#[derive(Clone, Default)]
struct Free {
    /// Those that hold a value.
    fields: Vec<usize>,
    lists: Vec<usize>,
}

impl Free {
    fn moved(&mut self, moved: &Moved) {
        moved.fields(&mut self.fields);
        moved.fields(&mut self.lists);
    }
}

/// What was not so in a file before it changed.
#[derive(Clone)]
struct Was {
    wrong: HashSet<(Of, Said)>,
    /// Which relations are left as they are.
    stays: Stays,
    /// Those that did not hold: nothing for a file that is made.
    not_held: Option<Vec<(Unheld, Worked)>>,
    /// Whether others came or went since.
    is_other: bool,
    /// The fields in which others came or went.
    swapped: Vec<usize>,
}

impl Was {
    fn moved(self, moved: &Moved) -> Was {
        let wrong = self.wrong.into_iter();
        let wrong = wrong.filter_map(|(of, said)| Some((moved.of(of)?, said)));
        let not_held = self.not_held.map(|all| {
            let all = all.into_iter().filter_map(|(one, worked)| {
                let field = moved.to(one.field)?;
                Some((Unheld { field, ..one }, worked))
            });
            all.collect()
        });
        Was {
            wrong: wrong.collect(),
            stays: self.stays.moved(moved),
            not_held,
            is_other: true,
            swapped: (self.swapped.into_iter())
                .filter_map(|field| moved.to(field))
                .collect(),
        }
    }

    /// Those of what came that are known not to hold there either.
    fn knows(&mut self, all: Vec<(Unheld, Worked)>) {
        if let Some(not_held) = &mut self.not_held {
            not_held.extend(all);
            self.stays = Stays::before(not_held);
        }
    }
}

/// Why nothing says one of several numbers.
const SEVERAL: &str = "several numbers would say it";

/// The number that each field is said to be, with what else it could be:
/// nothing when it is the only one.
type Choices = HashMap<Leaf, Option<(i128, Among)>>;

/// Something of a field that an expression says.
struct Rule<'a> {
    of: Of,
    said: Said,
    expr: &'a Expr,
    /// Where the expression stands.
    at: Place,
    /// What the expression is worth: one when it holds, and else zero.
    is: i128,
    /// What it has to be worth.
    wanted: i128,
    /// Whether it has to be so. The size that is said of a number is not
    /// looked at when it is read: it is what the number takes when nothing
    /// else says what it is.
    must: bool,
    /// Whether it only tells what a number is that nothing else says: that of
    /// an instance that is not there, which may be one that nothing asks for.
    is_only_told: bool,
}

impl Rule<'_> {
    fn is_wrong(&self) -> bool {
        self.is != self.wanted
    }

    /// The field that it is of, or what holds it when it is not there.
    fn field(&self) -> Option<usize> {
        field_of(self.of)
    }
}

impl<'a> Writer<'a> {
    /// `given` is what the parameters of the first type are given
    /// ([`Given::values`](crate::lower::Given::values)).
    pub fn new(library: &'a Library, lowered: &'a Lowered, given: Vec<Value>) -> Writer<'a> {
        let kept = Arc::new(Kept::new(library, lowered, given));
        Writer::keeping(library, lowered, kept)
    }

    /// The same, for who writes many files: `kept` is of this library and of
    /// this lowering.
    pub fn keeping(library: &'a Library, lowered: &'a Lowered, kept: Arc<Kept>) -> Writer<'a> {
        Writer {
            library,
            lowered,
            // Whether it is a text is known of the description; the types
            // of a text are made for each writer. They are those of the
            // library as given: no field of a text is under a syntax, and
            // the lowering leaves each type its number.
            texts: match kept.is_text(kept.known.library(library)) {
                true => text::of_text(library).map(Arc::new),
                false => None,
            },
            known: Arc::clone(&kept.known),
            kept,
            functions: Functions::new(),
            code: None,
            by_evaluator: false,
            tries_all: false,
        }
    }

    /// The same, with all that a file says of itself worked out by the
    /// evaluator, and not by what is made ready of the description: what is
    /// written and what is told are the same, and take longer.
    pub fn by_evaluator(self) -> Writer<'a> {
        Writer {
            by_evaluator: true,
            ..self
        }
    }

    /// The library as the fields of the file are read from it
    /// ([`Known::library`]).
    fn library(&self) -> &Library {
        self.known.library(self.library)
    }

    /// Whether the files are texts, and nothing else.
    pub fn is_text(&self) -> bool {
        self.texts.is_some()
    }

    /// The same, whose texts are all written piece by piece, with each way
    /// tried in turn: those that are a file, and those within one. That is
    /// the reference: the quicker way that is taken first gives the same text.
    pub fn trying_all(self) -> Writer<'a> {
        let texts = text::of_text(self.library).map(|types| Arc::new(types.printed()));
        Writer {
            texts,
            tries_all: true,
            ..self
        }
    }

    /// The types of `library`, that the fields of a file are read from, for
    /// the texts within it.
    fn types<'l>(&self, library: &'l Library) -> text::Types<'l> {
        let types = text::Types::new(library);
        match self.tries_all {
            true => types.printed(),
            false => types,
        }
    }

    /// The same, whose files are made from their values by code
    /// ([`Writer::make`]).
    pub fn with_code(self, code: &'a dyn code::Code) -> Writer<'a> {
        let code = Some(code);
        Writer { code, ..self }
    }

    /// The same, with the functions that `process` names: one that says its
    /// way back ([`Function::encode`]) has what it decodes written.
    ///
    /// [`Function::encode`]: crate::plan::Function::encode
    pub fn with_functions(self, functions: &Functions) -> Writer<'a> {
        let functions = functions.clone();
        Writer { functions, ..self }
    }

    /// Refuses to write a file that holds a text read by a syntax that a layer
    /// says ([`Codec::Json`](crate::model::Codec::Json)), by the first field
    /// that is one. What stands there and what is said of its tree is not
    /// written yet, and neither is what is around it: nothing would say
    /// whether it is still what it was.
    pub fn writes(&self, parsed: &Parsed) -> Result<(), Box<Unmade>> {
        let names = &self.lowered.plan.fields;
        let is = |span: &Span| {
            let name = names.get(span.field as usize);
            name.is_some_and(|name| trees::is_in_a_text(name))
        };
        let Some(inside) = parsed.spans.iter().position(is) else {
            return Ok(());
        };
        // It is held by the last one that is open there.
        let holds = |field: &usize| parsed.spans[*field].inside as usize >= inside - field;
        let field = (0..inside).rev().find(holds).unwrap_or(inside);
        let why = UNDER_A_SYNTAX.into();
        let (refused, fields) = (Refused::Value { field, why }, parsed.clone());
        Err(Box::new(Unmade { refused, fields }))
    }

    /// The file with these changes, and with what follows from them.
    pub fn write(
        &self,
        input: &[u8],
        parsed: &Parsed,
        changes: &[Change],
    ) -> Result<Written, Box<Unmade>> {
        let mut edits = BTreeMap::new();
        for Change { field, number, to } in changes {
            edits.insert((*field, *number), Edit::new(to.clone(), By::Hand));
        }
        let was = self.was(input, parsed)?;
        let none = Free::default();
        let settled = self.settled((input, parsed), edits, true, was, (&|_| false, &none));
        let (settled, moves) = settled?;
        let mut written = settled.written(|| (input.to_vec(), parsed.clone()));
        // What reads bytes that changed is another too.
        let to = |field: usize| (moves.iter()).try_fold(field, |field, moved| moved.to(field));
        let known = changes.iter().filter_map(|one| to(one.field));
        let known = known.chain(written.followed.iter().copied()).collect();
        let others = self.others((input, parsed), to, &known, &written);
        written.followed.extend(others);
        written.followed.sort_unstable();
        written.recoded = self.recoded((input, parsed), to, &written);
        Ok(written)
    }

    /// What this says of a file as it is and is not so: it is no business of
    /// a change. A file of which that cannot all be worked out is refused, and
    /// so is one that is not written yet ([`Writer::writes`]).
    fn was(&self, input: &[u8], parsed: &Parsed) -> Result<Was, Box<Unmade>> {
        self.writes(parsed)?;
        let seen = self.seen((input, parsed), Looked::ALL);
        let wrong = seen.wrong().iter().map(|one| (one.of, one.said));
        let wrong = wrong.collect();
        let not_held = seen.not_held().1;
        // A relation that is not worked out for want of steps is not one
        // that did not hold.
        whole(&seen).map_err(|refused| {
            let fields = parsed.clone();
            Box::new(Unmade { refused, fields })
        })?;
        Ok(Was {
            wrong,
            stays: Stays::before(&not_held),
            not_held: Some(not_held),
            is_other: false,
            swapped: Vec::new(),
        })
    }

    /// A file made from its values, as those that a file gives: a structure
    /// is a map of its fields, by their names. What is not given and follows
    /// from the rest, a size, a number of elements, a position, a field that
    /// is always the same, is worked out. So is a size, a number or a
    /// position that is given and is not so: it is among those that
    /// followed. A value that the description computes is not looked at.
    ///
    /// Who writes the file reads it again first: its values are to be those
    /// that were given ([`Made::same`]).
    ///
    /// With what they do not say of a file ([`Writer::rest`]), it is that
    /// file. A length that is said there and that the file does not have is
    /// refused ([`Refused::Length`]), with or without the bytes that go by
    /// their place.
    pub fn make(&self, data: &Put, rest: Option<&Rest>) -> Result<Made, Box<Unmade>> {
        let mut made = self.made(data, rest, false)?;
        let Some(rest) = rest else {
            return Ok(made);
        };
        let file = rest.put_in(made.written.bytes, made.room);
        made.written.bytes = file.map_err(Unmade::early)?;
        if rest.other.is_some() {
            made.unsaid = None;
            made.is_whole = false;
        }
        Ok(made)
    }

    /// What the values of a file that was read do not say of it: `data` is
    /// what it is worth, as [`Writer::make`] takes it.
    pub fn rest(&self, input: &[u8], parsed: &Parsed, data: &Put) -> Result<Rest, Box<Unmade>> {
        let keys = self.keys_of(input, parsed);
        let mut encoded: Vec<(Hash, Vec<u8>)> = Vec::new();
        for (index, key) in keys.into_iter().enumerate() {
            let Some((field, undo)) = key else {
                continue;
            };
            // No bytes decode to what an instance joins.
            if joined::is_joined(&undo) {
                continue;
            }
            let (from, at) = layout::read_from(parsed, index);
            let read = &layout::bytes_of(input, parsed, from)[at];
            let bytes = &parsed.streams[index].bytes;
            let is_said = match undo.encode(&[], &[], Some(bytes), &self.functions, field) {
                Ok(again) => again.as_deref() == Some(read),
                Err(_) => false,
            };
            let of = undo.key(bytes);
            if !is_said && !encoded.iter().any(|(one, _)| *one == of) {
                encoded.push((of, read.to_vec()));
            }
        }
        let left = match self.is_text() {
            true => Left::default(),
            false => make::left(self, data, &encoded, (input, parsed)).map_err(Unmade::early)?,
        };
        let mut rest = Rest {
            long: Some(input.len()),
            encoded,
            left,
            other: None,
        };
        let made = self.made(data, Some(&rest), true)?;
        if !made.unheld.is_empty()
            && let Some(given) = Given::new(data)
        {
            for (at, number, unheld) in made.unheld {
                let steps: Vec<usize> = given.steps(at).into_iter().chain(number).collect();
                rest.left.at(&steps).unheld = Some(unheld);
            }
        }
        let made = made.written.bytes;
        if made != input {
            let pieces = match self.is_text() {
                true => rest::of_text(self.lowered, &made, input, parsed),
                false => rest::others(&made, input),
            };
            rest.other = Some((Hash::of(&made), pieces));
        }
        Ok(rest)
    }

    /// The file as its values and what is beside them make it, before what
    /// goes by its place in it. `as_is`: what does not hold stays so.
    fn made(&self, data: &Put, rest: Option<&Rest>, as_is: bool) -> Result<Made, Box<Unmade>> {
        if let Some(types) = &self.texts {
            // What goes with the values goes with them once they are printed.
            let printed = rest.map(|_| text::printed(data));
            let data = printed.as_ref().unwrap_or(data);
            let bytes = text::write(types, data).map_err(Unmade::early)?;
            return Ok(Made {
                written: Written {
                    unheld: Vec::new(),
                    not_so: Vec::new(),
                    fields: no_fields(bytes.len()),
                    bytes,
                    followed: Vec::new(),
                    chosen: Vec::new(),
                    recoded: Vec::new(),
                    views: Views::default(),
                },
                unsaid: None,
                dropped: Vec::new(),
                follow: HashSet::new(),
                unheld: Vec::new(),
                text: Some(Arc::clone(types.fields())),
                is_whole: true,
                room: make::ROOM,
            });
        }
        let code = self.code.filter(|_| !as_is);
        let made = make::make(self, code, data, rest).map_err(Unmade::early)?;
        let kept = |field: usize| made.given[field].is_some();
        let stays = match rest {
            _ if as_is => Stays::All,
            Some(rest) if self.library().has_relations() => {
                let unheld = given_unheld(data, &rest.left, &made.given);
                self.known((&made.bytes, &made.fields), &unheld)
            }
            _ => Stays::Known(HashMap::new()),
        };
        let was = Was {
            wrong: HashSet::new(),
            stays,
            not_held: None,
            is_other: false,
            swapped: Vec::new(),
        };
        let free = Free {
            fields: made.free,
            lists: made.lists,
        };
        let file = (&made.bytes[..], &made.fields);
        let settle = |must| self.settled(file, BTreeMap::new(), must, was.clone(), (&kept, &free));
        let (settled, moves) = settle(true).or_else(|_| settle(false))?;
        let mut given = made.given;
        for moved in &moves {
            moved.given(&mut given);
        }
        let written = settled.written(|| (made.bytes, made.fields));
        let unheld = written.unheld.iter().filter_map(|one| {
            let told = |put: &Result<Put, String>| Some(sums::said(put.as_ref().ok()?));
            let both = (told(&one.is)?, told(&one.wanted)?);
            Some((given[one.field]?, one.number, both))
        });
        let unheld: Vec<_> = unheld.collect();
        let followed = written.followed.iter().filter_map(|field| given[*field]);
        let follow = made.computed.into_iter().chain(followed);
        let follow = follow.map(|at| made.together.walked(at)).collect();
        Ok(Made {
            written,
            unsaid: made.unsaid,
            dropped: made.dropped,
            follow,
            unheld: match as_is {
                true => unheld,
                false => Vec::new(),
            },
            text: None,
            is_whole: true,
            room: made.room,
        })
    }

    /// Refuses the first of these fields that nothing in the file says, or
    /// nothing that `must` be so. One that several numbers fit was chosen.
    /// Of a list that was not given, its elements say a number together.
    fn said(
        &self,
        Free { fields, lists }: &Free,
        seen: &Seen<'_>,
        chosen: &mut Vec<Chosen>,
        must: bool,
    ) -> Result<(), Refused> {
        if fields.is_empty() {
            return Ok(());
        }
        let parsed = seen.file.1;
        if !lists.is_empty() {
            let numbers = numbers(seen, must);
            let is_said = |list: &&usize| {
                let inside = **list..=**list + parsed.spans[**list].inside as usize;
                numbers.iter().any(|(field, _)| inside.contains(field))
            };
            if let Some(list) = lists.iter().find(|list| !is_said(list)) {
                return Err(Refused::Missing { field: *list });
            }
        }
        let mut said = choices(seen, must);
        let related = sums::related(seen, fields)?;
        said.extend(related.into_iter().map(|field| ((field, None), None)));
        let free: HashSet<Leaf> = fields.iter().map(|field| (*field, None)).collect();
        let leaves = fields.iter().map(|field| (*field, None));
        if let Some((field, _)) = leaves.clone().find(|leaf| !said.contains_key(leaf)) {
            return Err(Refused::Missing { field });
        }
        chosen.retain(|one| !free.contains(&(one.field, one.number)));
        chosen.extend(self.chosen(parsed, &said, leaves));
        chosen.sort_by_key(|one| (one.field, one.number));
        Ok(())
    }

    /// Those of some fields that could be other numbers.
    fn chosen(
        &self,
        fields: &Parsed,
        choices: &Choices,
        of: impl Iterator<Item = Leaf>,
    ) -> Vec<Chosen> {
        let chosen = of.filter_map(|(field, number)| {
            let (is, among) = (*choices.get(&(field, number))?)?;
            let reading = &self.lowered.fields[fields.spans[field].field as usize];
            let is_only = match among {
                Among::Bits(mask) => {
                    leaf::width(reading).is_some_and(|bits| mask | -1 << bits == -1)
                }
                Among::To(last) => last == is,
                Among::Any => false,
            };
            (!is_only).then_some(Chosen {
                field,
                number,
                is,
                among,
            })
        });
        chosen.collect()
    }

    /// The file with these edits and with what follows from them, and how the
    /// places of its fields moved: a list whose elements say a number
    /// together has as many as it takes.
    fn settled(
        &self,
        (input, parsed): (&[u8], &Parsed),
        mut edits: BTreeMap<Leaf, Edit>,
        must: bool,
        mut was: Was,
        (kept, free): (&dyn Fn(usize) -> bool, &Free),
    ) -> Result<(Settled, Vec<Moved>), Box<Unmade>> {
        let mut free = Cow::Borrowed(free);
        let mut grown: Option<File> = None;
        let mut moves: Vec<Moved> = Vec::new();
        // The last list that grew, how many elements it got, and the greatest
        // number that its elements held.
        let mut last: Option<(usize, usize, i128)> = None;
        loop {
            let file = grown.as_ref();
            let (input, parsed) = file.map_or((input, parsed), |(input, parsed)| (input, parsed));
            let is_kept = |field: usize| {
                let mut before = moves.iter().rev();
                let was = before.try_fold(field, |field, moved| moved.from(field));
                was.is_some_and(kept)
            };
            let unmade = |refused| {
                let fields = parsed.clone();
                Box::new(Unmade { refused, fields })
            };
            let (list, most, why) =
                match self.settle((input, parsed), &edits, must, &was, (&is_kept, &free)) {
                    Ok(mut settled) => {
                        let new = moves.iter().enumerate().map(|(nth, moved)| {
                            let after = moves[nth + 1..].iter();
                            after.fold(moved.at, |field, moved| moved.to(field).unwrap_or(field))
                        });
                        settled.followed.extend(new);
                        settled.followed.sort_unstable();
                        settled.followed.dedup();
                        settled.file = settled.file.or(grown);
                        return Ok((settled, moves));
                    }
                    Err(Stop::Refused(why)) => return Err(unmade(why)),
                    Err(Stop::Unsaid(why)) => {
                        let (refused, fields) = *why;
                        let fields = fields.unwrap_or_else(|| parsed.clone());
                        return Err(Box::new(Unmade { refused, fields }));
                    }
                    Err(Stop::Short { list, most, why }) => (list, most, *why),
                };
            let more = match last {
                Some((of, more, held)) if of == list => {
                    if more == LONGER || most <= held {
                        return Err(unmade(why));
                    }
                    more + 1
                }
                _ => 1,
            };
            if moves.len() == ROUNDS {
                return Err(unmade(why));
            }
            last = Some((list, more, most));
            let Some(next) = self.longer(input, parsed, list).map_err(unmade)? else {
                return Err(unmade(why));
            };
            let (file, moved) = next;
            edits = moved.leaves(edits);
            was = was.moved(&moved);
            free.to_mut().moved(&moved);
            grown = Some(file);
            moves.push(moved);
        }
    }

    /// Changes what says a size, a number of elements or a position that is
    /// not so any more, until all is. `must`: only what has to be so is
    /// looked at. A field that is `kept` changes when nothing else can, and
    /// what nobody gave is to be said by something.
    fn settle(
        &self,
        file: (&[u8], &Parsed),
        edits: &BTreeMap<Leaf, Edit>,
        must: bool,
        was: &Was,
        (kept, free): (&dyn Fn(usize) -> bool, &Free),
    ) -> Result<Settled, Stop> {
        let (input, parsed) = file;
        let mut edits = edits.clone();
        let mut keys = Vec::new();
        // The last field that its relation changed.
        let mut related = None;
        // The file, once it is another.
        let mut now: Option<File> = None;
        let mut rounds = 0;
        while rounds < ROUNDS {
            let of = match &now {
                Some((bytes, fields)) => (&bytes[..], fields),
                None => file,
            };
            let seen = self.seen(of, Looked::ALL);
            let new = self.keys(parsed, &seen);
            // A key that is not worked out is not one that there is none of.
            whole(&seen)?;
            let is_same = now.is_none() || new == keys;
            keys = new;
            // The first look is at what is changed: nothing may have to be.
            if now.is_some() || (edits.is_empty() && self.is_encoded(input, parsed, &keys)?) {
                rounds += 1;
                let views = self.views(parsed, &edits, &was.swapped);
                let is_asked = |one: &&Rule| {
                    let is_known = || was.wrong.contains(&(one.of, one.said));
                    let is_free = one.is_only_told || views.say(parsed, one.of);
                    !is_free && (one.must || !must) && !is_known()
                };
                let is_right = !seen.wrong().iter().any(|one| is_asked(&one));
                if !is_right {
                    let rules: Vec<&Rule> = seen.rules().iter().filter(is_asked).collect();
                    // What follows goes by all of them, and by how each is
                    // turned round: one that is not, for want of steps, is
                    // not one that cannot be.
                    whole(&seen)?;
                    let followed = self.follow((input, parsed), &seen, &rules, &mut edits, kept);
                    whole(&seen)?;
                    followed?;
                }
                let is_same = is_same && is_right;
                // So it is with what a relation asks for.
                let moved = self.relate(&seen, was, is_same, &mut edits);
                whole(&seen)?;
                related = moved?;
                if is_same && related.is_none() {
                    let mut told = self.told((input, parsed), &edits, &seen, was, must);
                    let said = self.said(free, &seen, &mut told.chosen, must);
                    // So does what is settled, with what is told of it.
                    let known = whole(&seen);
                    drop(seen);
                    known?;
                    if let Err(why) = said {
                        let fields = now.map(|(_, fields)| fields);
                        return Err(Stop::Unsaid(Box::new((why, fields))));
                    }
                    return Ok(Settled { file: now, ..told });
                }
            }
            drop(seen);
            now = Some(self.laid_out(input, parsed, &edits, &keys)?);
        }
        Err(Stop::Refused(match related {
            Some(field) => Refused::Value {
                field,
                why: "what it has to be never settles".into(),
            },
            None => Refused::Endless,
        }))
    }

    /// What is told of a file once it is settled: `edits` changed the file
    /// that was read, and `seen` is what it is now.
    fn told(
        &self,
        (input, parsed): (&[u8], &Parsed),
        edits: &BTreeMap<Leaf, Edit>,
        seen: &Seen<'_>,
        was: &Was,
        must: bool,
    ) -> Settled {
        let (bytes, fields) = seen.file;
        let mut followed: Vec<usize> = edits
            .iter()
            .filter(|(_, edit)| !edit.is_by_hand())
            .map(|((field, _), _)| *field)
            .collect();
        // One may have come back to what it was.
        followed.dedup();
        followed.retain(|&field| {
            let old = parsed.bytes(input, &parsed.spans[field]);
            old != fields.bytes(bytes, &fields.spans[field])
        });
        // The other bits of one are those that were there.
        let is_open = |edit: &Edit| {
            let mut all = edit.asked.iter().map(|one| one.among);
            all.all(|among| matches!(among, Some(Among::To(_))))
        };
        let open = edits
            .iter()
            .filter(|(leaf, edit)| followed.binary_search(&leaf.0).is_ok() && is_open(edit));
        let mut open = open.map(|(leaf, _)| *leaf).peekable();
        let chosen = match open.peek() {
            Some(_) => self.chosen(fields, &choices(seen, must), open),
            None => Vec::new(),
        };
        let unheld = match &was.not_held {
            None => seen.not_held().1,
            Some(not_held) => not_held.clone(),
        };
        let views = self.views(parsed, edits, &was.swapped);
        let is_read = |rule: &&Rule| !views.say(parsed, rule.of);
        let not_so = seen.wrong().iter().filter(is_read).filter_map(|rule| {
            Some(NotSo {
                field: rule.field().filter(|_| !rule.said.is_truth())?,
                of: rule.said,
                said: rule.is,
                is: rule.wanted,
            })
        });
        Settled {
            file: None,
            followed,
            chosen,
            unheld: unheld.into_iter().map(|(unheld, _)| unheld).collect(),
            not_so: not_so.collect(),
            views,
        }
    }

    /// Whether what an engine found in a file that was written is what it had
    /// to be: nothing when it is, and else the first field that is not, or
    /// the one after the last.
    ///
    /// A number that the description works out may be another, and so may
    /// what an instance joins when nothing was changed in it.
    pub fn differs(&self, written: &Written, found: &Parsed) -> Option<usize> {
        let (fields, views) = (&written.fields, &written.views);
        let written = Compared::new(fields, &views.made);
        let read = Compared::new(found, &self.made_in(found, &views.fields));
        // The last two streams of joined bytes that were found to be the same.
        let mut alike = None;
        let mut same = |one: &Span, other: &Span| {
            let reading = self.lowered.fields.get(one.field as usize);
            let reading = reading.map(|field| &field.reading);
            if one.field != other.field
                || matches!(reading, Some(Reading::Worth(_) | Reading::LeftOut(_)))
            {
                return one.field == other.field;
            }
            let is_end = || written.place(one.end) == read.place(other.end);
            if written.place(one.start) != read.place(other.start) || one.inside == 0 && !is_end() {
                return false;
            }
            match (written.joined(one), read.joined(other)) {
                (None, None) => true,
                (Some((one, _)), Some((other, _))) if alike == Some((one, other)) => true,
                (Some((one, bytes)), Some((other, others))) => {
                    alike = Some((one, other));
                    bytes == others
                }
                _ => false,
            }
        };
        // What holds others differs when one of these does: that one is
        // told.
        let holds = |one: &Span, other: &Span| {
            one.inside == other.inside && written.place(one.end) == read.place(other.end)
        };
        let pairs = || {
            let pairs = fields.spans.iter().zip(&found.spans).enumerate();
            pairs.filter(|(field, _)| views.around(fields, *field).is_none())
        };
        let first = pairs().find(|(_, (one, other))| !same(one, other));
        let first = first.or_else(|| {
            pairs().find(|(_, (one, other))| !holds(one, other) && !self.is_number(one))
        });
        if let Some((field, _)) = first {
            return Some(field);
        }
        let all = fields.spans.len() == found.spans.len()
            && fields.end == found.end
            && written.decoded().eq(read.decoded());
        (!all).then(|| fields.spans.len().min(found.spans.len()))
    }

    /// The field at the end of a path of names and places, as
    /// `chunks[2].body.width`, and which of its numbers for an array of
    /// numbers that is one field. A place counts from the end when it is
    /// negative. It says how far it went when there is none.
    pub fn find(&self, parsed: &Parsed, path: &str) -> Result<(usize, Option<usize>), String> {
        let held = |from: usize, end: usize| {
            let mut next = from;
            std::iter::from_fn(move || {
                let index = Some(next).filter(|index| *index < end)?;
                next = index + 1 + parsed.spans[index].inside as usize;
                Some(index)
            })
        };
        let field = |index: usize| &self.lowered.fields[parsed.spans[index].field as usize];
        let mut at: Option<usize> = None;
        let inside = |at: Option<usize>| match at {
            Some(index) => held(index + 1, index + 1 + parsed.spans[index].inside as usize),
            None => held(0, parsed.spans.len()),
        };
        let mut went = String::new();
        for step in steps(path)? {
            let found = match step {
                Step::Name(name) => {
                    let is = |index: &usize| {
                        let field = field(*index);
                        field.name == name && !matches!(field.reading, Reading::LeftOut(_))
                    };
                    match at.map(|at| &field(at).reading) {
                        None | Some(Reading::Structure) => inside(at).find(is),
                        _ => None,
                    }
                }
                Step::Place(place) => {
                    let Some(array) = at else {
                        return Err("a path starts with a name".into());
                    };
                    let reading = &field(array).reading;
                    let count = match reading {
                        Reading::Array => inside(at).count(),
                        Reading::Column { of, .. } => {
                            let span = &parsed.spans[array];
                            (span.end - span.start) as usize / of.size()
                        }
                        _ => 0,
                    };
                    let nth = match place < 0 {
                        true => count.checked_sub(place.unsigned_abs()),
                        false => Some(place as usize).filter(|nth| *nth < count),
                    };
                    match (nth, reading) {
                        (Some(nth), Reading::Column { .. }) => {
                            let end = format!("{went}{step}");
                            return match end == path {
                                true => Ok((array, Some(nth))),
                                false => Err(format!("{end} holds nothing")),
                            };
                        }
                        (Some(nth), _) => inside(at).nth(nth),
                        (None, _) => None,
                    }
                }
            };
            let Some(found) = found else {
                let of = if went.is_empty() { "the file" } else { &went };
                return Err(format!("{of} has no {step}"));
            };
            at = Some(found);
            went += &match (went.is_empty(), &step) {
                (false, Step::Name(_)) => format!(".{step}"),
                _ => step.to_string(),
            };
        }
        at.map(|at| (at, None)).ok_or("no path".into())
    }

    /// Changes what has to change for each thing that is wrong to be right.
    fn follow<'v>(
        &self,
        (input, parsed): (&[u8], &Parsed),
        seen: &Seen<'v>,
        rules: &[&Rule<'v>],
        edits: &mut BTreeMap<Leaf, Edit>,
        kept: &dyn Fn(usize) -> bool,
    ) -> Result<(), Stop> {
        let values = &seen.values;
        // The fields that what is right as it is depends on, once a choice
        // asks for them.
        let held = OnceCell::new();
        let holds = |field: Leaf| {
            let held = held.get_or_init(|| {
                let right = rules.iter().filter(|rule| !rule.is_wrong());
                let fields = right.filter_map(|rule| {
                    let turned = turn(values, rule, &|_| 0, true).ways;
                    seen.asked(rule.of);
                    match &turned.ok()?[..] {
                        [only] => Some(only.iter().map(|one| one.leaf).collect::<Vec<_>>()),
                        _ => None,
                    }
                });
                fields.flatten().collect::<HashSet<Leaf>>()
            });
            held.contains(&field)
        };
        // The list whose elements say too small a number together.
        let list = |short: Short| {
            let has = |at: usize| at + parsed.spans[at].inside as usize >= short.field;
            let reads = seen.reads();
            let before = reads.partition_point(|one| one.index < short.field);
            let mut lists = reads[..before].iter().rev();
            let list = lists.find(|one| one.read.array && has(one.index))?;
            let repeat = &list.read.attr().repeat;
            let is_open = matches!(repeat, Some(Repeat::Until(_))) && !kept(list.index);
            is_open.then_some((list.index, short.most))
        };
        let mut stuck = None;
        let mut short = None;
        let mut moved = false;
        for &one in rules.iter().filter(|rule| rule.is_wrong()) {
            let by = By::Rule(one.of, one.said);
            let is_truth = one.said.is_truth();
            let edited = |edits: &BTreeMap<Leaf, Edit>, field: Leaf, to: i128| {
                edits.get(&field).and_then(|edit| edit.against(by, to))
            };
            let held = |field| edits.get(&field).map_or(0, |edit: &Edit| edit.held(by));
            let turned = turn(
                values,
                one,
                &|field| if kept(field.0) { ALL } else { held(field) },
                false,
            );
            let (rounds, lacks) = (turned.rounds, turned.short);
            let turned = turned.ways.or_else(|why| match is_truth {
                // One that is given is not what was meant to be so.
                true => Err(why),
                false => turn(values, one, &held, false).ways,
            });
            seen.asked(one.of);
            let free = |way: &&Numbers| !way.iter().any(|one| holds(one.leaf));
            let padding = |edits: &mut BTreeMap<Leaf, Edit>| {
                let field = one.field().filter(|field| !kept(*field));
                let long = field.and_then(|field| {
                    let long = self.padding(input, parsed, (one, field), edits)?;
                    Some((field, Edit::new(Put::Bytes(long), by)))
                });
                long.map(|(field, edit)| edits.insert((field, None), edit))
                    .is_some()
            };
            if rounds && padding(edits) {
                moved = true;
                continue;
            }
            let chosen = match turned.as_ref().map(|ways| &ways[..]) {
                Ok([only]) => Ok(only),
                Ok(ways) => {
                    let mut free = ways.iter().filter(free);
                    match (free.next(), free.next()) {
                        (Some(only), None) => Ok(only),
                        _ => Err("several fields say it together"),
                    }
                }
                Err(Unturned::Fixed) => Err("no field of the file says it"),
                Err(Unturned::OneWay) => Err("what says it cannot say that"),
                Err(Unturned::Several) => Err(SEVERAL),
            };
            // One of several was meant to say it, and none was given.
            let among = chosen.err().filter(|_| {
                let is_open = |why: &Unturned| *why == Unturned::Several;
                turned.as_ref().map_or_else(is_open, |_| true)
            });
            let is_against = |one: &Becomes| edited(edits, one.leaf, one.to).is_some();
            let why = match chosen {
                Ok(way) if way.iter().any(is_against) => "what says it cannot say that",
                Ok(way) => {
                    for Becomes {
                        leaf,
                        to: number,
                        base,
                        among,
                    } in way
                    {
                        let to = match base {
                            Some(base) => self.digits(input, parsed, *leaf, *number, *base),
                            None => Put::Int(*number),
                        };
                        let edit = edits.entry(*leaf).or_default();
                        moved |= edit.to != to;
                        edit.takes(by, to, *number, *among);
                    }
                    continue;
                }
                Err(why) => why,
            };
            // The same, were every field free: one that is not is why.
            let asked = turn(values, one, &|_| 0, false).ways;
            seen.asked(one.of);
            let why = match asked {
                Err(Unturned::Several) => SEVERAL,
                _ => why,
            };
            let mut asked = asked.into_iter().flatten().flatten();
            let taken = asked.find_map(|one| {
                let by = edited(edits, one.leaf, one.to)?;
                Some((one.leaf, one.to, by))
            });
            if let Some((field, wanted, of)) = taken {
                let wrong_too = |at, said| {
                    let mut all = rules.iter().filter(|rule| rule.is_wrong());
                    all.any(|rule| (rule.of, rule.said) == (at, said))
                };
                match of {
                    // What asked first asks for something else now.
                    By::Rule(at, said) if wrong_too(at, said) => continue,
                    _ if is_truth => return Err(untrue(values, one, among).into()),
                    _ => {
                        return Err(Stop::Refused(Refused::Twice {
                            field: field.0,
                            said: one.said,
                            by: one.field().unwrap_or_default(),
                            wanted,
                        }));
                    }
                }
            }
            if padding(edits) {
                moved = true;
                continue;
            }
            short = short.or_else(|| list(lacks?));
            stuck.get_or_insert_with(|| match one.field() {
                Some(field) if !is_truth => Refused::Stuck {
                    field,
                    said: one.said,
                    is: one.is,
                    wanted: one.wanted,
                    why,
                },
                _ => untrue(values, one, among),
            });
        }
        match (stuck, short) {
            (Some(why), Some((list, most))) if !moved => Err(Stop::Short {
                list,
                most,
                why: Box::new(why),
            }),
            (Some(why), None) if !moved => Err(Stop::Refused(why)),
            _ => Ok(()),
        }
    }

    /// A number in digits, in the place of those that say it in the file.
    fn digits(&self, input: &[u8], parsed: &Parsed, field: Leaf, number: i128, base: u32) -> Put {
        let old = parsed.bytes(input, &parsed.spans[field.0]);
        let old = old.unwrap_or_default().iter();
        let old: String = old.map(|byte| char::from(*byte)).collect();
        Put::Str(digits_like(&old, number, base))
    }

    /// The bytes of padding whose size is not what is said: as many of the
    /// one byte that they are made of. Nothing for any other field.
    fn padding(
        &self,
        input: &[u8],
        parsed: &Parsed,
        (rule, field): (&Rule<'_>, usize),
        edits: &BTreeMap<Leaf, Edit>,
    ) -> Option<Vec<u8>> {
        let span = &parsed.spans[field];
        let plain = Reading::Bytes(Cut::default());
        let by_hand = edits.get(&(field, None)).is_some_and(Edit::is_by_hand);
        if rule.said != Said::Size
            || self.lowered.fields[span.field as usize].reading != plain
            || by_hand
        {
            return None;
        }
        let old = parsed.bytes(input, span)?;
        let byte = old.first().copied().unwrap_or(0);
        let long = usize::try_from(rule.is).ok()?;
        let padding = old.iter().all(|one| *one == byte) && long <= PADDING.max(old.len());
        padding.then(|| vec![byte; long])
    }

    /// The file with other bytes in these fields.
    fn laid_out(
        &self,
        input: &[u8],
        parsed: &Parsed,
        edits: &BTreeMap<Leaf, Edit>,
        keys: &[Option<(usize, Undo)>],
    ) -> Result<File, Refused> {
        let mut patches: Vec<Vec<Patch>> = vec![Vec::new(); parsed.streams.len() + 1];
        for ((field, number), edit) in edits {
            let refused = |why: String| Refused::Value { field: *field, why };
            let Some(span) = parsed.spans.get(*field) else {
                return Err(refused("there is no such field".into()));
            };
            if self.is_number(span) {
                return Err(refused("no bytes of the file say it".into()));
            }
            let (span, of) = match (number, &self.lowered.fields[span.field as usize].reading) {
                (Some(number), Reading::Column { of, each }) => {
                    let start = span.start + (*number * of.size()) as u64;
                    let end = start + of.size() as u64;
                    if end > span.end {
                        return Err(refused("there is no such element".into()));
                    }
                    (
                        Span {
                            start,
                            end,
                            ..*span
                        },
                        *each,
                    )
                }
                _ => (*span, span.field),
            };
            let old = parsed.bytes(input, &span).unwrap_or_default();
            let of = &self.lowered.fields[of as usize];
            // Others may follow a number, in a stream that it has for itself.
            let old = match &of.reading {
                Reading::Number(prim) => &old[..old.len().min(prim.size())],
                _ => old,
            };
            let (bytes, mask) = leaf::bytes(self.lowered, of, old, &edit.to).map_err(refused)?;
            let at = span.start..span.start + old.len() as u64;
            layout::put(parsed, &mut patches, at, (bytes, mask), *field);
        }
        self.lay(input, parsed, patches, keys)
    }

    /// Whether the bytes that each stream is decoded from are those that its
    /// own encode to: the file is then the one that [`Writer::lay`] gives for
    /// no patch. The last stream is first, as there.
    fn is_encoded(
        &self,
        input: &[u8],
        parsed: &Parsed,
        keys: &[Option<(usize, Undo)>],
    ) -> Result<bool, Refused> {
        for (index, key) in keys.iter().enumerate().rev() {
            let Some((field, undo)) = key else {
                continue;
            };
            let (from, at) = layout::read_from(parsed, index);
            let read = &layout::bytes_of(input, parsed, from)[at];
            let old = &parsed.streams[index].bytes;
            let again = undo.encode(read, old, None, &self.functions, *field)?;
            if again.is_some_and(|again| again != read) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The file with these patches in each of its streams.
    fn lay(
        &self,
        input: &[u8],
        parsed: &Parsed,
        patches: Vec<Vec<Patch>>,
        keys: &[Option<(usize, Undo)>],
    ) -> Result<File, Refused> {
        let functions = &self.functions;
        let sources: Vec<Option<Source<'_>>> = keys
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let (field, undo) = key.as_ref()?;
                let old = &parsed.streams[index].bytes;
                let (from, at) = layout::read_from(parsed, index);
                let read = &layout::bytes_of(input, parsed, from)[at];
                let encode =
                    move |new: Option<&[u8]>| undo.encode(read, old, new, functions, *field);
                Some(Source {
                    field: *field,
                    encode: Box::new(encode),
                    parts: match undo {
                        Undo::Joined(parts) => Some(parts),
                        _ => None,
                    },
                })
            })
            .collect();
        layout::lay_out(input, parsed, patches, &sources, &|span| {
            self.is_number(span)
        })
    }

    /// Whether a span is a number, and no place.
    fn is_number(&self, span: &Span) -> bool {
        let field = self.lowered.fields.get(span.field as usize);
        field.is_some_and(|field| matches!(field.reading, Reading::Worth(_)))
    }

    /// The same as [`Writer::keys`], for a file that nothing else is asked of.
    /// A key that is not worked out for want of steps is not known: the
    /// bytes that it encodes are then kept as they are.
    fn keys_of(&self, input: &[u8], parsed: &Parsed) -> Vec<Option<(usize, Undo)>> {
        match parsed.streams.is_empty() {
            true => Vec::new(),
            false => self.keys(parsed, &self.seen((input, parsed), Looked::KEYS)),
        }
    }

    /// The same, for a file whose streams are encoded again: one whose keys
    /// are not all worked out for want of steps is refused.
    fn keys_known(
        &self,
        input: &[u8],
        parsed: &Parsed,
    ) -> Result<Vec<Option<(usize, Undo)>>, Refused> {
        if parsed.streams.is_empty() {
            return Ok(Vec::new());
        }
        let seen = self.seen((input, parsed), Looked::KEYS);
        let keys = self.keys(parsed, &seen);
        whole(&seen)?;
        Ok(keys)
    }

    /// How the bytes of each stream are encoded, with the field that they
    /// are decoded for: nothing for one that no field says.
    fn keys(&self, parsed: &Parsed, seen: &Seen<'_>) -> Vec<Option<(usize, Undo)>> {
        let values = &seen.values;
        let mut keys = vec![None; parsed.streams.len()];
        if keys.is_empty() {
            return keys;
        }
        for one in seen.decoded().iter().filter(|one| !one.read.array) {
            let (index, read) = (one.index, &one.read);
            let attr = read.attr();
            if attr.joined.is_some() {
                self.join(parsed, seen, (index, read), &mut keys);
                seen.asked(Of::Read((index, None)));
            }
            let stream = layout::stream_of(parsed, parsed.spans[index].start);
            // The stream of each of what decodes it: a `process` first, then
            // each layer.
            let last = stream.checked_sub(1);
            let Some(places) = last.and_then(|last| layers::streams(parsed, last, attr)) else {
                continue;
            };
            let mut places = places.into_iter();
            if let Some(process) = &attr.process {
                let Some(place) = places.next() else {
                    continue;
                };
                let key = || values.key_of(index, read).filter(|key| !key.is_empty());
                let undo = match process {
                    Process::Zlib => Undo::Zlib,
                    Process::Custom { name, args } => {
                        Undo::Function(name.clone(), values.args_of(index, read, args))
                    }
                    Process::Xor(_) => key().map_or(Undo::NoKey, Undo::Xor),
                    Process::Rol(_) => key().map_or(Undo::NoKey, |by| Undo::Rotate(by[0] & 7)),
                    Process::Ror(_) => {
                        key().map_or(Undo::NoKey, |by| Undo::Rotate(by[0].wrapping_neg() & 7))
                    }
                };
                keys[place].get_or_insert((index, undo));
            }
            for (layer, place) in attr.layers.iter().zip(places) {
                let value = |expr| values.said_beside(index, read, expr);
                let coded = layers::Coded::of(layer, &value);
                let undo = coded.map_or_else(Undo::NoLayer, Undo::Layer);
                keys[place].get_or_insert((index, undo));
            }
            // Neither a key nor a codec is known when the steps ran out.
            seen.asked(Of::Read((index, None)));
        }
        layers::bound(parsed, &mut keys);
        keys
    }
}

/// What is known not to hold of the fields of a file that is made, from what
/// is beside its values.
fn given_unheld<'r>(
    data: &Put,
    left: &'r Left,
    fields: &[Option<At>],
) -> HashMap<Leaf, &'r (String, String)> {
    let mut all = HashMap::new();
    let Some(given) = Given::new(data) else {
        return all;
    };
    let mut known = given.beside(left);
    known.retain(|_, left| left.unheld.is_some());
    if known.is_empty() {
        return all;
    }
    for (field, at) in fields.iter().enumerate() {
        let Some(at) = at else {
            continue;
        };
        let held = given.held(*at);
        let numbers = held.iter().enumerate();
        let numbers = numbers.map(|(index, at)| (Some(index), at));
        for (number, at) in [(None, *at)].into_iter().chain(numbers) {
            if let Some(unheld) = known.get(&at).and_then(|left| left.unheld.as_ref()) {
                all.insert((field, number), unheld);
            }
        }
    }
    all
}

/// A number in digits, as long as those of a text, and with the zeros or the
/// spaces that it starts with.
fn digits_like(old: &str, number: i128, base: u32) -> String {
    let mut digits = Vec::new();
    let mut left = number.unsigned_abs();
    while left > 0 || digits.is_empty() {
        let digit = (left % u128::from(base)) as u32;
        digits.push(char::from_digit(digit, base).unwrap_or('0'));
        left /= u128::from(base);
    }
    if old.chars().any(|one| one.is_ascii_uppercase()) {
        digits.iter_mut().for_each(|one| one.make_ascii_uppercase());
    }
    let first = if old.starts_with(' ') { ' ' } else { '0' };
    let long = old.trim_end_matches(['\0', ' ']).len();
    while digits.len() < long {
        digits.push(first);
    }
    digits.into_iter().rev().collect()
}

/// A step of a path.
enum Step<'p> {
    Name(&'p str),
    Place(isize),
}

impl fmt::Display for Step<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Step::Name(name) => f.write_str(name),
            Step::Place(place) => write!(f, "[{place}]"),
        }
    }
}

fn steps(path: &str) -> Result<Vec<Step<'_>>, String> {
    let mut steps = Vec::new();
    for part in path.split('.') {
        let (name, places) = part.split_at(part.find('[').unwrap_or(part.len()));
        if name.is_empty() {
            return Err(format!("not a path: {path}"));
        }
        steps.push(Step::Name(name));
        let Some(places) = places.strip_prefix('[') else {
            continue;
        };
        let places = places
            .strip_suffix(']')
            .ok_or(format!("not a path: {path}"))?;
        for place in places.split("][") {
            let place = place
                .parse()
                .map_err(|_| format!("not a place: [{place}]"))?;
            steps.push(Step::Place(place));
        }
    }
    Ok(steps)
}

/// How the bytes of a stream are encoded.
#[derive(Clone, Debug, PartialEq)]
enum Undo {
    Xor(Vec<u8>),
    /// Rotated to the left by so many bits when they are decoded.
    Rotate(u8),
    Zlib,
    /// A function by its name, and what it is handed: nothing when that is
    /// not known.
    Function(String, Option<Vec<Value>>),
    /// Its key is not known.
    NoKey,
    /// A layer, by its codec and what its encoder is told.
    Layer(layers::Coded),
    /// A layer of which that cannot be worked out, and why.
    NoLayer(layers::Uncoded),
    /// Made of the bytes of fields, which it is cut over again.
    Joined(joined::Parts),
    /// Made of bytes that it is not cut over again, and why.
    NotJoined(String),
}

impl Undo {
    /// What the bytes that decode to these are kept by, beside the values of
    /// a file: two codecs do not write the same for the same bytes.
    fn key(&self, decoded: &[u8]) -> Hash {
        match self {
            Undo::Layer(coded) => coded.key(decoded),
            _ => Hash::of(decoded),
        }
    }

    /// The bytes that `new` is decoded from, where `read` were those of
    /// `old`: nothing when nothing changed.
    fn encode(
        &self,
        read: &[u8],
        old: &[u8],
        new: Option<&[u8]>,
        functions: &Functions,
        field: usize,
    ) -> Result<Option<Vec<u8>>, Refused> {
        let bytes = new.unwrap_or(old);
        Ok(Some(match self {
            Undo::Xor(key) => {
                let keys = key.iter().cycle();
                bytes
                    .iter()
                    .zip(keys)
                    .map(|(byte, key)| byte ^ key)
                    .collect()
            }
            Undo::Rotate(by) => bytes
                .iter()
                .map(|byte| byte.rotate_right(u32::from(*by)))
                .collect(),
            Undo::Zlib | Undo::NoKey if new.is_none() => return Ok(None),
            Undo::Zlib => zlib(read, old, bytes),
            Undo::Function(name, args) => {
                let args = args.as_ref();
                let args =
                    args.and_then(|args| args.iter().map(handed).collect::<Option<Vec<_>>>());
                let args = match args {
                    Some(args) => args,
                    None if new.is_none() => return Ok(None),
                    None => return Err(Refused::Made { field }),
                };
                // What it is handed may be other than it was.
                let is_same = || {
                    let now = functions.decode(name, &args, read);
                    now.is_ok_and(|now| now.is_ok_and(|now| now == old))
                };
                if new.is_none() && (args.is_empty() || is_same()) {
                    return Ok(None);
                }
                let refused = |why| Refused::Value { field, why };
                let made = functions.encode(name, &args, bytes);
                let made = made.map_err(|broken| refused(broken.to_string()))?;
                made.ok_or(Refused::Made { field })?.map_err(refused)?
            }
            Undo::NoKey => return Err(Refused::Made { field }),
            Undo::Layer(coded) => {
                let refused = |why| Refused::Value { field, why };
                return coded.encode(read, old, new).map_err(refused);
            }
            Undo::NoLayer(no) if new.is_none() && !no.is_wrong => return Ok(None),
            Undo::NoLayer(no) => {
                let why = no.why.clone();
                return Err(Refused::Value { field, why });
            }
            // It is decoded from no bytes of its own.
            Undo::Joined(_) => return Ok(None),
            Undo::NotJoined(_) if new.is_none() => return Ok(None),
            Undo::NotJoined(why) => {
                let why = why.clone();
                return Err(Refused::Value { field, why });
            }
        }))
    }
}

/// A value as a function is handed it: a structure and a stream are not known
/// when a file is written.
fn handed(value: &Value) -> Option<Arg<'_>> {
    Some(match value {
        Value::Int(number) | Value::Enum { value: number, .. } => {
            // As wide as those that the run hands.
            Arg::Int(*number as i64)
        }
        Value::Float(number) => Arg::Float(*number),
        Value::Bool(truth) => Arg::Bool(*truth),
        Value::Str(text) => Arg::Str(text),
        Value::Bytes(bytes) => Arg::Bytes(bytes),
        Value::Array(all) => Arg::List(all.iter().map(handed).collect::<Option<_>>()?),
        Value::Obj(_) => return None,
    })
}

/// Bytes compressed as those of the file were, when the encoder finds how,
/// and what followed them there.
fn zlib(read: &[u8], old: &[u8], new: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let used = trame_codec::decode(Codec::Zlib, read, old.len(), &mut out).unwrap_or(read.len());
    let with = |effort: Option<i32>, bytes: &[u8], out: &mut Vec<u8>| {
        let settings = Settings {
            effort,
            ..Settings::default()
        };
        // It refuses no level from 0 to 9.
        let _ = trame_codec::encode(Codec::Zlib, bytes, &settings, out);
    };
    let as_it_was = (0..=9).rev().find(|effort| {
        with(Some(*effort), old, &mut out);
        out == read[..used]
    });
    with(as_it_was, new, &mut out);
    out.extend(&read[used..]);
    out
}

/// The numbers that the sizes, the counts and the positions of a file say,
/// with what else each could be for all of these to be the same.
fn choices(seen: &Seen<'_>, must: bool) -> Choices {
    let mut said = Choices::new();
    let rules = seen.rules().iter();
    let rules = rules.filter(|rule| (rule.must || !must) && !rule.is_wrong());
    for rule in rules {
        let turned = turn(&seen.values, rule, &|_| 0, true);
        seen.asked(rule.of);
        let ways = turned.ways.unwrap_or_default();
        // One of several holds, and nothing says which.
        if rule.said.is_truth() && ways.len() > 1 {
            continue;
        }
        for one in ways.into_iter().flatten() {
            if one.among == Some(Among::Any) {
                continue;
            }
            let among = one.among.map(|among| (one.to, among));
            let all = said.entry(one.leaf).or_insert(among);
            *all = all
                .zip(among)
                .and_then(|((is, one), (_, other))| Some((is, one.and(is, other)?)));
        }
    }
    said
}

/// The fields that the sizes, the counts and the positions of a file say.
fn numbers(seen: &Seen<'_>, must: bool) -> HashSet<Leaf> {
    let rules = seen.rules().iter();
    let rules = rules.filter(|rule| (rule.must || !must) && !rule.said.is_truth());
    let ways = rules.filter_map(|rule| {
        let turned = turn(&seen.values, rule, &|_| 0, true).ways;
        seen.asked(rule.of);
        turned.ok()
    });
    let numbers = ways.flatten().flatten();
    numbers.map(|one| one.leaf).collect()
}

/// The ways for something of a field to be what it has to be. `is_all`: with
/// what is so already and could be otherwise.
fn turn<'v>(
    values: &Values<'v, Spans<'v>>,
    rule: &Rule<'v>,
    held: &HeldBits<'_>,
    is_all: bool,
) -> Turned {
    match rule.said.is_truth() {
        true => values.turn_truth(rule.expr, rule.at, rule.wanted == 1, held, is_all),
        false => values.turn(rule.expr, rule.at, rule.wanted, held),
    }
}

/// Why something is there, or is not, against what the description says.
fn untrue<'v>(
    values: &Values<'v, Spans<'v>>,
    rule: &Rule<'v>,
    why: Option<&'static str>,
) -> Refused {
    let (number, name) = named(values, rule.of);
    Refused::Untrue {
        field: rule.field(),
        number,
        name,
        said: rule.said,
        holds: rule.is == 1,
        expr: values.told_truth(rule.expr, rule.at),
        why,
    }
}

/// Which element of a field something is of, or the name of the field that is
/// not there.
fn named(values: &Values<'_, Spans<'_>>, of: Of) -> (Option<usize>, Option<String>) {
    match of {
        Of::Read((_, number)) => (number, None),
        Of::Absent(by, place) => {
            let name = values.name_at(values.type_at(by).0, place);
            (None, Some(name.into_owned()))
        }
    }
}

/// The field that something is of, or what holds it when it is not there.
fn field_of(of: Of) -> Option<usize> {
    match of {
        Of::Read((field, _)) => Some(field),
        Of::Absent(by, _) => (by as usize).checked_sub(1),
    }
}

/// Refuses a file of which not all that is said was worked out: the steps
/// ran out, and a rule that is not there is one that nothing holds it to.
/// So it is with a key, a relation, and how a rule is turned round: what is
/// not worked out for want of steps reads as what cannot be.
fn whole(seen: &Seen<'_>) -> Result<(), Refused> {
    let (field, number, name) = match seen.lost() {
        Some(of) => {
            let (number, name) = named(&seen.values, of);
            (field_of(of), number, name)
        }
        // Whatever it was of.
        None if seen.gave_up() => (None, None, None),
        None => return Ok(()),
    };
    Err(Refused::TooMuch {
        field,
        number,
        name,
    })
}

/// The rules of some fields, and what the first one is of that was not worked
/// out because the evaluator had no step left ([`Values::gave_up`]): none of
/// those after it is there either.
type Rules<'v> = (Vec<Rule<'v>>, Option<Of>);

/// What the expressions of a description say of each field: of its size, its
/// count and its position, and that it is there, or is the last.
fn rules<'v>(values: &Values<'v, Spans<'v>>, reads: &Reads<'v>) -> Rules<'v> {
    let mut rules = Vec::new();
    let mut lost = None;
    for one in reads {
        let (field, read) = (one.index, &one.read);
        let attr = read.attr();
        let mut hold = |said, expr, wanted: i128| {
            let at = values.beside_field(field, read);
            if let Some(is) = values.whole_number(expr, at) {
                rules.push(Rule {
                    of: Of::Read((field, None)),
                    said,
                    expr,
                    at,
                    // Under zero there are none.
                    is: if said == Said::Count { is.max(0) } else { is },
                    wanted,
                    must: said != Said::Size || !values.is_number(field) || attr.is_layered(),
                    is_only_told: false,
                });
            }
        };
        let taken = values.counted(field, read);
        if let (Some(taken), Some((expr, stream))) = (&taken, values.position_of(read)) {
            let wanted = i128::from(taken.start) - i128::from(stream);
            hold(Said::Position, expr, wanted);
        }
        if let (true, Some(Repeat::Times(expr))) = (read.array, &attr.repeat) {
            hold(Said::Count, expr, values.elements(field) as i128);
        }
        if let (
            false,
            Some(taken),
            Some(Extent::Sized {
                size: Size::Bytes(expr),
                ..
            }),
        ) = (read.array, &taken, &attr.extent)
        {
            hold(Said::Size, expr, i128::from(taken.end - taken.start));
        }
        if lost.is_none() && values.gave_up() {
            lost = Some(Of::Read((field, None)));
        }
    }
    let truths = values.truths(reads);
    let lost = lost.or(truths.lost);
    let truths = truths.all.into_iter();
    rules.extend(truths.map(|one: Truth<'v>| Rule {
        of: one.of,
        said: if one.is_end {
            Said::End
        } else {
            Said::Condition
        },
        expr: one.expr,
        at: one.at,
        is: one.holds.into(),
        wanted: one.wanted.into(),
        must: one.must,
        is_only_told: !one.must,
    }));
    (rules, lost)
}

#[cfg(test)]
mod tests;
