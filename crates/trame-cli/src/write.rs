//! Writing a file back with other values.

use std::fmt;
use std::sync::Arc;

use trame_core::lower::{Lowered, Reading};
use trame_core::model::{Library, store};
use trame_core::plan::{self, Parsed};
use trame_core::write::{
    self, Came, Change, Comes, Dropped, Edited, Kept, Other, Put, Refused, Rest, Said, Spot, Swap,
    Unmade, Unsaid, Writer, Written,
};

use crate::formats::Damaged;
use crate::given::REST;
use crate::relations::{Chosen, NotSo, Unheld, shown};
use crate::{Failed, Parser, Wrote, why};

/// Why a file is not written.
#[derive(Debug, PartialEq)]
pub enum NotWritten {
    /// The file is not what the description says.
    NoMatch,
    /// The engine gave up on the file.
    Failed(Failed),
    /// A change that means nothing in this file: its path, then why.
    Change(String, String),
    /// What follows from the changes cannot be done.
    Refused(String),
    /// Once written, the file would not be read as the same fields: the
    /// first that is another, or nothing when it would not be read at all.
    ReadsAnother(Option<String>),
    /// The file that was made is not what the description says, and why.
    NotSo(String),
    /// The file that was made is not worth these values, which were given.
    NotWorth(Vec<Other>),
    /// What was given beside a value, that no value says, does not go with it
    /// any more.
    NotBeside(Vec<Dropped>),
    /// Once written, the file would have a relation that does not hold, and
    /// that is not one of those that did not before.
    Unheld(Unheld),
    /// The description that the program carries cannot be read.
    Damaged,
}

impl fmt::Display for NotWritten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotWritten::NoMatch => f.write_str("not what the description says"),
            NotWritten::Failed(error) => error.fmt(f),
            NotWritten::Change(path, why) => write!(f, "{path}: {why}"),
            NotWritten::Refused(why) => f.write_str(why),
            NotWritten::Damaged => Damaged.fmt(f),
            NotWritten::NotSo(why) => write!(
                f,
                "with these values the file would not be what the description says: {why}"
            ),
            NotWritten::NotWorth(others) => {
                for (index, Other { path, given, is }) in others.iter().enumerate() {
                    let and = if index == 0 { "" } else { "; " };
                    write!(
                        f,
                        "{and}{path}: {given} is given, and {is} follows from the rest"
                    )?;
                }
                Ok(())
            }
            NotWritten::NotBeside(all) => {
                let all = all.iter().map(|one| one.told(REST));
                f.write_str(&all.collect::<Vec<_>>().join("; "))
            }
            NotWritten::Unheld(one) => write!(f, "with these values {one}"),
            NotWritten::ReadsAnother(None) => {
                f.write_str("with these values the file would not be what the description says")
            }
            NotWritten::ReadsAnother(Some(field)) => {
                write!(
                    f,
                    "with these values the file would be read otherwise, from {field} on"
                )
            }
        }
    }
}

impl std::error::Error for NotWritten {}

impl From<Damaged> for NotWritten {
    fn from(_: Damaged) -> NotWritten {
        NotWritten::Damaged
    }
}

/// A file that was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewritten {
    pub bytes: Vec<u8>,
    /// What the engine found in it: the fields of the file it was, in the
    /// same order.
    pub fields: Parsed,
    /// The fields that changed because of those that were asked for: a
    /// size, a count, a position or a checksum ([`Parser::path_of`]).
    pub followed: Vec<usize>,
    /// Those of them that could have been other numbers as well.
    pub chosen: Vec<Chosen>,
    /// The relations that did not hold in the file before, and that are left
    /// as they were: nothing that they measure changed.
    pub unheld: Vec<Unheld>,
    /// Those that did not hold before, as they were then, and that do now.
    pub repaired: Vec<Unheld>,
    /// The sizes, counts and positions that are not what the file says, and
    /// that no engine looks at.
    pub not_so: Vec<NotSo>,
    /// The bytes of what came in the file ([`Edit::Add`], [`Edit::Put`]) that
    /// no value says and that were not given: they are zeros.
    pub unsaid: Vec<Unsaid>,
    /// The layers that are not encoded as the file had them, beyond what
    /// changed under them: no setting that is known gives its bytes back, and
    /// they are encoded with those that the description states, and by
    /// default for the others.
    pub recoded: Vec<Recoded>,
}

