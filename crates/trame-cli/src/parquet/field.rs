//! The schema of a file that is written: made of fields, or that of a file
//! that is there.

use std::ops::Range;

use super::Error;
use super::schema::{Leaf, leaves};
use super::source::Source;
use super::thrift::{self, bad};
use super::tree::{Struct, Tree};

/// The type of the values of a column, as they are stored. The number of each
/// is the one that the format gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Physical {
    Boolean,
    Int32,
    Int64,
    Int96,
    Float,
    Double,
    Bytes,
    /// Bytes of this length.
    Fixed(usize),
}

impl Physical {
    fn number(self) -> i64 {
        match self {
            Physical::Boolean => 0,
            Physical::Int32 => 1,
            Physical::Int64 => 2,
            Physical::Int96 => 3,
            Physical::Float => 4,
            Physical::Double => 5,
            Physical::Bytes => 6,
            Physical::Fixed(_) => 7,
        }
    }
}

/// The unit of a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Millis,
    Micros,
    Nanos,
}

/// What values or groups mean: the LogicalType of the format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logical {
    String,
    Map,
    List,
    Enum,
    Decimal {
        precision: u32,
        scale: u32,
    },
    Date,
    Time {
        utc: bool,
        unit: Unit,
    },
    Timestamp {
        utc: bool,
        unit: Unit,
    },
    Integer {
        bits: u8,
        signed: bool,
    },
    /// A column that is always null.
    Unknown,
    Json,
    Bson,
    Uuid,
    Float16,
}

impl Logical {
    /// Whether this says something of a type, and of which: nothing for that
    /// of a group.
    fn suits(self, physical: Option<Physical>) -> bool {
        use Physical::{Bytes, Fixed, Int32, Int64};
        let Some(physical) = physical else {
            return matches!(self, Logical::Map | Logical::List);
        };
        match self {
            Logical::Map | Logical::List => false,
            Logical::String | Logical::Enum | Logical::Json | Logical::Bson => physical == Bytes,
            Logical::Decimal { precision, scale } => {
                let most = match physical {
                    Int32 => 9,
                    Int64 => 18,
                    Bytes => u32::MAX,
                    // The digits of the greatest number of so many bytes.
                    Fixed(width) => {
                        let bits = (8 * width as u64).saturating_sub(1).min(1 << 20);
                        (bits as f64 * 2f64.log10()) as u32
                    }
                    _ => 0,
                };
                (1..=most).contains(&precision) && scale <= precision
            }
            Logical::Date => physical == Int32,
            Logical::Time {
                unit: Unit::Millis, ..
            } => physical == Int32,
            Logical::Time { .. } => physical == Int64,
            Logical::Timestamp { .. } => matches!(physical, Int64 | Fixed(12)),
            Logical::Integer { bits: 64, .. } => physical == Int64,
            Logical::Integer { bits, .. } => matches!(bits, 8 | 16 | 32) && physical == Int32,
            Logical::Unknown => true,
            Logical::Uuid => physical == Fixed(16),
            Logical::Float16 => physical == Fixed(2),
        }
    }

    /// The ConvertedType that stood for it before, which older readers know.
    fn converted(self, physical: Option<Physical>) -> Option<i64> {
        Some(match self {
            Logical::String => 0,
            Logical::Map => 1,
            Logical::List => 3,
            Logical::Enum => 4,
            Logical::Decimal { .. } => 5,
            Logical::Date => 6,
            Logical::Time {
                unit: Unit::Millis, ..
            } => 7,
            Logical::Time {
                unit: Unit::Micros, ..
            } => 8,
            Logical::Timestamp { .. } if physical != Some(Physical::Int64) => return None,
            Logical::Timestamp {
                unit: Unit::Millis, ..
            } => 9,
            Logical::Timestamp {
                unit: Unit::Micros, ..
            } => 10,
            Logical::Integer { bits, signed } => {
                let first = if signed { 15 } else { 11 };
                first + i64::from(bits.trailing_zeros()) - 3
            }
            Logical::Json => 19,
            Logical::Bson => 20,
            Logical::Time { .. }
            | Logical::Timestamp { .. }
            | Logical::Unknown
            | Logical::Uuid
            | Logical::Float16 => return None,
        })
    }

