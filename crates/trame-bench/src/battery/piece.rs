//! What a format is made of: pieces, each some fields of a structure with
//! the way to draw their values.
//!
//! A [`Piece`] is drawn once, when the format is: its fields, the types they
//! are of, and a function that draws the values of these fields for one
//! file. Both come from the same hands, so the values fit the description
//! by construction. Pieces are put one after the other in a structure
//! ([`joined`]), and a structure of pieces is a type that another piece may
//! hold ([`held`]).
//!
//! A piece gives values only for what a file is free to hold. Sizes, counts,
//! positions, constants and checksums are left out: the writer works them
//! out.

use std::sync::Arc;

use serde::Serialize;
use trame_core::model::{Attr, Enum, Instance, Library, Type};
use trame_core::write::Put;

use super::rng::Rng;

/// How deep the types of a format hold one another at most.
pub const MAX_DEPTH: usize = 6;

/// What a byte is for, as the generator knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Magic,
    Length,
    Count,
    Offset,
    Checksum,
    Tag,
    Flag,
    Payload,
    Padding,
}

impl Role {
    pub const ALL: [Role; 9] = [
        Role::Magic,
        Role::Length,
        Role::Count,
        Role::Offset,
        Role::Checksum,
        Role::Tag,
        Role::Flag,
        Role::Payload,
        Role::Padding,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Role::Magic => "magic",
            Role::Length => "length",
            Role::Count => "count",
            Role::Offset => "offset",
            Role::Checksum => "checksum",
            Role::Tag => "tag",
            Role::Flag => "flag",
            Role::Payload => "payload",
            Role::Padding => "padding",
        }
    }
}

/// What a field says of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Says {
    /// How many bytes it takes.
    Size,
    /// How many elements it has.
    Count,
    /// Where it stands.
    Position,
    /// The checksum of its bytes.
    Checksum,
    /// Which of several it is.
    Choice,
    /// Whether it is there.
    Presence,
    /// Where it ends: it is the last, or what ends it.
    End,
    /// The order of its bytes.
    Order,
    /// What decodes it.
    Key,
}

impl Says {
    pub fn name(self) -> &'static str {
        match self {
            Says::Size => "size",
            Says::Count => "count",
            Says::Position => "position",
            Says::Checksum => "checksum",
            Says::Choice => "choice",
            Says::Presence => "presence",
            Says::End => "end",
            Says::Order => "order",
            Says::Key => "key",
        }
    }
}

/// A field, by the type that holds it and its name. A type with no name is
/// the one that the piece is put in, and a name after `=` is that of a
/// composite, which stands by itself in the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub holder: String,
    pub field: String,
}

impl Place {
    /// A field of the structure that the piece is put in.
    pub fn here(field: &str) -> Place {
        Place::of("", field)
    }

    pub fn of(holder: &str, field: &str) -> Place {
        Place {
            holder: holder.into(),
            field: field.into(),
        }
    }

    /// A field of a composite.
    pub fn of_composite(composite: &str, field: &str) -> Place {
        Place::of(&format!("={composite}"), field)
    }
}

/// One field says something of another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Related {
    pub says: Says,
    pub field: Place,
    pub of: Place,
}

/// What the values of one file are drawn with.
pub struct Draw<'a> {
    pub rng: &'a mut Rng,
    /// Whether this file has what is rare in its format.
    pub rare: bool,
    /// How large this file is among those of its format, from 0 to 7:
    /// counts and lengths go by it.
    pub scale: u32,
}

impl Draw<'_> {
    /// A count or a length for this file, from `least` to a most that grows
    /// with the scale of the file up to `most`.
    pub fn some(&mut self, least: usize, most: usize) -> usize {
        let room = most.saturating_sub(least);
        let most = least + room * (self.scale as usize + 1) / 8;
        self.rng.count(least, most)
    }
}

