//! Where a stream stands, asked from a place that an instance went to in it.
//!
//! ```text
//! seq: [{id: m, type: part, size: 4}]
//! instances: {i: {io: m._io, pos: 1, size: m._io.pos}}
//! ```
//!
//! Once `m` is read its stream stays where the sequence of `m` left it, for
//! whoever asks. But Kaitai goes to the place of `i` before it works out how
//! many bytes that has: `m._io.pos` is 1 there. A plan knows what `m` gives
//! back, which is where its stream ended. So it is refused by name from
//! there, where the stream that is asked about is, or may be, the one that
//! the instance is read in. It is for the position of an instance and for its
//! condition: Kaitai works them out before.
//!
//! An instance that is computed is worked out once, the first time that
//! something asks for it. Where that may be from such a place, what it asks
//! of the stream is refused for all.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};

use crate::expr::Expr;
use crate::model::InstanceBody;

use super::Lowerer;
use super::casts::{Cast, seen};
use super::forgets::written;
use super::scope::Scope;
use super::sides::computed;
use super::strings::ALIASES;
use super::unplaced::{Said, said};

/// A stream: the bytes of a field, by its type and its place there, and which
/// of its elements has them. That of a first type is no field's.
type Stream = (usize, Option<usize>, Element);

/// An element of an array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Element {
    /// The array itself, or what is no array.
    None,
    At(i128),
    Any,
}

/// The streams that something may be in. Nothing when that is not known.
type Streams = Option<BTreeSet<Stream>>;

/// What is known of the streams, once for a description.
#[derive(Default)]
pub(super) struct Inside {
    /// Those that a structure of each type may be read in.
    of: RefCell<HashMap<usize, Streams>>,
    /// Those where an instance may first be asked for that asks where a
    /// stream stands, from a place in them.
    busy: OnceCell<Streams>,
}

/// A structure: its type, when it is of one, and the stream it is read in.
#[derive(Clone, Copy)]
struct Found {
    ty: Option<usize>,
    stream: Read,
}

impl Found {
    fn element(self, one: Element) -> Found {
        Found {
            stream: self.stream.of_one(one),
            ..self
        }
    }
}

#[derive(Clone, Copy)]
enum Read {
    /// In the stream of a structure of this type.
    With(usize),
    /// In the bytes of this field.
    Apart(usize, usize, Element),
}

impl Read {
    /// The same of an element, where this is an array whose elements have
    /// bytes of their own.
    fn of_one(self, one: Element) -> Read {
        match self {
            Read::Apart(ty, place, Element::None) => Read::Apart(ty, place, one),
            read => read,
        }
    }
}

/// Whether something in some of these may be in the same stream as something
/// in some of those.
fn may_be_same(these: &Streams, those: &Streams) -> bool {
    let (Some(these), Some(those)) = (these, those) else {
        return true;
    };
    let same = |&(ty, place, one): &Stream, &(other, there, two): &Stream| {
        let apart = matches!((one, two), (Element::At(one), Element::At(two)) if one != two);
        (ty, place) == (other, there) && !apart
    };
    these
        .iter()
        .any(|one| those.iter().any(|two| same(one, two)))
}

