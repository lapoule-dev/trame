//! Switched: a body chosen by an earlier field, by whole numbers or by the
//! names of an enumeration, with a body for every other value or without.

use trame_core::model::{Enum, Switch, What};
use trame_core::write::Put;

use super::{Ask, plain};
use crate::battery::piece::{Bound, Draw, Held, Piece, Place, Related, Role, Says, held};
use crate::battery::say::{expr, named, num, number, times, ty, user};
use crate::battery::ways::Way;

/// The records of a format: a field that chooses, and the body it chooses.
struct Records {
    /// The value that chooses each body, and its name when values have
    /// names.
    keys: Vec<(i128, Option<String>)>,
    bodies: Vec<Held>,
    /// How often each body comes. The last is the one that few files have.
    weights: Vec<u32>,
}

impl Records {
    fn record(&self, draw: &mut Draw<'_>, which: usize) -> Result<Put, String> {
        let (key, name) = &self.keys[which];
        let kind = match name {
            Some(name) => Put::Str(name.clone()),
            None => Put::Int(*key),
        };
        let body = (self.bodies[which].values)(draw)?;
        Ok(Put::Map(vec![("kind".into(), kind), ("body".into(), body)]))
    }

    /// So many records, one of which is of the rare body in a file that has
    /// what is rare.
    fn list(&self, draw: &mut Draw<'_>, count: usize) -> Result<Put, String> {
        let common = &self.weights[..self.weights.len() - 1];
        let rare_at = draw
            .rare
            .then(|| draw.rng.count(0, count.saturating_sub(1)));
        let one = |index: usize| match rare_at == Some(index) {
            true => self.record(draw, common.len()),
            false => {
                let which = draw.rng.weighted(common);
                self.record(draw, which)
            }
        };
        let all: Result<Vec<Put>, String> = (0..count.max(1)).map(one).collect();
        Ok(Put::List(all?.into()))
    }
}

/// At level 1, a fixed number of records, each a byte and the body that it
/// chooses among structures of numbers. At level 2 the values have names,
/// some bodies are chosen by any other value, and a number says how many
/// records there are.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let count = rng.count(4, 6);
    let named_keys = ask.level == 2;
    let mut keys: Vec<i128> = Vec::new();
    while keys.len() < count {
        let key = i128::from(rng.below(256));
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    let mut piece = Piece::default();
    let mut bodies = Vec::new();
    for _ in 0..count {
        let body = held(&names.next("case"), vec![plain::few(rng, names, 1, 5)])?;
        piece = piece.with(&body);
        bodies.push(body);
    }
    let kinds = names.next("kinds");
    let name_of = |key: &i128| format!("k{key}");
    // With names, the last two of the common bodies are one structure, taken
    // for every value that has no case.
    let cased = if named_keys { count - 3 } else { count };
    if named_keys {
        let other = bodies[cased].clone();
        bodies[cased + 1] = other;
        piece.enums.push(Enum {
            id: kinds.clone(),
            values: keys.iter().map(|key| (*key, name_of(key))).collect(),
        });
    }
    let case = |index: usize| {
        let key = match named_keys {
            true => expr(&format!("{kinds}::{}", name_of(&keys[index]))),
            false => expr(&keys[index].to_string()),
        };
        let path = vec![bodies[index].id.clone()];
        let args = Vec::new();
        (Some(key), What::User { path, args })
    };
    // The rare body has a case of its own, at the end: with names it comes
    // after the bodies that have none, and without it is the last of those
    // that all have one. No case is written twice.
    let rare = (cased < count).then_some(count - 1);
    let mut cases: Vec<_> = (0..cased).chain(rare).map(case).collect();
    if named_keys {
        let path = vec![bodies[cased].id.clone()];
        let args = Vec::new();
        cases.push((None, What::User { path, args }));
    }
    let mut kind = num("kind", "u1");
    if named_keys {
        kind.enum_name = Some(vec![kinds.clone()]);
    }
    let body = What::Switch(Switch {
        on: expr("kind"),
        cases,
    });
    let record = names.next("record");
    piece
        .types
        .push(ty(&record, vec![kind, named("body", body)]));
    piece.depth += 1;
    let list = names.next("records");
    let fixed = rng.count(8, 24);
    let way = Way::itself(rng);
    let counter = names.next("count");
    piece.seq = match named_keys {
        false => vec![times(user(&list, &record), &fixed.to_string())],
        true => vec![
            number(&counter, way.prim),
            times(user(&list, &record), &way.expr(&counter)),
        ],
    };
    let within = |field: &str| Place::of(&record, field);
    piece.roles.push((within("kind"), Role::Tag));
    piece.relations.push(Related {
        says: Says::Choice,
        field: within("kind"),
        of: within("body"),
    });
    if named_keys {
        piece = piece
            .role(&counter, Role::Count)
            .says(&counter, Says::Count, &list);
    }
    let rare = keys[count - 1];
    let records = Records {
        keys: keys
            .iter()
            .map(|key| (*key, named_keys.then(|| name_of(key))))
            .collect(),
        bodies,
        weights: (0..count).map(|_| rng.count(1, 6) as u32).collect(),
    };
    piece.fields = std::sync::Arc::new(move |draw| {
        let count = match named_keys {
            true => draw.some(1, 60),
            false => fixed,
        };
        Ok(vec![(list.clone(), records.list(draw, count)?)])
    });
    let piece = piece.rare(&format!("a record whose kind is {rare}"));
    Ok(piece.note(match named_keys {
        false => "records of a byte and the body that it chooses, a fixed number of them",
        true => {
            "records of a named value and the body that it chooses, one body for all \
                 other values, after their count"
        }
    }))
}
