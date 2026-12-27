//! Tagged: records of a tag, a length and a body, to the end of the stream
//! or to a tag that ends them.

use trame_core::model::{Switch, What};
use trame_core::write::Put;

use super::{Ask, plain, sized};
use crate::battery::piece::{Bound, Draw, Held, Piece, Place, Related, Role, Says, held};
use crate::battery::rng::Rng;
use crate::battery::say::{all, expr, named, num, number, sized as in_bytes, ty, until, user};
use crate::battery::values::payload;
use crate::battery::ways::Way;

/// How the tags of a format are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tags {
    /// One byte.
    Byte,
    /// Two bytes, the high one first.
    Word,
    /// Four capital letters.
    Letters,
}

/// A tag, as a number or as its letters.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Tag(u32);

impl Tag {
    fn letters(&self) -> String {
        let letter = |at: u32| char::from(b'A' + (self.0 >> (5 * at) & 31) as u8 % 26);
        (0..4).map(letter).collect()
    }

    /// The tag as an expression, and as a value.
    fn written(&self, tags: Tags) -> (String, Put) {
        match tags {
            Tags::Letters => (format!("\"{}\"", self.letters()), Put::Str(self.letters())),
            _ => (self.0.to_string(), Put::Int(i128::from(self.0))),
        }
    }
}

/// So many tags that differ, however they are written.
fn tags(rng: &mut Rng, how: Tags, count: usize) -> Vec<Tag> {
    let mut all: Vec<Tag> = Vec::new();
    while all.len() < count {
        let tag = Tag(match how {
            Tags::Byte => rng.below(256) as u32,
            Tags::Word => rng.below(1 << 16) as u32,
            Tags::Letters => rng.below(1 << 20) as u32,
        });
        let same = |one: &Tag| one.written(how).0 == tag.written(how).0;
        if !all.iter().any(same) {
            all.push(tag);
        }
    }
    all
}

/// The records of a format, and what draws one.
struct Records {
    how: Tags,
    /// The tags that any file has, the one that few have, and the one that
    /// ends the records when one does.
    common: Vec<Tag>,
    weights: Vec<u32>,
    rare: Tag,
    end: Option<Tag>,
    way: Way,
    /// The structure that the body of a tag is, for those that have one.
    bodies: Vec<Option<Held>>,
    most: usize,
}

impl Records {
    fn record(&self, draw: &mut Draw<'_>, tag: &Tag, body: Option<&Held>) -> Result<Put, String> {
        let body = match body {
            Some(held) => (held.values)(draw)?,
            None => {
                let size = self.way.some(draw, self.most);
                Put::Bytes(payload(draw.rng, size))
            }
        };
        Ok(Put::Map(vec![
            ("tag".into(), tag.written(self.how).1),
            ("body".into(), body),
        ]))
    }

    fn list(&self, draw: &mut Draw<'_>) -> Result<Put, String> {
        let count = draw.some(1, 30);
        let mut all = Vec::new();
        let rare_at = draw.rare.then(|| draw.rng.count(0, count - 1));
        for index in 0..count {
            if rare_at == Some(index) {
                all.push(self.record(draw, &self.rare, None)?);
            }
            let which = draw.rng.weighted(&self.weights);
            all.push(self.record(draw, &self.common[which], self.bodies[which].as_ref())?);
        }
        if let Some(end) = &self.end {
            // The shortest body that its length can say.
            let body = payload(draw.rng, self.way.least());
            all.push(Put::Map(vec![
                ("tag".into(), end.written(self.how).1),
                ("body".into(), Put::Bytes(body)),
            ]));
        }
        Ok(Put::List(all.into()))
    }
}

/// At level 1 the body of a record is bytes. At level 2 the bodies of some
/// tags are structures, chosen by the tag. The records go to the end of the
/// stream when nothing follows, or half of the time, and else to a tag.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let how = *rng.pick(&[Tags::Byte, Tags::Word, Tags::Letters]);
    let count = rng.count(3, 6);
    let mut drawn = tags(rng, how, count + 2);
    let (end, rare) = (drawn.pop(), drawn.pop());
    let to_end = ask.last && rng.one_in(2);
    let way = match ask.level {
        1 => Way::any(rng),
        _ => Way::every(rng),
    };
    // What a body can be, for a way that cannot say every size.
    let most = 400;
    let mut bodies: Vec<Option<Held>> = vec![None; count];
    let mut piece = Piece::default();
    if ask.level == 2 {
        for body in bodies.iter_mut().take(rng.count(2, 3)) {
            let pieces = vec![plain::few(rng, names, 1, 4), sized::filler(names, 120)];
            let one = held(&names.next("body"), pieces)?;
            piece = piece.with(&one);
            *body = Some(one);
        }
    }
    let record = names.next("record");
    let tag = match how {
        Tags::Byte => num("tag", "u1"),
        Tags::Word => num("tag", "u2be"),
        Tags::Letters => in_bytes(
            named(
                "tag",
                What::Str {
                    encoding: Some("ASCII".into()),
                    zero_ended: false,
                },
            ),
            "4",
        ),
    };
    let cases = drawn.iter().zip(&bodies).filter_map(|(tag, body)| {
        let path = vec![body.as_ref()?.id.clone()];
        let args = Vec::new();
        Some((Some(expr(&tag.written(how).0)), What::User { path, args }))
    });
    let cases: Vec<_> = cases.collect();
    let body = match cases.is_empty() {
        true => What::Bytes,
        false => What::Switch(Switch {
            on: expr("tag"),
            cases,
        }),
    };
    let seq = vec![
        tag,
        number("len", way.prim),
        in_bytes(named("body", body), &way.expr("len")),
    ];
    piece.types.push(ty(&record, seq));
    piece.depth += 1;
    let list = names.next("records");
    let field = user(&list, &record);
    piece.seq = vec![match (to_end, &end) {
        (true, _) => all(field),
        (false, Some(end)) => until(field, &format!("_.tag == {}", end.written(how).0)),
        (false, None) => return Err(Bound::NotDrawn("no tag to end with".into())),
    }];
    piece.to_end = to_end;
    let within = |field: &str| Place::of(&record, field);
    piece.roles.push((within("tag"), Role::Tag));
    piece.roles.push((within("len"), Role::Length));
    let mut says = |says, field: Place, of: Place| {
        piece.relations.push(Related { says, field, of });
    };
    says(Says::Size, within("len"), within("body"));
    if ask.level == 2 {
        says(Says::Choice, within("tag"), within("body"));
    }
    if !to_end {
        says(Says::End, within("tag"), Place::here(&list));
    }
    let words = rare.as_ref().map(|rare| rare.written(how).0);
    let records = Records {
        how,
        weights: (0..count).map(|_| rng.count(1, 8) as u32).collect(),
        common: drawn,
        rare: rare.ok_or_else(|| Bound::NotDrawn("no rare tag".into()))?,
        end: end.filter(|_| !to_end),
        way,
        bodies,
        most,
    };
    piece.fields = std::sync::Arc::new(move |draw| Ok(vec![(list.clone(), records.list(draw)?)]));
    let piece = piece.rare(&format!(
        "a record of the tag {}",
        words.unwrap_or_default()
    ));
    Ok(piece.note(match (ask.level, to_end) {
        (1, true) => "records of a tag, a length and bytes, to the end",
        (1, false) => "records of a tag, a length and bytes, to a tag",
        (_, true) => "records of a tag, a length and a body chosen by the tag, to the end",
        (_, false) => "records of a tag, a length and a body chosen by the tag, to a tag",
    }))
}
