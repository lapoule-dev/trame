//! What is known of each byte of a file of the battery: the field it is of,
//! the kind of that field, and what it is for.
//!
//! Where fields start and end, and what kind each is, come from the truth
//! itself: what paid the bytes of the file under it
//! ([`trame_score::leaves`]). What a field is for comes from who drew the
//! format, which knows it ([`Format::roles`]). A byte has one label: where
//! several leaves cover it, as bit fields of one byte do, or what is read at
//! a position and again in sequence, it is of the first.

use serde::Serialize;
use trame_core::prim::Prim;
use trame_score::Leaf;

use super::format::Format;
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
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Number => "number",
            Kind::Bits => "bits",
            Kind::Bytes => "bytes",
            Kind::Text => "text",
            Kind::Constant => "constant",
        }
    }

    /// The kind of a leaf, by what the scorer says it is.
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

/// Bytes of a file that belong together: those of one leaf, or bytes that
/// no leaf covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub start: usize,
    pub end: usize,
    /// The place of the leaf among the leaves.
    pub leaf: Option<usize>,
}

/// The bytes of a file of `len` bytes, each with the first leaf that covers
/// it: parts that follow one another from the first byte to the last, none
/// empty.
pub fn parts(len: usize, leaves: &[Leaf]) -> Vec<Part> {
    const NONE: usize = usize::MAX;
    let mut owner = vec![NONE; len];
    for (index, leaf) in leaves.iter().enumerate() {
        let (start, end) = (leaf.start as usize, (leaf.end as usize).min(len));
        for byte in owner.get_mut(start..end).unwrap_or_default() {
            if *byte == NONE {
                *byte = index;
            }
        }
    }
    let mut parts: Vec<Part> = Vec::new();
    for (at, leaf) in owner.into_iter().enumerate() {
        let leaf = (leaf != NONE).then_some(leaf);
        match parts.last_mut() {
            Some(last) if last.leaf == leaf => last.end = at + 1,
            _ => parts.push(Part {
                start: at,
                end: at + 1,
                leaf,
            }),
        }
    }
    parts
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
    /// What a leaf of the truth is for: what who drew the format said of
    /// its field, else a constant is a magic, bytes that no field reads are
    /// padding, and anything else is a payload.
    pub fn role(&self, leaf: &Leaf) -> Role {
        let said = self.roles.get(&plain_path(&leaf.path));
        match (said, leaf.what.as_str()) {
            (Some(role), _) => *role,
            (None, "constant") => Role::Magic,
            (None, "gap") => Role::Padding,
            (None, _) => Role::Payload,
        }
    }

    /// One label for each byte of a file, from what paid its bytes under the
    /// truth: labels that follow one another from the first byte to the
    /// last.
    pub fn labels(&self, len: usize, leaves: &[Leaf]) -> Vec<Label> {
        let label = |part: Part| match part.leaf.map(|leaf| &leaves[leaf]) {
            Some(leaf) => Label {
                start: part.start,
                end: part.end,
                field: leaf.path.clone(),
                kind: Kind::of(&leaf.what),
                role: self.role(leaf),
            },
            None => Label {
                start: part.start,
                end: part.end,
                field: String::new(),
                kind: Kind::Bytes,
                role: Role::Padding,
            },
        };
        parts(len, leaves).into_iter().map(label).collect()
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
