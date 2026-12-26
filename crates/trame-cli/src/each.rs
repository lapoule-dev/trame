//! The elements of a file read one after the other, while it comes.
//!
//! A capture of a network is a header and then packets, and may have no end.
//! [`Parser::each`] reads one as it is given, in pieces of any size, and
//! gives each packet once the last of its bytes is there. What was read is
//! forgotten, but for the header: the header and the bytes of the packets
//! that are left are read as a file of their own.
//!
//! An element that is not whole is read again from its start when there is
//! more of it, once there are as many bytes as it is known to want. The
//! packets of a capture say how long they are, and are read once.
//!
//! A list may end at an element that a condition finds, as the chunks of an
//! image do. What comes after that one is not read, and
//! [`Each::after`] says where it is.
//!
//! Not every description can be read so: [`elements`] says which, and why
//! not. Those that can give the same elements as the whole file does.

use std::fmt;
use std::ops::Range;

use trame_core::computed::Uncomputed;
use trame_core::contents::Item;
use trame_core::lower::{Field, Given, LeftOut, Reading, Unexplained, lower_given};
use trame_core::model::Library;
use trame_core::model::elements::{Whole, elements};
use trame_core::plan::Parsed;

use crate::why::Why;
use crate::{Error, Failed, Parser, Units, batch};

/// Why a parser has no elements to give one by one.
#[derive(Debug)]
pub enum NotEach {
    /// The description does not allow it.
    Whole(Whole),
    /// The field that is asked for is not the one that they are in.
    Other {
        is: String,
    },
    /// The description of a format that the program carries is damaged.
    Damaged,
    Parser(Error),
}

impl fmt::Display for NotEach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotEach::Whole(whole) => write!(f, "the whole file is needed: {whole}"),
            NotEach::Other { is } => write!(f, "the elements that can be read alone are in {is}"),
            NotEach::Damaged => f.write_str("the description of this format is damaged"),
            NotEach::Parser(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for NotEach {}

/// An element of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    /// Its place among all those of the file.
    pub index: usize,
    /// Its data, as JSON.
    pub json: String,
}

/// What a piece of a file gave.
#[derive(Debug, Default)]
pub struct Read {
    pub elements: Vec<Element>,
    /// What is not in their data, and why, one line for each.
    pub told: Vec<String>,
    /// Why nothing more is read after them.
    pub stopped: Option<Stopped>,
}

/// Why reading stops: nothing more is read of the file.
#[derive(Debug)]
pub enum Stopped {
    /// What is there is not what the description says, or the file ends
    /// before it is whole: how many elements were read, and what stopped
    /// after them.
    Not {
        read: usize,
        why: Vec<String>,
    },
    Failed(Failed),
}

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stopped::Not { read, why } => {
                write!(f, "after {read} elements: {}", why.join(", "))
            }
            Stopped::Failed(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for Stopped {}

/// Reads the elements of one file: see [`Parser::each`].
pub struct Each<'p> {
    /// What reads a file as a whole, and says why one is not what it should.
    whole: &'p Parser,
    /// What reads the elements that are whole, and leaves the rest.
    parser: Parser,
    /// What reads the last one, when a condition says which it is: the one
    /// before leaves it.
    last: Option<Parser>,
    /// Whether the elements may end where the file does.
    is_to_end: bool,
    /// How many bytes came after the last element, once it was read.
    after: Option<usize>,
    field: String,
    /// The bytes before the first element, once they are there, then those
    /// that are not read yet.
    bytes: Vec<u8>,
    head: Option<usize>,
    /// How many bytes of the file are not in `bytes` any more.
    gone: usize,
    count: usize,
    /// How long `bytes` has to be for one more element to be whole.
    wants: usize,
    /// How long it has to be for this to be worked out again.
    look: usize,
}

