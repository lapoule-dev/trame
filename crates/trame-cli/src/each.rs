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
//! Not every description can be read so: [`elements`] says which, and why
//! not. Those that can give the same elements as the whole file does.

use std::fmt;

use trame_core::computed::Uncomputed;
use trame_core::contents::Item;
use trame_core::lower::{Field, Given, LeftOut, Reading, lower_given};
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
        let elements = elements(&described).map_err(NotEach::Whole)?;
        if field.is_some_and(|field| field != elements.field) {
            return Err(NotEach::Other { is: elements.field });
        }
        // They were given to the same type.
        let given = Given::of(&elements.library, &self.params);
        let given = given.map_err(|_| NotEach::Damaged)?;
        let refused = |refused| NotEach::Parser(Error::Refused(refused));
        let lowered = lower_given(&given).map_err(refused)?;
        let units = Units::new().side_by_side(batch::cores());
        let held = (elements.library.clone(), lowered);
        let parser = Parser::start(
            held,
            self.given.clone(),
            self.engine,
            &self.functions,
            units,
        );
        Ok(Each {
            whole: self,
            parser: parser.map_err(NotEach::Parser)?,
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

    /// The elements that are whole once these bytes are there, after those
    /// that were given before.
    pub fn more(&mut self, bytes: &[u8]) -> Read {
        self.bytes.extend(bytes);
        let mut read = Read::default();
        let went = self.go_on(&mut read).and_then(|()| self.wait());
        read.stopped = went.err();
        read
    }

    /// Reads what elements there are.
    fn go_on(&mut self, read: &mut Read) -> Result<(), Stopped> {
        if self.bytes.len() < self.wants {
            return Ok(());
        }
        let failed = |why| Stopped::Failed(Failed::Run(why));
        let Some(fields) = self.parser.fields(&self.bytes).map_err(failed)? else {
            return Ok(());
        };
        let head = match self.head {
            Some(head) => head,
            None => self.start(&fields),
        };
        if fields.end > head || self.head.is_none() {
            *read = self.read(&fields)?;
        }
        if fields.end > head {
            self.bytes.drain(head..fields.end);
            self.gone += fields.end - head;
            self.count += read.elements.len();
            (self.wants, self.look) = (0, 0);
        }
        self.head = Some(head);
        Ok(())
    }

    /// Says that no more bytes come: how many elements there were, or what
    /// the file ends in.
    pub fn end(self) -> Result<usize, Stopped> {
        if self.head == Some(self.bytes.len()) {
            return Ok(self.count);
        }
        let failed = |why| Stopped::Failed(Failed::Run(why));
        let why = self.whole.explain(&self.bytes).map_err(failed)?;
        // It is not whole, whatever is told of it.
        Err(self.not(why))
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

    fn read(&self, fields: &Parsed) -> Result<Read, Stopped> {
        let values = self.parser.values(&self.bytes, fields);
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
        Ok(Read {
            elements: elements.collect(),
            told: left.chain(not).collect(),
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