    fn structure(self) -> Struct {
        let none = Struct::default;
        let time = |utc, unit| {
            let unit = match unit {
                Unit::Millis => 1,
                Unit::Micros => 2,
                Unit::Nanos => 3,
            };
            none()
                .with_flag(1, utc)
                .with_struct(2, none().with_struct(unit, none()))
        };
        let (number, says) = match self {
            Logical::String => (1, none()),
            Logical::Map => (2, none()),
            Logical::List => (3, none()),
            Logical::Enum => (4, none()),
            Logical::Decimal { precision, scale } => {
                let scale = none().with_int(1, scale.into());
                (5, scale.with_int(2, precision.into()))
            }
            Logical::Date => (6, none()),
            Logical::Time { utc, unit } => (7, time(utc, unit)),
            Logical::Timestamp { utc, unit } => (8, time(utc, unit)),
            Logical::Integer { bits, signed } => {
                (10, none().with(1, 3, Tree::Byte(bits)).with_flag(2, signed))
            }
            Logical::Unknown => (11, none()),
            Logical::Json => (12, none()),
            Logical::Bson => (13, none()),
            Logical::Uuid => (14, none()),
            Logical::Float16 => (15, none()),
        };
        none().with_struct(number, says)
    }
}

/// How often a field is there in what holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Often {
    Once,
    AtMostOnce,
    AnyTimes,
}

/// A column, or a group of fields: there once in what holds it, unless it is
/// said to be optional or repeated.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    name: String,
    often: Often,
    holds: Result<Physical, Vec<Field>>,
    logical: Option<Logical>,
    id: Option<i32>,
}

impl Field {
    pub fn column(name: impl Into<String>, physical: Physical) -> Field {
        Field {
            name: name.into(),
            often: Often::Once,
            holds: Ok(physical),
            logical: None,
            id: None,
        }
    }

    pub fn group(name: impl Into<String>, fields: Vec<Field>) -> Field {
        Field {
            name: name.into(),
            often: Often::Once,
            holds: Err(fields),
            logical: None,
            id: None,
        }
    }

    /// A list as the format asks for it: `name.list.element`, where the
    /// element is this field under that name.
    pub fn list(name: impl Into<String>, element: Field) -> Field {
        let element = Field {
            name: "element".into(),
            ..element
        };
        let list = Field::group("list", vec![element]).repeated();
        Field::group(name, vec![list]).means(Logical::List)
    }

    /// It may be null.
    pub fn optional(self) -> Field {
        Field {
            often: Often::AtMostOnce,
            ..self
        }
    }

    /// It is there any number of times.
    pub fn repeated(self) -> Field {
        Field {
            often: Often::AnyTimes,
            ..self
        }
    }

    pub fn means(self, logical: Logical) -> Field {
        Field {
            logical: Some(logical),
            ..self
        }
    }

    /// The number that a schema gives to it.
    pub fn id(self, id: i32) -> Field {
        Field {
            id: Some(id),
            ..self
        }
    }

    fn write(&self, within: &str, out: &mut Vec<Struct>) -> Result<(), Error> {
        let name = match within {
            "" => self.name.clone(),
            _ => format!("{within}.{}", self.name),
        };
        let physical = self.holds.as_ref().ok().copied();
        let mut element = Struct::default();
        if let Some(physical) = physical {
            element = element.with_int(1, physical.number());
            if let Physical::Fixed(width) = physical {
                let width = i32::try_from(width).ok().filter(|width| *width > 0);
                let width = width.ok_or_else(|| bad(format!("{name}: bytes of no length")))?;
                element = element.with_int(2, width.into());
            }
        }
        let often = match self.often {
            Often::Once => 0,
            Often::AtMostOnce => 1,
            Often::AnyTimes => 2,
        };
        element = element.with_int(3, often).with_bytes(4, &self.name[..]);
        if let Err(fields) = &self.holds {
            if fields.is_empty() {
                return Err(bad(format!("{name}: a group that holds nothing")));
            }
            element = element.with_int(5, fields.len() as i64);
        }
        if let Some(logical) = self.logical {
            if !logical.suits(physical) {
                let what = match physical {
                    Some(physical) => format!("values of the type {physical:?}"),
                    None => "a group".into(),
                };
                return Err(bad(format!("{name}: {logical:?} is not said of {what}")));
            }
            if let Some(converted) = logical.converted(physical) {
                element = element.with_int(6, converted);
            }
            if let Logical::Decimal { precision, scale } = logical {
                element = element
                    .with_int(7, scale.into())
                    .with_int(8, precision.into());
            }
            element = element.with_struct(10, logical.structure());
        }
        if let Some(id) = self.id {
            element = element.with_int(9, id.into());
        }
        out.push(element);
        within_group(
            &name,
            self.holds.as_ref().err().map_or(&[], |fields| fields),
            out,
        )
    }
}