impl Parser {
    /// Reads a file element by element, while it comes: those of its last
    /// field, which has to be `field` when one is given.
    pub fn each(&self, field: Option<&str>) -> Result<Each<'_>, NotEach> {
        let described = self.described().map_err(|_| NotEach::Damaged)?;
        let elements = elements(described).map_err(NotEach::Whole)?;
        if field.is_some_and(|field| field != elements.field) {
            return Err(NotEach::Other { is: elements.field });
        }
        let parser = |library: Library| {
            // They were given to the same type.
            let given = Given::of(&library, &self.params);
            let given = given.map_err(|_| NotEach::Damaged)?;
            let refused = |refused| NotEach::Parser(Error::Refused(refused));
            let lowered = lower_given(&given).map_err(refused)?;
            drop(given);
            let units = Units::new().side_by_side(batch::cores());
            let held = (library, lowered);
            let given = self.given.clone();
            let parser = Parser::start(held, given, self.engine, &self.functions, units);
            parser.map_err(NotEach::Parser)
        };
        Ok(Each {
            whole: self,
            parser: parser(elements.library)?,
            last: elements.last.map(parser).transpose()?,
            is_to_end: elements.is_to_end,
            after: None,
            field: elements.field,
            bytes: Vec::new(),
            head: None,
            gone: 0,
            count: 0,
            wants: 0,
            look: 0,
        })
    }
}