impl Lowerer<'_> {
    /// Whether a stream is asked where it stands from a place that an instance
    /// went to in it, or may be: `io` is how it is written.
    pub(super) fn is_asked_inside(&mut self, scope: &Scope, io: &Expr) -> bool {
        self.who_asks();
        let place = scope
            .reading
            .filter(|_| !scope.ahead && !self.is_handed_for_later(scope));
        let asked = match self.stream_of(scope.ty, io, ALIASES) {
            // Its own stream, or that of what is around it: what tells where
            // these stand knows which is moved.
            Some(Read::With(_))
                if place.is_none_or(|at| self.stream_named_by(scope.ty, at).is_none()) =>
            {
                return false;
            }
            Some(stream) => self.streams(stream),
            None => None,
        };
        asked.is_some() && may_be_same(&asked, self.busy_streams())
            || place.is_some_and(|place| may_be_same(&asked, &self.gone_to(scope.ty, place)))
    }

    /// The structure that an expression of a type names, through some
    /// computed instances at most.
    fn found_in(&self, ty: usize, named: &Expr, left: usize) -> Option<Found> {
        let with = |ty| Found {
            ty: Some(ty),
            stream: Read::With(ty),
        };
        let (of, name) = match named {
            Expr::Name(name) if name == "_root" => return Some(with(self.top(ty))),
            Expr::Name(name) if name == "_parent" => return self.above[ty].map(with),
            Expr::Name(name) => (with(ty), name),
            Expr::Member(of, name) => (self.found_in(ty, of, left)?, name),
            Expr::Index(of, index) => {
                let one = match &**index {
                    Expr::Int(index) => Element::At(*index),
                    _ => Element::Any,
                };
                return self.found_in(ty, of, left).map(|of| of.element(one));
            }
            Expr::Cast(of, written) => {
                let Cast::Type(cast) = self.cast(ty, written) else {
                    return None;
                };
                let of = self.found_in(ty, of, left)?;
                return Some(Found {
                    ty: Some(cast),
                    ..of
                });
            }
            _ => return None,
        };
        if let Some(cast) = seen(name) {
            return Some(Found {
                ty: Some(cast),
                ..of
            });
        }
        match name.as_str() {
            "first" => return Some(of.element(Element::At(0))),
            "last" => return Some(of.element(Element::Any)),
            _ => {}
        }
        let holder = of.ty?;
        if let Some((value, _)) = computed(self.nodes[holder].ty, name) {
            return self.found_in(holder, value, left.checked_sub(1)?);
        }
        let mut seq = self.nodes[holder].ty.seq.iter();
        let place = seq.position(|attr| attr.id.as_ref() == Some(name));
        let place = place.or_else(|| self.instance_at(holder, name))?;
        let stream = match self.attr_at(holder, place).extent {
            Some(_) => Read::Apart(holder, place, Element::None),
            None => match self.stream_named_by(holder, place) {
                Some(io) => self.stream_of(holder, io, left)?,
                None => of.stream,
            },
        };
        Some(Found {
            ty: self.read_by(holder, place),
            stream,
        })
    }

    /// The stream that a key `io` of a type names.
    fn stream_of(&self, ty: usize, io: &Expr, left: usize) -> Option<Read> {
        match io {
            Expr::Name(name) if name == "_io" => Some(Read::With(ty)),
            Expr::Member(of, name) if name == "_io" => {
                Some(self.found_in(ty, of, left.checked_sub(1)?)?.stream)
            }
            _ => None,
        }
    }

    fn streams(&self, stream: Read) -> Streams {
        match stream {
            Read::With(ty) => self.streams_with(ty),
            Read::Apart(ty, place, one) => Some(BTreeSet::from([(ty, Some(place), one)])),
        }
    }

    /// The stream that a field of a type is read in, when it has no bytes of
    /// its own: one of these, where a condition says which.
    fn may_be_in(&self, ty: usize, place: usize) -> Option<Vec<Read>> {
        let Some(io) = self.stream_named_by(ty, place) else {
            return Some(vec![Read::With(ty)]);
        };
        let (mut left, mut found) = (vec![io], Vec::new());
        while let Some(io) = left.pop() {
            match io {
                Expr::Ternary(_, one, other) => left.extend([&**one, &**other]),
                io => found.push(self.stream_of(ty, io, ALIASES)?),
            }
        }
        Some(found)
    }

    /// The streams that an instance may go to a place of.
    fn gone_to(&self, ty: usize, place: usize) -> Streams {
        let mut found = BTreeSet::new();
        for stream in self.may_be_in(ty, place)? {
            found.extend(self.streams(stream)?);
        }
        Some(found)
    }

    /// The streams that a structure of a type may be read in.
    fn streams_with(&self, ty: usize) -> Streams {
        if let Some(known) = self.gone_to.of.borrow().get(&ty) {
            return known.clone();
        }
        let found = self.streams_around(ty);
        let mut known = self.gone_to.of.borrow_mut();
        known.insert(ty, found.clone());
        found
    }

    fn streams_around(&self, ty: usize) -> Streams {
        let asks = self.known_asks()?;
        let (mut left, mut seen) = (vec![ty], BTreeSet::from([ty]));
        let mut found = BTreeSet::new();
        while let Some(ty) = left.pop() {
            if self.nodes[ty].parent.is_none() {
                found.insert((ty, None, Element::None));
            }
            for (reader, place) in asks.readers(ty) {
                let streams = match self.attr_at(reader, place).extent {
                    Some(_) => vec![Read::Apart(reader, place, Element::Any)],
                    None => self.may_be_in(reader, place)?,
                };
                for stream in streams {
                    match stream {
                        Read::Apart(ty, place, one) => _ = found.insert((ty, Some(place), one)),
                        Read::With(ty) if seen.insert(ty) => left.push(ty),
                        Read::With(_) => {}
                    }
                }
            }
        }
        Some(found)
    }

    fn busy_streams(&self) -> &Streams {
        self.gone_to.busy.get_or_init(|| {
            let asks = self.known_asks()?;
            let mut busy = BTreeSet::new();
            for (ty, node) in self.nodes.iter().enumerate() {
                for (index, one) in node.ty.instances.iter().enumerate() {
                    let InstanceBody::Read { attr, .. } = &one.body else {
                        continue;
                    };
                    let place = node.ty.seq.len() + index;
                    let after = said(attr).into_iter();
                    let after = after.filter(|(when, _)| *when != Said::Cond);
                    let below = asks.below(ty, false, |at| at == place);
                    let below = below.iter().flat_map(|ty| written(self.nodes[*ty].ty));
                    let mut said = after.map(|(_, expr)| expr).chain(below);
                    if said.any(|expr| self.may_wander(expr)) {
                        busy.extend(self.gone_to(ty, place)?);
                    }
                }
            }
            Some(busy)
        })
    }
}
