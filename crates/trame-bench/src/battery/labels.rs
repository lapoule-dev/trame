//! What is known of each byte of a file of the battery: the field it is of,
//! the kind of that field, and what it is for.
//!
//! Where fields start and end, and what kind each is, come from the truth
//! itself: the leaves of the file under it ([`trame_cli::Parser::leaves`]),
//! which a run of the engine gives and which ask nothing of what a
//! description costs. What a field is for comes from who drew the
//! format, which knows it ([`Format::roles`]). A byte has one label: where
//! several leaves cover it, as bit fields of one byte do, or what is read at
//! a position and again in sequence, it is of the first.
//!
//! A label is a field, by the one rule that says what a field is
//! ([`parts`]): the numbers of an array are one label, and so are the bit
//! fields that share bytes.
//!
//! The body of a field under a `process` or under a layer is in the file
//! as its encoding: no leaf of the truth is told of those bytes, since what
//! the truth reads there is in the stream that was decoded. Such a body is
//! one part, labelled `encoded`, a payload and not padding
//! ([`super::format::encoded`]). What is inside it is not labelled.

use serde::Serialize;
use trame_cli::Leaf;
use trame_core::prim::Prim;

use super::format::{Coded, Format, Unread, encoded};
use super::piece::Role;

/// The kind of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Number,
    Bits,
    Bytes,
    Text,
    Constant,
    /// A body as it stands in the file, under a `process` or a layer.
    Encoded,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Number => "number",
            Kind::Bits => "bits",
            Kind::Bytes => "bytes",
            Kind::Text => "text",
            Kind::Constant => "constant",
            Kind::Encoded => "encoded",
        }
    }

    /// The kind of a leaf, by what it is said to be ([`Leaf::what`]).
    pub fn of(what: &str) -> Kind {
        let bits = |what: &str| {
            let width = what.strip_prefix('b').unwrap_or("");
            !width.is_empty() && width.bytes().all(|byte| byte.is_ascii_digit())
        };
        let element = what.strip_prefix("array of ").unwrap_or(what);
        match what {
            "constant" => Kind::Constant,
            "text" => Kind::Text,
            _ if bits(what) => Kind::Bits,
            _ if Prim::from_name(element).is_some() => Kind::Number,
            _ => Kind::Bytes,
        }
    }
}

/// What is judged of a boundary strictly inside a field of the truth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inside {
    /// The field is one: a boundary inside it is wrong.
    #[default]
    Whole,
    /// An array of plain numbers of so many bytes each: a boundary
    /// between two of them is not judged, one inside a number is wrong.
    Elements(usize),
    /// An encoded body: nothing inside it is judged, since what is there
    /// is read in the stream that is decoded from it, not in the file.
    Encoded,
}

/// Bytes of a file that belong together, a field: those of one leaf, of
/// the numbers of an array, of bit fields that share bytes, an encoded
/// body, or bytes that no leaf covers ([`parts`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub start: usize,
    pub end: usize,
    /// The place of the leaf among the leaves, the first when the field
    /// is of several: none for an encoded body and for bytes that no leaf
    /// covers.
    pub leaf: Option<usize>,
    pub inside: Inside,
}

impl Part {
    /// Whether a boundary at this place is inside the field and is not
    /// judged: neither asked of a candidate nor counted against it.
    pub fn unjudged(&self, at: usize) -> bool {
        let inside = self.start < at && at < self.end;
        match self.inside {
            Inside::Whole => false,
            Inside::Elements(size) => inside && size > 0 && (at - self.start).is_multiple_of(size),
            Inside::Encoded => inside,
        }
    }
}

/// Who has a byte of a file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    None,
    Leaf(usize),
    Coded(usize),
}

/// The size of the numbers of a leaf that is a number or an array of them.
fn number(leaf: &Leaf) -> Option<usize> {
    let element = leaf.what.strip_prefix("array of ").unwrap_or(&leaf.what);
    Prim::from_name(element).map(Prim::size)
}