impl Each<'_> {
    /// The field that they are the elements of.
    pub fn field(&self) -> &str {
        &self.field
    }

    /// How many bytes are kept: those before the first element, and those
    /// that are not a whole element yet.
    pub fn kept(&self) -> usize {
        self.bytes.len()
    }

    /// The bytes of the file that came after its last element, which are not
    /// read: none while there may be another element.
    pub fn after(&self) -> Range<usize> {
        let end = self.gone + self.bytes.len();
        end..end + self.after.unwrap_or(0)
    }

    /// The elements that are whole once these bytes are there, after those
    /// that were given before.
    pub fn more(&mut self, bytes: &[u8]) -> Read {
        let mut read = Read::default();
        if let Some(after) = &mut self.after {
            *after += bytes.len();
            return read;
        }
        self.bytes.extend(bytes);
        let went = self.go_on(&mut read).and_then(|()| self.wait());
        read.stopped = went.err();
        read
    }

    /// Reads what elements there are, and then the one that ends them.
    fn go_on(&mut self, read: &mut Read) -> Result<(), Stopped> {
        if self.bytes.len() < self.wants {
            return Ok(());
        }
        self.read_by(false, read)?;
        if let (Some(_), Some(head)) = (&self.last, self.head)
            && self.bytes.len() > head
            && self.read_by(true, read)?
        {
            self.after = Some(self.bytes.len() - head);
            self.bytes.truncate(head);
        }
        Ok(())
    }

    /// Reads what elements there are before the last one, or the last one:
    /// not when what is there is not whole, or is something else.
    fn read_by(&mut self, is_last: bool, read: &mut Read) -> Result<bool, Stopped> {
        let failed = |why| Stopped::Failed(Failed::Run(why));
        let by = match &self.last {
            Some(last) if is_last => last,
            _ => &self.parser,
        };
        let Some(fields) = by.fields(&self.bytes).map_err(failed)? else {
            return Ok(false);
        };
        let head = match self.head {
            Some(head) => head,
            None => self.start(&fields),
        };
        let mut count = 0;
        if fields.end > head || self.head.is_none() {
            let more = self.read(by, &fields)?;
            count = more.elements.len();
            read.elements.extend(more.elements);
            read.told.extend(more.told);
        }
        if fields.end > head {
            self.bytes.drain(head..fields.end);
            self.gone += fields.end - head;
            self.count += count;
            (self.wants, self.look) = (0, 0);
        }
        self.head = Some(head);
        Ok(true)
    }

    /// Says that no more bytes come: how many elements there were, or what
    /// the file ends in.
    pub fn end(self) -> Result<usize, Stopped> {
        let is_between = self.head == Some(self.bytes.len());
        let is_over = self.after.is_some() || self.is_to_end && self.count > 0;
        if is_between && is_over {
            return Ok(self.count);
        }
        let failed = |why| Stopped::Failed(Failed::Run(why));
        match self.whole.explain(&self.bytes).map_err(failed)? {
            // It has no elements, and needs none.
            None if is_between => Ok(self.count),
            // It is not whole, whatever is told of it.
            why => Err(self.not(why)),
        }
    }

    /// Where the first element starts, or would.
    fn start(&self, fields: &Parsed) -> usize {
        let mut next = 0;
        while let Some(span) = fields.spans.get(next) {
            let field = self.parser.lowered().fields.get(span.field as usize);
            let is_field = |field: &Field| {
                field.name == self.field
                    && matches!(field.reading, Reading::Array | Reading::Column { .. })
            };
            if field.is_some_and(is_field) {
                return span.start as usize;
            }
            next += 1 + span.inside as usize;
        }
        fields.end
    }

    fn read(&self, by: &Parser, fields: &Parsed) -> Result<Read, Stopped> {
        let values = by.values(&self.bytes, fields);
        let values = values.map_err(Stopped::Failed)?;
        let all = values.contents.root().get(&self.field);
        let items = || -> Box<dyn Iterator<Item = Item<'_>>> {
            match all.and_then(|all| Some((all, all.as_column()?))) {
                Some((all, column)) => {
                    Box::new((0..column.len()).filter_map(move |at| all.nth(at)))
                }
                None => Box::new(all.and_then(|all| all.as_list()).into_iter().flatten()),
            }
        };
        let elements = items().enumerate().map(|(at, item)| Element {
            index: self.count + at,
            json: item.to_string(),
        });
        let left = values.left_out.iter().filter(|one| self.is_new(&one.path));
        let left = left.map(|one| {
            let path = self.placed(&one.path);
            format!(
                "left out: {}",
                LeftOut {
                    path,
                    ..one.clone()
                }
            )
        });
        let not = values.uncomputed.iter();
        let not = not.filter(|one| self.is_new(&one.path)).map(|one| {
            let path = self.placed(&one.path);
            format!(
                "not computed: {}",
                Uncomputed {
                    path,
                    ..one.clone()
                }
            )
        });
        let unexplained = by.unexplained(fields).into_iter();
        let unexplained = unexplained.filter(|one| self.is_new(&one.path)).map(|one| {
            let path = self.placed(&one.path);
            format!("nothing explains {}", Unexplained { path, ..one })
        });
        Ok(Read {
            elements: elements.collect(),
            told: left.chain(not).chain(unexplained).collect(),
            stopped: None,
        })
    }

    /// Looks for why nothing more is read: more bytes may be wanted, or
    /// what is there is not what it should be, whatever comes after.
    fn wait(&mut self) -> Result<(), Stopped> {
        let long = self.bytes.len();
        if self.head == Some(long) || long < self.wants.max(self.look) {
            return Ok(());
        }
        // Less often when there is more to read each time.
        self.look = long + long / 16;
        let failed = |why| Stopped::Failed(Failed::Run(why));
        match self.whole.explain(&self.bytes).map_err(failed)? {
            Some(Why {
                wants: Some(wants), ..
            }) => self.wants = wants,
            None => {}
            why => return Err(self.not(why)),
        }
        Ok(())
    }

    /// What is told of bytes that are no element, by where they are in the
    /// file.
    fn not(&self, why: Option<Why>) -> Stopped {
        let why = why.map(|mut why| {
            let gone = |at: u64| match at as usize >= self.head.unwrap_or(0) {
                true => at + self.gone as u64,
                false => at,
            };
            match &mut why.decoded {
                Some((start, end)) => (*start, *end) = (gone(*start), gone(*end)),
                None if !why.made => why.at = gone(why.at as u64) as usize,
                None => {}
            }
            for one in &mut why.tries {
                one.field = self.placed(&one.field);
                one.after = one.after.take().map(|after| self.placed(&after));
            }
            why.lines()
        });
        Stopped::Not {
            read: self.count,
            why: why.unwrap_or_else(|| vec!["the file ends within an element".into()]),
        }
    }

    /// Whether a path is one of an element, or of what is before them the
    /// first time that it is read: it is there again each time.
    fn is_new(&self, path: &str) -> bool {
        self.head.is_none() || self.inside(path).is_some()
    }

    /// The number of the element that a path goes through, among those that
    /// are read together, and what is after it.
    fn inside<'a>(&self, path: &'a str) -> Option<(usize, &'a str)> {
        let path = path.strip_prefix(&self.field)?.strip_prefix('/')?;
        let (number, after) = path.split_at(path.find('/').unwrap_or(path.len()));
        Some((number.parse().ok()?, after))
    }

    /// The path of something in the whole file.
    fn placed(&self, path: &str) -> String {
        match self.inside(path) {
            Some((number, after)) => format!("{}/{}{after}", self.field, self.count + number),
            None => path.into(),
        }
    }
}