/// A layer whose bytes are not as the file had them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recoded {
    /// The path of its field.
    pub path: String,
    /// Which of the layers of the field, the outer one first, from 0.
    pub layer: usize,
}

impl fmt::Display for Recoded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Recoded { path, layer } = self;
        let layer = write::Recoded {
            field: 0,
            layer: *layer,
        };
        write!(f, "{path}, {layer}")
    }
}

/// What is done to a file that is written again. The places are those of the
/// file that is read, whatever else is done to it.
#[derive(Clone, Copy, Debug)]
pub enum Edit<'e> {
    /// The field at a path is worth something else, which is written as for a
    /// parameter: `chunks[2].body.width`, `640`.
    Set(&'e str, &'e str),
    /// The same, for a value: a list or a structure is then another one.
    Put(&'e str, &'e Comes),
    /// An element comes before the one at this place, `chunks[2]`, or after
    /// the last, `chunks[]`. Or a field comes that was not there, by its name.
    /// Several that come at the same place are in the order that they are
    /// given.
    Add(&'e str, &'e Comes),
    /// An element goes, or a field that a condition says is there.
    Remove(&'e str),
}

/// A file that was made from its values, and read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub bytes: Vec<u8>,
    pub fields: Parsed,
    /// The values that are not what was given, as they follow from others:
    /// sizes, numbers of elements, positions, and what the description
    /// computes. None unless this was asked for ([`Making::adjust`]).
    pub others: Vec<Other>,
    /// The numbers that were not given, and of which the rest says only that
    /// they are one of several.
    pub chosen: Vec<Chosen>,
    /// The bytes that no value says and that were not given: they are zeros.
    pub unsaid: Option<Unsaid>,
    /// The relations that do not hold: what is known of them is given beside
    /// the values ([`Making::rest`]), or they cannot be worked out.
    pub unheld: Vec<Unheld>,
    /// The sizes, counts and positions that are not what the file says, and
    /// that no engine looks at.
    pub not_so: Vec<NotSo>,
    /// What was given beside a value and does not go with it any more. None
    /// unless this was asked for ([`Making::adjust`]).
    pub dropped: Vec<Dropped>,
}

/// Why the bytes that stand at a place of the file are not put there.
const OTHER: &str = "its bytes go with other values, by where they are in the file";

/// How a file is made from its values.
#[derive(Clone, Copy, Debug, Default)]
pub struct Making<'r> {
    /// What the values do not say of the file ([`Parser::rest`]).
    pub rest: Option<&'r Rest>,
    /// Whether what is given and is not what follows from the rest is worked
    /// out again, and told ([`Made::others`]), and what does not go with the
    /// values any more is left out ([`Made::dropped`]). It is refused if not.
    pub adjust: bool,
}

impl Parser {
    /// A file with other values: each change is the path of a field, as
    /// `chunks[2].body.width`, and its new value as a text. What follows
    /// from them is changed too ([`trame_core::write`]).
    ///
    /// The file that is written is read again before it is given: it has
    /// the same fields, with these values.
    ///
    /// ```
    /// use trame_cli::{Engine, Parser};
    /// # use trame_core::model::Library;
    /// # let source = "
    /// # meta: {id: t, encoding: ASCII}
    /// # seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// # ";
    /// # let library = Library::alone(trame_ksy::import::import(source).unwrap());
    /// // seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// let parser = Parser::new(&library, Engine::Tiered).unwrap();
    /// let written = parser.write(b"\x05trame", &[("name", "a longer name")]).unwrap();
    /// assert_eq!(written.bytes, b"\x0da longer name");
    /// assert_eq!(parser.path_of(&written.fields, written.followed[0]), "size");
    /// ```
    pub fn write(&self, input: &[u8], changes: &[(&str, &str)]) -> Result<Rewritten, NotWritten> {
        let edits = changes.iter().map(|(path, to)| Edit::Set(path, to));
        self.edit(input, &edits.collect::<Vec<_>>())
    }