/// The values of some fields for one file, by their names, or why none can
/// be drawn.
pub type Fields = Arc<dyn Fn(&mut Draw<'_>) -> Result<Vec<(String, Put)>, String> + Send + Sync>;

/// The values of a structure for one file.
pub type Values = Arc<dyn Fn(&mut Draw<'_>) -> Result<Put, String> + Send + Sync>;

/// Some fields of a structure, with all that they need and what draws their
/// values.
#[derive(Clone)]
pub struct Piece {
    /// The fields, in the order they are read.
    pub seq: Vec<Attr>,
    pub instances: Vec<Instance>,
    /// The types that its fields are of. All the types of a format stand
    /// side by side in its first type.
    pub types: Vec<Type>,
    pub enums: Vec<Enum>,
    /// The composites that its fields use: each is a description of its own
    /// in the library, which a field names by its hash.
    pub composites: Vec<Type>,
    pub fields: Fields,
    pub roles: Vec<(Place, Role)>,
    pub relations: Vec<Related>,
    /// What about one file in a hundred has, in words.
    pub rare: Vec<String>,
    /// The fields whose bytes code encodes, as the writer does not yet: the
    /// writer is given them as plain bytes.
    pub coded: Vec<Place>,
    /// The fields that the truth has and that the writer is not given: they
    /// read again bytes that other fields say.
    pub unwritten: Vec<Place>,
    /// Whether it reads to the end of its stream: nothing can follow it.
    pub to_end: bool,
    /// What it is made of, in words.
    pub notes: Vec<String>,
    /// How deep its types hold one another.
    pub depth: usize,
}

impl Default for Piece {
    fn default() -> Piece {
        Piece {
            seq: Vec::new(),
            instances: Vec::new(),
            types: Vec::new(),
            enums: Vec::new(),
            composites: Vec::new(),
            fields: Arc::new(|_| Ok(Vec::new())),
            roles: Vec::new(),
            relations: Vec::new(),
            rare: Vec::new(),
            coded: Vec::new(),
            unwritten: Vec::new(),
            to_end: false,
            notes: Vec::new(),
            depth: 0,
        }
    }
}

impl Piece {
    /// These fields, and what draws their values.
    pub fn of(
        seq: Vec<Attr>,
        fields: impl Fn(&mut Draw<'_>) -> Result<Vec<(String, Put)>, String> + Send + Sync + 'static,
    ) -> Piece {
        Piece {
            seq,
            fields: Arc::new(fields),
            ..Piece::default()
        }
    }

    /// Says what a field of the structure it is put in is for.
    pub fn role(mut self, field: &str, role: Role) -> Piece {
        self.roles.push((Place::here(field), role));
        self
    }

    /// Says that a field of the structure it is put in says something of
    /// another.
    pub fn says(mut self, field: &str, says: Says, of: &str) -> Piece {
        self.relations.push(Related {
            says,
            field: Place::here(field),
            of: Place::here(of),
        });
        self
    }

    pub fn note(mut self, words: &str) -> Piece {
        self.notes.push(words.into());
        self
    }

    pub fn rare(mut self, words: &str) -> Piece {
        self.rare.push(words.into());
        self
    }

    /// Says that the structure it is put in is the type of this name: what
    /// was said of a field of that structure is said of a field of the type.
    pub fn put_in(&mut self, holder: &str) {
        let here = |place: &mut Place| {
            if place.holder.is_empty() {
                place.holder = holder.into();
            }
        };
        self.roles.iter_mut().for_each(|(place, _)| here(place));
        self.coded.iter_mut().for_each(here);
        self.unwritten.iter_mut().for_each(here);
        for related in &mut self.relations {
            here(&mut related.field);
            here(&mut related.of);
        }
    }

    /// Takes what a structure that one of its fields is of needs: its types
    /// and what is known of them.
    pub fn with(mut self, held: &Held) -> Piece {
        let other = held.bag.clone();
        self.types.extend(other.types);
        self.enums.extend(other.enums);
        self.composites.extend(other.composites);
        self.roles.extend(other.roles);
        self.relations.extend(other.relations);
        self.rare.extend(other.rare);
        self.coded.extend(other.coded);
        self.unwritten.extend(other.unwritten);
        self.notes.extend(other.notes);
        self.depth = self.depth.max(other.depth);
        self
    }
}

/// Pieces one after the other, as one. Only the last may read to the end.
pub fn joined(pieces: Vec<Piece>) -> Result<Piece, Bound> {
    let mut all = Piece::default();
    let mut each = Vec::new();
    let count = pieces.len();
    for (index, piece) in pieces.into_iter().enumerate() {
        if piece.to_end && index + 1 < count {
            return Err(Bound::AfterTheEnd);
        }
        all.seq.extend(piece.seq);
        all.instances.extend(piece.instances);
        all.types.extend(piece.types);
        all.enums.extend(piece.enums);
        all.composites.extend(piece.composites);
        all.roles.extend(piece.roles);
        all.relations.extend(piece.relations);
        all.rare.extend(piece.rare);
        all.coded.extend(piece.coded);
        all.unwritten.extend(piece.unwritten);
        all.notes.extend(piece.notes);
        all.to_end |= piece.to_end;
        all.depth = all.depth.max(piece.depth);
        each.push(piece.fields);
    }
    all.fields = Arc::new(move |draw| {
        let mut values = Vec::new();
        for one in &each {
            values.extend(one(draw)?);
        }
        Ok(values)
    });
    Ok(all)
}

/// A structure of pieces as a type of its own, for a field of another piece
/// to be of.
#[derive(Clone)]
pub struct Held {
    /// The name of the type.
    pub id: String,
    /// The values of one structure of it.
    pub values: Values,
    /// Whether it reads to the end of its stream.
    pub to_end: bool,
    bag: Piece,
}

/// Closes pieces in a type of this name. It is an error past
/// [`MAX_DEPTH`] types in one another.
pub fn held(id: &str, pieces: Vec<Piece>) -> Result<Held, Bound> {
    let mut bag = joined(pieces)?;
    bag.depth += 1;
    if bag.depth > MAX_DEPTH {
        return Err(Bound::TooDeep(bag.depth));
    }
    let ty = Type {
        id: id.into(),
        seq: std::mem::take(&mut bag.seq),
        instances: std::mem::take(&mut bag.instances),
        ..Type::default()
    };
    bag.types.push(ty);
    bag.put_in(id);
    let fields = bag.fields.clone();
    let to_end = std::mem::take(&mut bag.to_end);
    Ok(Held {
        id: id.into(),
        values: Arc::new(move |draw| Ok(Put::Map(fields(draw)?))),
        to_end,
        bag,
    })
}

impl Held {
    /// The structure as a description of its own: its truth, and what the
    /// writer is given of it, for who makes its bytes apart.
    pub fn alone(&self) -> Result<(Library, Library), Bound> {
        let mut types = self.bag.types.clone();
        let own = types
            .pop()
            .ok_or_else(|| Bound::NotDrawn("no type".into()))?;
        let first = Type {
            types,
            enums: self.bag.enums.clone(),
            ..own
        };
        // What was said of its type is said of the first type here.
        let first_of = |place: &Place| match place.holder == self.id {
            true => Place::here(&place.field),
            false => place.clone(),
        };
        let coded: Vec<Place> = self.bag.coded.iter().map(first_of).collect();
        let unwritten: Vec<Place> = self.bag.unwritten.iter().map(first_of).collect();
        super::format::described(first, &self.bag.composites, &coded, &unwritten)
    }

    /// The type itself, to be given what a sequence of fields does not say:
    /// an order of bytes, parameters.
    pub fn ty_mut(&mut self) -> &mut Type {
        self.bag.types.last_mut().expect("its own type is the last")
    }
}

/// A bound of the battery that was reached. Each is an error: nothing
/// panics and nothing goes on for ever.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    /// Types hold one another deeper than [`MAX_DEPTH`].
    TooDeep(usize),
    /// A piece stands after one that reads to the end.
    AfterTheEnd,
    /// A level that is not 1, 2 or 3.
    NoSuchLevel(u8),
    /// A family, a level and a seed that give no format: the construct
    /// cannot be drawn so.
    NotDrawn(String),
    /// The description is refused: it gives no parser.
    Refused(String),
}

impl std::fmt::Display for Bound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Bound::TooDeep(depth) => {
                write!(f, "types {depth} deep, and {MAX_DEPTH} is the most")
            }
            Bound::AfterTheEnd => f.write_str("a piece after one that reads to the end"),
            Bound::NoSuchLevel(level) => write!(f, "level {level}: it is 1, 2 or 3"),
            Bound::NotDrawn(why) => write!(f, "not drawn: {why}"),
            Bound::Refused(why) => write!(f, "refused: {why}"),
        }
    }
}

impl std::error::Error for Bound {}

/// Names that no other field or type of a format has.
#[derive(Clone, Debug, Default)]
pub struct Names(usize);

impl Names {
    /// A name that starts with these letters.
    pub fn next(&mut self, stem: &str) -> String {
        self.0 += 1;
        format!("{stem}{}", self.0)
    }
}