/// What a part is with the field before it, when the two are one field:
/// numbers of one array, or bit fields that share a byte. `reach` is where
/// the leaves of the field before end.
fn joined(leaves: &[Leaf], before: &Part, part: &Part, reach: u64) -> Option<Inside> {
    let (first, next) = (&leaves[before.leaf?], &leaves[part.leaf?]);
    let bits = |leaf: &Leaf| Kind::of(&leaf.what) == Kind::Bits;
    if bits(first) && bits(next) {
        return (next.start < reach).then_some(Inside::Whole);
    }
    // The numbers of an array are leaves of one field of the description,
    // one after the other, each of the bytes of one number.
    let size = number(next).filter(|size| Some(*size) == number(first))?;
    let whole = (part.start, part.end) == (next.start as usize, next.end as usize);
    let alike = first.path == next.path && first.what == next.what;
    let from_first = before.start == first.start as usize;
    let in_step = from_first && (part.start - before.start).is_multiple_of(size);
    (whole && alike && in_step && before.inside != Inside::Encoded)
        .then_some(Inside::Elements(size))
}

/// The fields of a file of `len` bytes: parts that follow one another from
/// the first byte to the last, none empty. The rule is one, for the truth
/// and for a candidate:
///
/// - a byte is of the encoded body that it is in, else of the first leaf
///   that covers it, and the bytes of one leaf that follow one another are
///   a field;
/// - the numbers of an array of plain numbers are one field, whether the
///   description reads them as a column, in one leaf, or one at a time, in
///   leaves of the same field that follow one another;
/// - bit fields are one field from a byte boundary to the next byte
///   boundary where one of them ends: those that share a byte are
///   together;
/// - an encoded body is one field;
/// - bytes that no leaf covers, as what ends a text, are a field.
pub fn parts(len: usize, leaves: &[Leaf], coded: &[Coded]) -> Vec<Part> {
    let mut owner = vec![Owner::None; len];
    for (index, body) in coded.iter().enumerate() {
        let bytes = owner.get_mut(body.start..body.end.min(len));
        bytes.unwrap_or_default().fill(Owner::Coded(index));
    }
    for (index, leaf) in leaves.iter().enumerate() {
        let (start, end) = (leaf.start as usize, (leaf.end as usize).min(len));
        for byte in owner.get_mut(start..end).unwrap_or_default() {
            if *byte == Owner::None {
                *byte = Owner::Leaf(index);
            }
        }
    }
    let mut runs: Vec<(Part, Owner)> = Vec::new();
    for (at, owner) in owner.into_iter().enumerate() {
        match runs.last_mut() {
            Some((last, of)) if *of == owner => last.end = at + 1,
            _ => {
                let part = Part {
                    start: at,
                    end: at + 1,
                    leaf: match owner {
                        Owner::Leaf(leaf) => Some(leaf),
                        _ => None,
                    },
                    inside: match owner {
                        Owner::Coded(_) => Inside::Encoded,
                        _ => Inside::Whole,
                    },
                };
                runs.push((part, owner));
            }
        }
    }
    let mut parts: Vec<Part> = Vec::new();
    let mut reach = 0;
    for (mut part, _) in runs {
        let leaf = part.leaf.map(|leaf| &leaves[leaf]);
        let joins = parts
            .last()
            .and_then(|last| joined(leaves, last, &part, reach));
        match (parts.last_mut(), joins) {
            (Some(last), Some(inside)) => {
                last.end = part.end;
                last.inside = inside;
                reach = reach.max(leaf.map_or(0, |leaf| leaf.end));
            }
            _ => {
                // A column is an array of numbers in one leaf.
                let column = |leaf: &&Leaf| {
                    let all = (leaf.start as usize, leaf.end as usize) == (part.start, part.end);
                    all && leaf.what.starts_with("array of ")
                };
                if let Some(size) = leaf.filter(column).and_then(number) {
                    part.inside = Inside::Elements(size);
                }
                reach = leaf.map_or(0, |leaf| leaf.end);
                parts.push(part);
            }
        }
    }
    parts
}