    /// The same with elements that come and that go, and structures that are
    /// others. What follows from that is changed too: numbers of elements,
    /// sizes, positions, checksums, and what says that a field is there.
    ///
    /// ```
    /// use trame_cli::{Edit, Engine, Parser, given};
    /// # use trame_core::model::Library;
    /// # let source = "
    /// # meta: {id: t, encoding: ASCII}
    /// # seq: [{id: count, type: u1}, {id: names, type: strz, repeat: expr, repeat-expr: count}]
    /// # ";
    /// # let library = Library::alone(trame_ksy::import::import(source).unwrap());
    /// // seq: [{id: count, type: u1}, {id: names, type: strz, repeat: expr, repeat-expr: count}]
    /// let parser = Parser::new(&library, Engine::Tiered).unwrap();
    /// let new = given::comes("new").unwrap();
    /// let edits = [Edit::Add("names[1]", &new), Edit::Remove("names[0]")];
    /// let written = parser.edit(b"\x02one\0two\0", &edits).unwrap();
    /// assert_eq!(written.bytes, b"\x02new\0two\0");
    /// ```
    pub fn edit(&self, input: &[u8], edits: &[Edit<'_>]) -> Result<Rewritten, NotWritten> {
        let parsed = self.fields(input).map_err(failed)?;
        let parsed = parsed.ok_or(NotWritten::NoMatch)?;
        let library = self.described()?;
        let writer = self.writer(library);
        // Before a path is looked for: what is said of a tree is at none.
        writer.writes(&parsed).map_err(|why| self.unmade(&why))?;
        let mut changes: Vec<Change> = Vec::with_capacity(edits.len());
        let mut swaps: Vec<Swap> = Vec::new();
        for edit in edits {
            let (Edit::Set(path, _) | Edit::Put(path, _) | Edit::Add(path, _) | Edit::Remove(path)) =
                *edit;
            let wrong = |why: String| {
                let values = self.values(input, &parsed).ok();
                let values = values.map(|values| Put::from(values.contents.root()));
                let text = values.and_then(|values| writer.text_around(&parsed, &values, path));
                let why = match text {
                    Some(text) => format!("{text} is a text, which is given whole"),
                    None => why,
                };
                NotWritten::Change(path.to_string(), why)
            };
            let mut swap = |goes, comes: Option<&Comes>| {
                let (holder, spot) = writer.spot(&parsed, path).map_err(wrong)?;
                // Of what is there, it is told before anything is written.
                if let (Spot::Nth(_), true) = (&spot, goes) {
                    writer.find(&parsed, path).map_err(wrong)?;
                }
                let comes = comes.cloned();
                swaps.push(Swap {
                    holder,
                    spot,
                    goes,
                    comes,
                });
                Ok::<(), NotWritten>(())
            };
            let to = match edit {
                Edit::Set(_, to) => Put::Said(to.to_string()),
                Edit::Put(_, comes) => comes.is.clone(),
                Edit::Add(_, comes) => {
                    swap(false, Some(comes))?;
                    continue;
                }
                Edit::Remove(_) => {
                    swap(true, None)?;
                    continue;
                }
            };
            let (field, number) = writer.find(&parsed, path).map_err(wrong)?;
            // What is beside a value comes with it.
            if let Edit::Put(_, comes) = edit
                && (!comes.left.is_empty() || number.is_none() && self.holds(&parsed, field))
            {
                swap(true, Some(comes))?;
                continue;
            }
            let is_same = |one: &Change| (one.field, one.number) == (field, number);
            if changes.iter().any(is_same) {
                return Err(wrong("changed twice".into()));
            }
            changes.push(Change { field, number, to });
        }
        if swaps.is_empty() {
            return self.written(&writer, input, &parsed, &changes);
        }
        let values = self.values(input, &parsed).map_err(NotWritten::Failed)?;
        let data = Put::from(values.contents.root());
        drop(values);
        let edited = writer.edit(input, &parsed, &data, &changes, &swaps);
        let Edited {
            written,
            unsaid,
            dropped,
            came,
        } = edited.map_err(|why| self.unmade(&why))?;
        if !dropped.is_empty() {
            return Err(NotWritten::NotBeside(dropped));
        }
        let written = self.read_again(&writer, written, &came)?;
        Ok(Rewritten { unsaid, ..written })
    }

    /// Whether a field is a list or a structure.
    fn holds(&self, parsed: &Parsed, field: usize) -> bool {
        let reading = &self.lowered.fields[parsed.spans[field].field as usize].reading;
        matches!(
            reading,
            Reading::Array | Reading::Column { .. } | Reading::Structure
        )
    }

    /// The same with changes that are values, and the fields that were
    /// found in the file ([`Parser::fields`]).
    pub fn write_fields(
        &self,
        input: &[u8],
        parsed: &Parsed,
        changes: &[Change],
    ) -> Result<Rewritten, NotWritten> {
        let library = self.described()?;
        self.written(&self.writer(library), input, parsed, changes)
    }

    /// The path in the data of a field that was found, by its place among
    /// them: that of the end for one past the last.
    pub fn path_of(&self, parsed: &Parsed, field: usize) -> String {
        path(&self.lowered, parsed, field)
    }

    /// A file made from its values, a map of the fields of the first
    /// structure by their names, as those that [`Parser::data`] gives. What
    /// is not given and follows from the rest is worked out
    /// ([`Writer::make`]), and what is given and is not what follows from it
    /// is refused.
    ///
    /// The file was read again, and its values are those that were given.
    ///
    /// ```
    /// use trame_cli::{Engine, Parser, given};
    /// # use trame_core::model::Library;
    /// # let source = "
    /// # meta: {id: t, encoding: ASCII}
    /// # seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// # ";
    /// # let library = Library::alone(trame_ksy::import::import(source).unwrap());
    /// // seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// let parser = Parser::new(&library, Engine::Tiered).unwrap();
    /// let values = given::values("{name: trame}").unwrap().values;
    /// assert_eq!(parser.make(&values).unwrap().bytes, b"\x05trame");
    ///
    /// let values = given::values("{size: 4, name: trame}").unwrap().values;
    /// let why = parser.make(&values).unwrap_err().to_string();
    /// assert_eq!(why, "size: 4 is given, and 5 follows from the rest");
    /// ```
    pub fn make(&self, data: &Put) -> Result<Made, NotWritten> {
        self.make_with(data, &Making::default())
    }

    /// The same, as it is said to be made.
    pub fn make_with(&self, data: &Put, how: &Making<'_>) -> Result<Made, NotWritten> {
        let library = self.described()?;
        let writer = self.writer(library);
        // A text is printed, whatever the engine.
        let code = match writer.is_text() {
            true => self.scribe.none(),
            false => self.scribe.code(library, &self.lowered, data),
        };
        let Some(code) = code else {
            return self.made_by(&writer, data, how);
        };
        let why = match self.made_by(&writer.clone().with_code(code), data, how) {
            Ok(made) => {
                self.scribe.done(None);
                return Ok(made);
            }
            Err(why) => why,
        };
        // The reference says why there is no such file, or makes it.
        let made = self.made_by(&writer, data, how);
        if made.is_ok() {
            self.scribe.done(Some(why.to_string()));
        }
        made
    }

    /// What each engine wrote of the files made so far.
    pub fn wrote(&self) -> Wrote {
        self.scribe.wrote()
    }

    fn made_by(
        &self,
        writer: &Writer<'_>,
        data: &Put,
        how: &Making<'_>,
    ) -> Result<Made, NotWritten> {
        let mut made = writer.make(data, how.rest);
        let mut dropped = Vec::new();
        // The bytes that are given by their place in the file go when they
        // are of other values, and when the file is not as long with them as
        // it is said to be. The length that is said goes when the file does
        // not have it: once with them, and once alone at most.
        let mut left: Option<Rest> = None;
        for _ in 0..2 {
            let (Err(why), Some(rest), true) = (&made, left.as_ref().or(how.rest), how.adjust)
            else {
                break;
            };
            let (why, long) = match (&why.refused, not_long(&why.refused)) {
                (Refused::OtherRest, _) => (OTHER.to_string(), rest.long),
                (_, Some(why)) if rest.other.is_some() => {
                    (format!("its bytes, with its size: {why}"), None)
                }
                (_, Some(why)) => (format!("its size: {why}"), None),
                (_, None) => break,
            };
            let rest = Rest {
                other: None,
                long,
                ..rest.clone()
            };
            made = writer.make(data, Some(&rest));
            left = Some(rest);
            let path = String::new();
            dropped.push(Dropped {
                path,
                is_spelled: false,
                why,
            });
        }
        let mut made = made.map_err(|why| self.unmade(&why))?;
        dropped.append(&mut made.dropped);
        if !dropped.is_empty() && !how.adjust {
            return Err(NotWritten::NotBeside(dropped));
        }
        let bytes = &made.written.bytes;
        let parsed = self.fields(bytes).map_err(failed)?;
        let parsed = parsed.ok_or_else(|| self.not_so(bytes))?;
        let values = self.values(bytes, &parsed).map_err(NotWritten::Failed)?;
        // What was written is what is read again, its relations included. The
        // fields are not in the order that an engine finds them in.
        let named = |of: &Parsed, all: Vec<write::Unheld>| -> Vec<Unheld> {
            all.into_iter().map(|one| self.named(of, one)).collect()
        };
        let is_as_made = made.is_as_made(&parsed);
        let known = named(
            &made.written.fields,
            std::mem::take(&mut made.written.unheld),
        );
        let unheld = match is_as_made {
            true => known,
            false => {
                let unheld = named(&parsed, writer.unheld(bytes, &parsed));
                if let Some(new) = unheld.iter().find(|one| !known.contains(one)) {
                    return Err(NotWritten::Unheld(new.clone()));
                }
                unheld
            }
        };
        let not_so = self.sizes_not_so(&made.written.fields, &made.written.not_so);
        let chosen = self.chosen(&made.written.fields, &made.written.chosen);
        let others = made.same(data, values.contents.root());
        drop(values);
        let others = others.map_err(|other| NotWritten::NotWorth(vec![*other]))?;
        if !others.is_empty() && !how.adjust {
            return Err(NotWritten::NotWorth(others));
        }
        Ok(Made {
            unsaid: made.unsaid,
            chosen,
            unheld,
            not_so,
            bytes: made.written.bytes,
            fields: parsed,
            others,
            dropped,
        })
    }

    /// What the values of a file that was read do not say of it: given with
    /// them ([`Making::rest`]), it makes the same file to the last byte.
    pub fn rest(&self, input: &[u8], parsed: &Parsed) -> Result<Rest, NotWritten> {
        let values = self.values(input, parsed).map_err(NotWritten::Failed)?;
        let data = Put::from(values.contents.root());
        let library = self.described()?;
        let rest = self.writer(library).rest(input, parsed, &data);
        rest.map_err(|why| self.unmade(&why))
    }

    fn sizes_not_so(&self, parsed: &Parsed, all: &[write::NotSo]) -> Vec<NotSo> {
        let named = all.iter().map(|one| NotSo {
            path: self.path_of(parsed, one.field),
            of: one.of,
            said: one.said,
            is: one.is,
        });
        named.collect()
    }

    fn chosen(&self, parsed: &Parsed, all: &[write::Chosen]) -> Vec<Chosen> {
        let named = all.iter().map(|one| {
            let number = one.number.map(|number| format!("[{number}]"));
            Chosen {
                path: self.path_of(parsed, one.field) + &number.unwrap_or_default(),
                is: one.is,
                among: one.among,
            }
        });
        named.collect()
    }

    fn unmade(&self, Unmade { refused, fields }: &Unmade) -> NotWritten {
        NotWritten::Refused(told(&self.lowered, fields, refused))
    }

    /// A file that was made and is not what the description says.
    fn not_so(&self, bytes: &[u8]) -> NotWritten {
        let why = self.explain(bytes).ok().flatten();
        let lines = why.map_or(Vec::new(), |why| why.lines());
        NotWritten::NotSo(lines.join(", "))
    }

    /// The description, which one of the program is not read for before.
    pub(crate) fn described(&self) -> Result<&Library, Damaged> {
        let is_here = !self.library.roots.is_empty();
        let Some(stored) = self.stored.filter(|_| !is_here) else {
            return Ok(&self.library);
        };
        // What is in the program was checked when it was put there.
        let read = self.described.get_or_init(|| store::parse(stored).ok());
        read.as_ref().ok_or(Damaged)
    }

    pub(crate) fn writer<'a>(&'a self, library: &'a Library) -> Writer<'a> {
        let writer = Writer::keeping(library, &self.lowered, Arc::clone(self.writes(library)));
        writer.with_functions(&self.functions)
    }

    /// What is known of the description for the files that are written: found
    /// out once, with what the files that are read have found out of it.
    fn writes(&self, library: &Library) -> &Arc<Kept> {
        self.writes.get_or_init(|| {
            Arc::new(match self.computed() {
                Some(known) => Kept::knowing((**known).clone()),
                None => Kept::new(library, &self.lowered, self.given.clone()),
            })
        })
    }

    fn written(
        &self,
        writer: &Writer<'_>,
        input: &[u8],
        parsed: &Parsed,
        changes: &[Change],
    ) -> Result<Rewritten, NotWritten> {
        let written = writer.write(input, parsed, changes);
        let written = written.map_err(|why| self.unmade(&why))?;
        self.read_again(writer, written, &Came::default())
    }

    /// What is written is read again before it is given: it is as it was to
    /// be, and what came in it is worth what was given.
    fn read_again(
        &self,
        writer: &Writer<'_>,
        mut written: Written,
        came: &Came,
    ) -> Result<Rewritten, NotWritten> {
        let again = self.fields(&written.bytes).map_err(failed)?;
        let again = again.ok_or(NotWritten::ReadsAnother(None))?;
        let other = came.fill(writer, &mut written, &again).err();
        if let Some(field) = other.or_else(|| writer.differs(&written, &again)) {
            let path = self.path_of(&written.fields, field);
            return Err(NotWritten::ReadsAnother(Some(path)));
        }
        if !came.is_empty() {
            let values = self.values(&written.bytes, &again);
            let values = values.map_err(NotWritten::Failed)?;
            let others = came.others(values.contents.root());
            if !others.is_empty() {
                return Err(NotWritten::NotWorth(others));
            }
        }
        let unheld = writer.unheld(&written.bytes, &again);
        if let Some(new) = unheld.iter().find(|one| !written.unheld.contains(one)) {
            return Err(NotWritten::Unheld(self.named(&again, new.clone())));
        }
        let (unheld, repaired): (Vec<_>, Vec<_>) =
            (written.unheld.into_iter()).partition(|one| unheld.contains(one));
        let named = |all: Vec<_>| all.into_iter().map(|one| self.named(&again, one)).collect();
        Ok(Rewritten {
            followed: written.followed,
            chosen: self.chosen(&again, &written.chosen),
            unheld: named(unheld),
            repaired: named(repaired),
            not_so: self.sizes_not_so(&again, &written.not_so),
            unsaid: Vec::new(),
            recoded: (written.recoded.iter())
                .map(|one| Recoded {
                    path: self.path_of(&again, one.field),
                    layer: one.layer,
                })
                .collect(),
            bytes: written.bytes,
            fields: again,
        })
    }
}

fn failed(error: plan::Error) -> NotWritten {
    NotWritten::Failed(Failed::Run(error))
}

/// The path of a field, as a change says it, or what stands for the end of
/// the file.
pub(crate) fn path(lowered: &Lowered, parsed: &Parsed, field: usize) -> String {
    if field >= parsed.spans.len() {
        return "its end".into();
    }
    let path = why::path(lowered, &parsed.path(field));
    let mut out = String::new();
    for step in path.split('/') {
        // No name starts with a digit.
        match (
            step.starts_with(|first: char| first.is_ascii_digit()),
            out.is_empty(),
        ) {
            (true, _) => out += &format!("[{step}]"),
            (false, true) => out += step,
            (false, false) => out += &format!(".{step}"),
        }
    }
    out
}

/// Why the length that is given for a file is not one that it has, when that
/// is why it is refused.
fn not_long(refused: &Refused) -> Option<String> {
    let bytes = |made: &usize| if *made == 1 { "byte" } else { "bytes" };
    match refused {
        Refused::Length { given, made, most } => {
            let why = match (given < made, most == made) {
                (true, _) => "which of them go is not said".to_string(),
                // Nothing is added to them.
                (false, true) => "what follows them is not said".to_string(),
                (false, false) => format!("it is {most} at most"),
            };
            let bytes = bytes(made);
            Some(format!(
                "{given} is given, and the values make {made} {bytes}: {why}"
            ))
        }
        Refused::Pieces { given, made } => {
            let bytes = bytes(made);
            Some(format!(
                "{given} is given, and the values make {made} {bytes} with {REST}.bytes"
            ))
        }
        _ => None,
    }
}

fn told(lowered: &Lowered, parsed: &Parsed, refused: &Refused) -> String {
    let path = |field: &usize| path(lowered, parsed, *field);
    let number = |said: &Said, wanted: &i128| match said {
        Said::Size if *wanted == 1 => "take 1 byte".into(),
        Said::Size => format!("take {wanted} bytes"),
        Said::Count if *wanted == 1 => "have 1 element".into(),
        Said::Count => format!("have {wanted} elements"),
        Said::Position => format!("stand at {wanted}"),
        Said::Condition | Said::End => format!("hold: {}", *wanted == 1),
    };
    // An element of a field, or one of the fields of a structure that is
    // not there.
    let named = |field: &Option<usize>, number: &Option<usize>, name: &Option<String>| {
        let mut path = field.map_or(String::new(), |field| path(&field));
        if let Some(number) = number {
            path += &format!("[{number}]");
        }
        if let Some(name) = name {
            path += if path.is_empty() { "" } else { "." };
            path += name;
        }
        path
    };
    match refused {
        Refused::Value { field, why } => format!("{}: {why}", path(field)),
        Refused::Given { path, why } if path.is_empty() => why.clone(),
        Refused::Given { path, why } => format!("{path}: {why}"),
        Refused::Missing { field } => format!("{}: it is not given", path(field)),
        Refused::Stuck {
            field,
            said,
            is,
            wanted,
            why,
        } => {
            let does = number(said, wanted);
            format!(
                "{} would {does}, and its {said} is {is}: {why}",
                path(field)
            )
        }
        Refused::Twice {
            field,
            said,
            by,
            wanted,
        } => format!(
            "{} is asked to be {wanted} by the {said} of {}, and to be something else",
            path(field),
            path(by)
        ),
        Refused::Untrue {
            field,
            number,
            name,
            said,
            holds,
            expr,
            why,
        } => {
            let path = named(field, number, name);
            let why = why.map_or(String::new(), |why| format!(": {why}"));
            let told = match (said, holds) {
                (Said::End, true) => "is not the last, and what ends its list holds",
                (Said::End, false) => "is the last, and what ends its list does not hold",
                (_, true) => "is not there, and its condition holds",
                (_, false) => "is there, and its condition does not hold",
            };
            format!("{path} {told}: {expr}{why}")
        }
        Refused::Unlike {
            field,
            number,
            is_checksum,
            is_given,
            is,
            wanted,
        } => {
            let shown = |put| shown(lowered, parsed, *field, *is_checksum, put);
            let number = number.map(|number| format!("[{number}]"));
            let path = path(field) + &number.unwrap_or_default();
            let (is, wanted) = (shown(is), shown(wanted));
            match is_given {
                true => format!("{path} is given {is}, and {wanted} follows from the rest"),
                false => {
                    format!(
                        "{path} is asked to be {is} by what uses it, and {wanted} by its relation"
                    )
                }
            }
        }
        Refused::Overlap { field } => {
            format!("{}: its bytes are also those of another field", path(field))
        }
        Refused::Made { field } => {
            format!(
                "{}: its bytes are made by what cannot be undone",
                path(field)
            )
        }
        Refused::TooMuch {
            field,
            number,
            name,
        } => {
            let of = match named(field, number, name) {
                path if path.is_empty() => "what is said of the file cannot all be".into(),
                path => format!("{path}: what is said of it cannot be"),
            };
            format!("{of} worked out: more work than there is for this file")
        }
        Refused::OtherRest => format!("{REST}: {OTHER}"),
        Refused::Length { .. } | Refused::Pieces { .. } => {
            let why = not_long(refused).unwrap_or_default();
            format!("{REST}.size: {why}")
        }
        Refused::Endless => "sizes and positions that never settle".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use trame_core::computed::Works;
    use trame_testing::lowering::{described, library};

    use super::*;
    use crate::Engine;

    /// Bits, sizes that are known before the file is, places that instances
    /// ask for, and an array that is asked how long it is while it is read.
    const COMPUTES: &str = "
seq: [
  {id: count, type: b3}, {id: more, type: b5}, {id: len, type: u1}, {id: all, type: u1},
  {id: pairs, type: pair, repeat: expr, repeat-expr: count},
  {id: text, size: len, if: more > 0},
  {id: rest, type: rest}]
types:
  pair:
    seq: [{id: a, type: u1}, {id: b, type: u2}]
    instances: {place: {value: _io.pos}, of: {value: '_root.pairs.size + _sizeof'}}
  rest:
    seq: [{id: raw, size-eos: true}]
    instances: {near: {pos: 0, size: sizeof<pair> - 2, if: raw.size > 0}, seen: {value: 'near.size + raw.size'}}
instances:
  first: {value: 'pairs[0].a + pairs[0]._sizeof'}
  sum: {value: 'count * bitsizeof<pair> + all'}
";

    const SAYS_ONLY: &str = "
seq: [{id: len, type: u1}, {id: text, size: len % 4}, {id: rest, size-eos: true}]
";

    const FILES: [&[u8]; 5] = [
        b"\x21\x02\x09\x01\x02\x03hi",
        b"\x41\x01\x00\x01\x02\x03\x04\x05\x06there",
        b"\x20\x00\x01\x07\x08\x09",
        b"\x63\x03\xff123456789abcdef",
        b"\x2f\x00\x00\x00\x00\x00\x00",
    ];

    fn parser(description: &str) -> Parser {
        Parser::new(&library(&described(description)), Engine::Compiled).unwrap()
    }

    /// Reads the data of each file, makes it from that, and writes it back
    /// as it is.
    fn reads_and_writes(parser: &Parser) {
        for file in FILES {
            let fields = parser.fields(file).unwrap().expect("a match");
            let values = parser.values(file, &fields).unwrap();
            let made = parser.make(&Put::from(values.contents.root())).unwrap();
            assert_eq!(made.bytes, file);
            assert_eq!(parser.write(file, &[]).unwrap().bytes, file);
        }
    }

    fn works(parser: &Parser) -> Works {
        parser.writes(parser.described().unwrap()).works()
    }

    /// Steps that ran out are told of the field that they ran out at, and of
    /// the file where none is named.
    #[test]
    fn steps_that_ran_out_are_told_of_a_field_or_of_the_file() {
        let parser = parser(SAYS_ONLY);
        let fields = parser.fields(FILES[0]).unwrap().expect("a match");
        let told = |field| {
            let refused = Refused::TooMuch {
                field,
                number: None,
                name: None,
            };
            told(&parser.lowered, &fields, &refused)
        };
        const WHY: &str = "worked out: more work than there is for this file";
        assert_eq!(
            told(None),
            format!("what is said of the file cannot all be {WHY}")
        );
        assert_eq!(
            told(Some(1)),
            format!("text: what is said of it cannot be {WHY}")
        );
    }

    #[test]
    fn what_follows_from_a_description_alone_is_worked_out_once() {
        // The second has nothing that depends on the sizes of its types.
        for (description, lowerings) in [(COMPUTES, 1), (SAYS_ONLY, 0)] {
            let one = parser(description);
            for file in FILES {
                let fields = one.fields(file).unwrap().expect("a match");
                one.values(file, &fields).unwrap();
            }
            let read = one.computed().map(|known| known.works().all);
            reads_and_writes(&one);
            let once = works(&one);
            assert_eq!(once.lowerings, lowerings, "{once:?}");
            // What is written adds to what is kept for the files that are read.
            let both = one.computed().map(|known| known.works());
            assert!(both.is_none_or(|both| both.lowerings == lowerings));
            assert!(both.is_none_or(|both| Some(both.all) > read), "{read:?}");

            reads_and_writes(&one);
            assert_eq!(works(&one), once);

            // And by all that begin at the same time.
            let many = parser(description);
            thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| reads_and_writes(&many));
                }
            });
            assert_eq!(works(&many), once);
        }
    }
}