fn within_group(name: &str, fields: &[Field], out: &mut Vec<Struct>) -> Result<(), Error> {
    for (at, field) in fields.iter().enumerate() {
        if fields[..at].iter().any(|other| other.name == field.name) {
            let of = if name.is_empty() { "the schema" } else { name };
            return Err(bad(format!("{of}: two fields named {}", field.name)));
        }
        field.write(name, out)?;
    }
    Ok(())
}

/// The columns of a file, and the groups that hold them.
pub struct Schema {
    /// As the footer has them.
    pub(super) elements: Vec<Struct>,
    pub(super) leaves: Vec<Leaf>,
    /// The names that lead to each column.
    pub(super) paths: Vec<Vec<Vec<u8>>>,
    pub(super) groups: Vec<Group>,
}

/// A group that may be missing or that is there several times.
pub struct Group {
    pub name: String,
    pub repeated: bool,
    /// The level of what it holds, when it is there.
    pub level: u8,
    /// How many lists hold it.
    pub depth: usize,
    /// The numbers of the columns in it.
    pub leaves: Range<usize>,
}

impl Schema {
    /// The schema that has these fields.
    pub fn new(fields: &[Field]) -> Result<Schema, Error> {
        let root = Struct::default().with_bytes(4, "schema");
        let mut elements = vec![root.with_int(5, fields.len() as i64)];
        within_group("", fields, &mut elements)?;
        Schema::from(elements)
    }

    /// The schema of a file.
    pub fn of(file: &(impl Source + ?Sized)) -> Result<Schema, Error> {
        Schema::from(super::footer(file)?.list(2).cloned().collect())
    }

    /// The names of its columns, in their order.
    pub fn columns(&self) -> impl ExactSizeIterator<Item = &str> {
        self.leaves.iter().map(|leaf| &leaf.name[..])
    }

    pub(super) fn from(elements: Vec<Struct>) -> Result<Schema, Error> {
        // The reader says what the columns are.
        let schema = Struct::default().with_structs(2, elements.clone());
        let leaves = thrift::structure(&schema.bytes(), |schema, _| leaves(schema.need(2)?))?;
        let (paths, groups) = held(&elements);
        Ok(Schema {
            elements,
            leaves,
            paths,
            groups,
        })
    }
}

type Held = (Vec<Vec<Vec<u8>>>, Vec<Group>);

/// The names that lead to each column, and the groups that may be missing or
/// repeated, each before those that it holds. The reader has read the schema:
/// it is a tree, and no deeper than its bound.
fn held(elements: &[Struct]) -> Held {
    let mut out = (Vec::new(), Vec::new());
    let mut elements = elements.iter();
    if let Some(root) = elements.next() {
        let children = root.int(5).unwrap_or(0);
        hold(children, &mut elements, (&mut Vec::new(), 0, 0), &mut out);
    }
    out
}

fn hold<'s>(
    children: i64,
    elements: &mut impl Iterator<Item = &'s Struct>,
    (path, level, depth): (&mut Vec<Vec<u8>>, u8, usize),
    out: &mut Held,
) {
    for _ in 0..children {
        let Some(element) = elements.next() else {
            return;
        };
        path.push(match element.get(4) {
            Some(Tree::Binary(name)) => name.clone(),
            _ => Vec::new(),
        });
        match element.int(5).filter(|children| *children > 0) {
            None => out.0.push(path.clone()),
            Some(children) => {
                let often = element.int(3).unwrap_or(0);
                let (repeated, level) = (often == 2, level + u8::from(often != 0));
                let (first, at) = (out.0.len(), out.1.len());
                if often != 0 {
                    out.1.push(Group {
                        name: String::from_utf8_lossy(&path.join(&b'.')).into(),
                        repeated,
                        level,
                        depth,
                        leaves: first..first,
                    });
                }
                let depth = depth + usize::from(repeated);
                hold(children, elements, (path, level, depth), out);
                if often != 0 {
                    out.1[at].leaves.end = out.0.len();
                }
            }
        }
        path.pop();
    }
}