/// The fields of a file under a description, or why it does not read the
/// file ([`super::format::read`]).
pub fn fields(parser: &trame_cli::Parser, file: &[u8]) -> Result<Vec<Part>, Unread> {
    let leaves = super::format::read(parser, file)?;
    Ok(parts(file.len(), &leaves, &encoded(parser, file)))
}

/// What is known of some bytes of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Label {
    pub start: usize,
    pub end: usize,
    /// The path of the field in the truth; empty for bytes that no field
    /// reads.
    pub field: String,
    pub kind: Kind,
    pub role: Role,
}

/// The path of a field without the types that a composite was given.
pub fn plain_path(path: &str) -> String {
    match (path.find('<'), path.rfind('>')) {
        (Some(open), Some(close)) if open < close => {
            format!("{}{}", &path[..open], &path[close + 1..])
        }
        _ => path.to_string(),
    }
}

impl Format {
    /// What was said that a leaf of the truth is for.
    fn said(&self, leaf: &Leaf) -> Option<&Role> {
        self.roles.get(&plain_path(&leaf.path))
    }

    /// What a field of the truth is for, by its first leaf. Bit fields
    /// that are one field are for what the first of them that is said to
    /// be for something is for: a byte of flags is a flag whichever of its
    /// bits is read first.
    fn role_of(&self, part: &Part, leaf: &Leaf, leaves: &[Leaf]) -> Role {
        let bits = |leaf: &&Leaf| Kind::of(&leaf.what) == Kind::Bits;
        let here =
            |leaf: &&Leaf| (leaf.start as usize) < part.end && part.start < leaf.end as usize;
        let together = leaves.iter().filter(bits).filter(here);
        let said = together.filter_map(|leaf| self.said(leaf)).next();
        match (bits(&leaf), said) {
            (true, Some(role)) => *role,
            _ => self.role(leaf),
        }
    }

    /// What a leaf of the truth is for: what who drew the format said of
    /// its field, else a constant is a magic, bytes that no field reads are
    /// padding, and anything else is a payload.
    pub fn role(&self, leaf: &Leaf) -> Role {
        let said = self.said(leaf);
        match (said, leaf.what.as_str()) {
            (Some(role), _) => *role,
            (None, "constant") => Role::Magic,
            (None, "gap") => Role::Padding,
            (None, _) => Role::Payload,
        }
    }

    /// One label for each byte of a file, from its leaves under the truth
    /// and from what the truth decodes: labels that follow one another
    /// from the first byte to the last.
    pub fn labels(&self, file: &[u8], leaves: &[Leaf]) -> Vec<Label> {
        let coded = encoded(self.reader(), file);
        let body = |part: &Part| coded.iter().find(|body| body.start == part.start);
        let label = |part: Part| match (part.inside, part.leaf.map(|leaf| &leaves[leaf])) {
            (Inside::Encoded, _) => Label {
                start: part.start,
                end: part.end,
                field: body(&part).map_or_else(String::new, |body| body.field.clone()),
                kind: Kind::Encoded,
                role: Role::Payload,
            },
            (_, Some(leaf)) => Label {
                start: part.start,
                end: part.end,
                field: leaf.path.clone(),
                kind: Kind::of(&leaf.what),
                role: self.role_of(&part, leaf, leaves),
            },
            (_, None) => Label {
                start: part.start,
                end: part.end,
                field: String::new(),
                kind: Kind::Bytes,
                role: Role::Padding,
            },
        };
        let parts = parts(file.len(), leaves, &coded);
        parts.into_iter().map(label).collect()
    }
}

/// Labels as lines of text: where the bytes start and end, the field, its
/// kind and what it is for, between tabs.
pub fn written(labels: &[Label]) -> String {
    let line = |label: &Label| {
        let (kind, role) = (label.kind.name(), label.role.name());
        let Label {
            start, end, field, ..
        } = label;
        format!("{start}\t{end}\t{field}\t{kind}\t{role}\n")
    };
    labels.iter().map(line).collect()
}
