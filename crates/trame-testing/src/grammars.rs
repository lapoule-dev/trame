//! Descriptions of texts drawn at random, and values to write with them.
//!
//! What is drawn is made of a few bytes and of a few classes of them, so
//! that an alternative is often the start of another, and that what follows
//! a piece often goes on with it: most of what makes a text hard to write is
//! there. Nothing in it is a syntax that anyone uses.

use trame_core::model::{Attr, Constant, Library, Meaning, Param, Repeat, Text, Type, What};
use trame_core::plan::ByteSet;
use trame_core::write::Put;

use crate::drawn::Choices;
use crate::model::{expr, named, number, sized, ty, user};

const BYTES: &[&str] = &[
    "a", "ab", "b", "(", ")", ";", "=", "'", "-", "- ", "\n", " ", "1", "0x", "no", "", "\\", "''",
];

fn lit(bytes: &str) -> What {
    What::Magic(bytes.as_bytes().to_vec())
}

fn set(c: &mut Choices) -> ByteSet {
    let digit = ByteSet::span(b'0', b'9');
    c.pick(&[
        ByteSet::of(b" "),
        digit,
        ByteSet::span(b'a', b'c'),
        ByteSet::of(b"';)\\\n").inverted(),
        ByteSet::of(b" \n"),
        digit.and_span(b'a', b'z'),
        ByteSet::of(b"'\\").inverted(),
        ByteSet::of(b" \n;:").inverted(),
        ByteSet::of(b"+-"),
        ByteSet::EMPTY.inverted(),
    ])
}

fn run(set: ByteSet, min: u64, max: Option<u64>) -> What {
    What::Text(Text::Run { set, min, max })
}

fn choice(all: Vec<Attr>) -> What {
    What::Text(Text::Choice(all))
}

fn many(min: u64, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Many { min }),
        ..attr
    }
}

fn means(what: What, meaning: Meaning) -> Attr {
    Attr {
        means: Some(meaning),
        ..Attr::new(what)
    }
}

/// A type that is handed `n`.
fn taking(of: Type) -> Type {
    let n = Param {
        id: "n".into(),
        ty: None,
        enum_name: None,
    };
    Type {
        params: vec![n],
        ..of
    }
}

/// As many spaces as it is handed.
fn spaces() -> Attr {
    Attr {
        repeat: Some(Repeat::Times(expr("n"))),
        ..Attr::new(lit(" "))
    }
}

/// What a description is made of as it is drawn.
struct Drawing<'c> {
    c: &'c mut Choices,
    types: Vec<Type>,
    /// Its composites, after a place for itself.
    library: Library,
}

/// A description of a text, which may say what cannot be written, or what is
/// read as something else.
pub fn grammar(c: &mut Choices) -> Library {
    let mut drawing = Drawing {
        c,
        types: Vec::new(),
        library: Library::alone(Type::default()),
    };
    let value = drawing.value();
    let value = drawing.ty("value", vec![value]);
    let mut seq = drawing.idle();
    match drawing.c.below(5) {
        // A structure, by its names, or one of two.
        0 => {
            let name = named("some", value);
            let name = match drawing.c.one_in(2) {
                true => many(0, name),
                false => name,
            };
            match drawing.c.one_in(3) {
                true => {
                    let all = STRUCTURES.map(|id| {
                        let fields = drawing.structure(name.clone());
                        Attr::new(drawing.ty(id, fields))
                    });
                    seq.push(Attr::new(choice(all.into())));
                }
                false => seq.extend(drawing.structure(name)),
            }
        }
        _ => seq.push(Attr::new(value)),
    }
    seq.extend(drawing.idle());
    if !drawing.c.one_in(4) {
        let any = run(ByteSet::EMPTY.inverted(), 1, Some(1));
        seq.push(Attr::new(What::Text(Text::Not(Box::new(any)))));
    }
    let mut library = drawing.library;
    library.roots[0] = Type {
        types: drawing.types,
        ..ty("drawn", seq)
    };
    library
}

/// The names of the fields of a structure that is drawn. One of them may be
/// there, and is always the same.
pub const FIELDS: [&str; 3] = ["some", "last", KIND];
pub const KIND: &str = "kind";

/// The two that a text may be one of.
const STRUCTURES: [&str; 2] = ["one", "two"];

/// The field `some` of a description that is drawn, when it has fields.
pub fn some(library: &Library) -> Option<&Attr> {
    let root = &library.roots[0];
    let one = root.types.iter().find(|of| of.id == STRUCTURES[0]);
    let mut all = root
        .seq
        .iter()
        .chain(one.into_iter().flat_map(|of| &of.seq));
    all.find(|attr| attr.id.as_deref() == Some("some"))
}

/// A file that is no text and holds two of them, `some` after its length and
/// `last`: each is a type of its own, or a field that says itself how it is
/// read.
pub fn within(c: &mut Choices, library: &Library) -> Library {
    let mut library = library.clone();
    let text = std::mem::take(&mut library.roots[0]);
    let all = text.seq.clone();
    let field = |c: &mut Choices, id: &str| {
        let what = match (c.one_in(2), all.iter().find(|one| one.id.is_none())) {
            (true, Some(one)) => choice(vec![one.clone(), Attr::new(lit("no"))]),
            _ => user(&text.id),
        };
        named(id, what)
    };
    let seq = vec![
        named("long", number("u1")),
        sized(field(c, "some"), "long"),
        field(c, "last"),
    ];
    let mut types = text.types.clone();
    types.push(ty(&text.id, all.clone()));
    library.roots[0] = Type {
        types,
        ..ty("file", seq)
    };
    library
}

impl Drawing<'_> {
    fn ty(&mut self, id: &str, seq: Vec<Attr>) -> What {
        self.types.push(ty(id, seq));
        user(id)
    }

    /// The fields of a structure, of which one may be always the same.
    fn structure(&mut self, some: Attr) -> Vec<Attr> {
        let mut all = vec![some];
        all.extend(self.idle());
        let word = self.word();
        let id = format!("word_{}", self.types.len());
        let word = self.ty(&id, vec![Attr::new(word)]);
        all.push(named("last", word));
        if self.c.one_in(3) {
            let kind = named(KIND, lit(self.c.pick(BYTES)));
            all.insert(self.c.below(all.len() + 1), kind);
        }
        all
    }

    /// Something that means nothing.
    fn blank(&mut self) -> What {
        let bytes = lit(self.c.pick(BYTES));
        match self.c.below(9) {
            0..=2 => run(ByteSet::of(b" \n"), 0, None),
            3 => bytes,
            4 => {
                let set = set(self.c);
                run(set, self.c.below(3) as u64, self.c.pick(&[None, Some(2)]))
            }
            5 => choice(vec![Attr::new(bytes), Attr::new(lit(""))]),
            6 => What::Text(Text::Not(Box::new(bytes))),
            7 => {
                let set = set(self.c);
                let class = run(set, 1, Some(1));
                let either = choice(vec![Attr::new(bytes), Attr::new(class)]);
                let either = Box::new(either);
                match self.c.one_in(2) {
                    true => What::Text(Text::Ahead(either)),
                    false => What::Text(Text::Not(either)),
                }
            }
            _ => {
                let set = set(self.c);
                choice(vec![Attr::new(bytes), Attr::new(run(set, 1, Some(1)))])
            }
        }
    }

    fn idle(&mut self) -> Vec<Attr> {
        let count = self.c.pick(&[0, 0, 0, 1, 1, 2]);
        (0..count).map(|_| Attr::new(self.blank())).collect()
    }

    /// The value of a text, whose alternatives are in any order.
    fn value(&mut self) -> Attr {
        let mut all = Vec::new();
        for kind in 0..7 {
            if self.c.one_in(5) {
                continue;
            }
            let one = match kind {
                0 => means(lit("no"), Meaning::Is(Constant::Bool(false))),
                1 => self.number(),
                2 | 3 => {
                    let word = self.word();
                    let id = ["word_a", "word_b"][kind - 2];
                    Attr::new(self.ty(id, vec![Attr::new(word)]))
                }
                4 => self.held("list", Meaning::List),
                5 => self.held("map", Meaning::Map),
                _ => means(lit(self.c.pick(BYTES)), Meaning::Is(Constant::Null)),
            };
            let place = self.c.below(all.len() + 1);
            all.insert(place, one);
        }
        if self.c.one_in(3) {
            let below = self.below();
            all.insert(self.c.below(all.len() + 1), below);
        }
        if self.c.one_in(12) {
            // It may be itself, and nothing is taken before.
            all.insert(self.c.below(all.len() + 1), Attr::new(user("value")));
        }
        Attr::new(choice(all))
    }

    fn number(&mut self) -> Attr {
        let digits = ByteSet::span(b'0', b'9');
        let optional = |what| Attr::new(choice(vec![Attr::new(what), Attr::new(lit(""))]));
        let part = vec![Attr::new(lit(".")), Attr::new(run(digits, 1, None))];
        let part = self.ty("part", part);
        let sign = match self.c.one_in(3) {
            true => run(ByteSet::of(b"+-"), 1, Some(1)),
            false => lit("-"),
        };
        let mut seq = vec![optional(sign), Attr::new(run(digits, 1, None))];
        if !self.c.one_in(3) {
            seq.push(optional(part));
        }
        let ten = self.ty("ten", seq);
        let hex = digits.and_span(b'a', b'f');
        let hex = means(run(hex, 1, None), Meaning::Number { base: 16 });
        let hex = self.ty("hex", vec![Attr::new(lit("0x")), hex]);
        let ten = means(ten, Meaning::Number { base: 10 });
        match self.c.below(4) {
            0 => Attr::new(choice(vec![Attr::new(hex), ten])),
            1 => Attr::new(choice(vec![ten, Attr::new(hex)])),
            _ => ten,
        }
    }

    /// A text: with quotes or without, and what stands for some of its
    /// bytes.
    fn word(&mut self) -> What {
        let plain = set(self.c);
        let mut parts = vec![Attr::new(run(plain, 1, None))];
        for _ in 0..self.c.below(3) {
            let (bytes, text) = self.c.pick(&[
                ("\\\\", "\\"),
                ("''", "'"),
                ("\\n", "\n"),
                ("\\s", " "),
                ("a", "bb"),
                (";;", ";"),
            ]);
            let one = means(lit(bytes), Meaning::Is(Constant::Str(text.into())));
            parts.insert(self.c.below(parts.len() + 1), one);
        }
        if self.c.one_in(3) {
            let hex = ByteSet::span(b'0', b'9').and_span(b'a', b'f');
            let hex = means(run(hex, 2, Some(2)), Meaning::Number { base: 16 });
            let id = format!("coded_{}", self.types.len());
            let coded = self.ty(&id, vec![Attr::new(lit("\\x")), hex]);
            parts.push(means(coded, Meaning::Char));
        }
        if self.c.one_in(4) {
            // Some of them in a type of their own.
            let own = parts.split_off(self.c.below(parts.len()));
            let id = format!("parts_{}", self.types.len());
            let own = self.ty(&id, vec![Attr::new(choice(own))]);
            parts.push(Attr::new(own));
        }
        let min = self.c.below(2) as u64;
        let inside = match self.c.one_in(4) {
            true => means(run(plain, min, None), Meaning::Text),
            false => Attr {
                means: Some(Meaning::Text),
                ..many(min, Attr::new(choice(parts)))
            },
        };
        let quote = lit(self.c.pick(&["'", "", "\"", "(", "a"]));
        let id = format!("text_{}", self.types.len());
        let mut seq = vec![Attr::new(quote.clone()), inside, Attr::new(quote)];
        if self.c.one_in(4) {
            let place = self.c.below(seq.len() + 1);
            seq.insert(place, Attr::new(self.blank()));
        }
        self.ty(&id, seq)
    }

    /// A list or a map between two bytes, with something after each of its
    /// elements or between them.
    fn held(&mut self, id: &str, meaning: Meaning) -> Attr {
        let (open, close) = self
            .c
            .pick(&[("(", ")"), ("[", "]"), ("- ", ""), ("", ";")]);
        let mut one = Vec::new();
        if meaning == Meaning::Map {
            let word = self.word();
            one.push(Attr::new(word));
            one.extend(self.idle());
            one.push(Attr::new(lit(self.c.pick(&["=", ":", ": "]))));
        }
        one.extend(self.idle());
        one.push(Attr::new(user("value")));
        let one = self.ty(&format!("{id}_one"), one);
        let mut seq = vec![Attr::new(lit(open))];
        seq.extend(self.idle());
        let after = lit(self.c.pick(&[",", "\n", ";", " ", ""]));
        let one = match self.c.one_in(4) {
            true => self.handed(id, one),
            false => one,
        };
        match self.c.below(4) {
            3 => {
                let joined = self.joined(after, one);
                let some = Attr::new(choice(vec![Attr::new(joined), Attr::new(lit(""))]));
                seq.push(some);
            }
            // A first one, then the others after what is between them.
            0 | 1 => {
                let next = vec![Attr::new(after), Attr::new(one.clone())];
                let next = self.ty(&format!("{id}_next"), next);
                let some = vec![Attr::new(one), many(0, Attr::new(next))];
                let some = Attr::new(self.ty(&format!("{id}_some"), some));
                let none = Attr::new(lit(""));
                let all = match self.c.one_in(4) {
                    true => vec![none, some],
                    false => vec![some, none],
                };
                seq.push(Attr::new(choice(all)));
            }
            _ => {
                let whole = vec![Attr::new(one), Attr::new(after)];
                let whole = self.ty(&format!("{id}_whole"), whole);
                seq.push(many(self.c.below(2) as u64, Attr::new(whole)));
            }
        }
        seq.extend(self.idle());
        seq.push(Attr::new(lit(close)));
        means(self.ty(id, seq), meaning)
    }

    /// The same after so many spaces, which is handed to it.
    fn handed(&mut self, id: &str, one: What) -> What {
        let id = format!("{id}_handed");
        let handed = ty(&id, vec![spaces(), Attr::new(one)]);
        self.types.push(taking(handed));
        What::User {
            path: vec![id],
            args: vec![expr(self.c.pick(&["0", "1", "2"]))],
        }
    }

    /// Some of a type with this between them, and so many spaces, by a
    /// composite that is given that type and handed how many.
    fn joined(&mut self, between: What, one: What) -> What {
        let of = || Attr::new(What::TypeParam("of".into()));
        let next = ty("next", vec![Attr::new(between), spaces(), of()]);
        let some = Attr::new(What::User {
            path: vec!["next".into()],
            args: vec![expr("n")],
        });
        let hash = self.library.define(Type {
            type_params: vec!["of".into()],
            types: vec![taking(next)],
            ..taking(ty("joined", vec![of(), many(0, some)]))
        });
        What::Composite {
            hash,
            args: vec![expr(self.c.pick(&["0", "0", "1"]))],
            types: vec![one],
        }
    }

    /// A list on lines that are indented by as much as the first one.
    fn below(&mut self) -> Attr {
        let with = |id: &str, args: &[&str]| What::User {
            path: vec![id.into()],
            args: args.iter().map(|arg| expr(arg)).collect(),
        };
        let cond = self
            .c
            .pick(&["next.length > n", "next.length >= n", "n < 2"]);
        let lines = Attr {
            cond: Some(expr(cond)),
            ..Attr::new(with("lines", &["next.length"]))
        };
        let mut all = vec![means(with("lines", &["next.length"]), Meaning::List)];
        all[0].cond = lines.cond;
        if self.c.one_in(2) {
            all.push(means(lit("~"), Meaning::Is(Constant::Null)));
        }
        let ahead = What::Text(Text::Ahead(Box::new(run(ByteSet::of(b" "), 0, None))));
        let below = vec![
            Attr::new(lit("\n")),
            named("next", ahead),
            Attr::new(choice(all)),
        ];
        let no_more = What::Text(Text::Not(Box::new(lit(" "))));
        let mut line = vec![spaces(), Attr::new(no_more), Attr::new(lit("- "))];
        if self.c.one_in(4) {
            line.remove(1);
        }
        let value = user("value");
        line.push(Attr::new(match self.c.one_in(3) {
            false => choice(vec![Attr::new(with("below", &["n"])), Attr::new(value)]),
            true => value,
        }));
        let more = many(1, Attr::new(with("line", &["n"])));
        self.types.push(taking(ty("below", below)));
        self.types.push(taking(ty("lines", vec![more])));
        self.types.push(taking(ty("line", line)));
        Attr::new(with("below", &["0"]))
    }
}

/// The same description but for a few of its pieces: an alternative that is
/// not there, or that comes before another; a run that may be shorter; a
/// field that is not there.
pub fn altered(c: &mut Choices, library: &Library) -> Library {
    let mut library = library.clone();
    let count = c.below(4);
    for _ in 0..count {
        let ty = &mut library.roots[0];
        let place = c.below(ty.types.len() + 1);
        let ty = match place {
            0 => ty,
            place => &mut ty.types[place - 1],
        };
        if ty.seq.is_empty() {
            continue;
        }
        if c.one_in(6) && ty.seq.len() > 1 {
            let place = c.below(ty.seq.len());
            ty.seq.remove(place);
            continue;
        }
        let place = c.below(ty.seq.len());
        alter(c, &mut ty.seq[place].what);
    }
    library
}

fn alter(c: &mut Choices, what: &mut What) {
    let What::Text(text) = what else {
        return;
    };
    match text {
        Text::Run { set: of, min, max } => match c.below(3) {
            0 => *min = min.saturating_sub(1),
            1 if max.is_none() => *min += 1,
            _ => *of = set(c),
        },
        Text::Choice(all) if all.len() > 1 => {
            let (a, b) = (c.below(all.len()), c.below(all.len()));
            match c.below(4) {
                0 => drop(all.remove(a)),
                1 | 2 => all.swap(a, b),
                _ => alter(c, &mut all[a].what),
            }
        }
        Text::Choice(_) => {}
        Text::Ahead(of) if c.one_in(2) => *text = Text::Not(of.clone()),
        Text::Not(of) if c.one_in(2) => *text = Text::Ahead(of.clone()),
        Text::Ahead(of) | Text::Not(of) => alter(c, of),
    }
}

/// Values as they are given where nothing says what they are.
const WORDS: &[&str] = &[
    "5", "+5", "-5", "007", "1.50", "15e-1", "0x1f", "no", "null", "true", "a", "",
];

/// The same values, where the words that say that there is none are none:
/// that is how they are read again.
pub fn worth(data: &Put) -> Put {
    match data {
        Put::Word(word) if ["", "null"].contains(&&word[..]) => Put::Null,
        Put::List(items) => Put::List(items.iter().map(worth).collect()),
        Put::Map(items) => {
            let one = |(name, value): &(String, Put)| (name.clone(), worth(value));
            Put::Map(items.iter().map(one).collect())
        }
        data => data.clone(),
    }
}

/// A value, which holds others at most so deep.
pub fn value(c: &mut Choices, deep: usize) -> Put {
    let some = match deep {
        0 => 7,
        _ => 11,
    };
    match c.below(some) {
        0 => Put::Null,
        1 => Put::Bool(c.one_in(2)),
        2 => Put::Int(c.pick(&[0, 1, 7, -1, 10, 255, 1 << 70])),
        3 => Put::Float(c.pick(&[0.5, -0.0, -2.25, 1e21, f64::INFINITY])),
        4 | 5 => Put::Str(word(c)),
        6 => Put::Word(c.pick(WORDS).into()),
        7 | 8 => Put::List((0..c.below(4)).map(|_| value(c, deep - 1)).collect()),
        _ => {
            let one = |c: &mut Choices| (word(c), value(c, deep - 1));
            Put::Map((0..c.below(4)).map(|_| one(c)).collect())
        }
    }
}

/// The values of a structure of [`grammar`].
pub fn fields(c: &mut Choices) -> Put {
    let some = value(c, 2);
    let mut all = vec![("some".into(), some), ("last".into(), Put::Str(word(c)))];
    if c.one_in(4) {
        // There may be none, or it may be another.
        all.push((KIND.into(), Put::Str(c.pick(BYTES).into())));
    }
    Put::Map(all)
}

/// A text made of the bytes that descriptions are made of.
fn word(c: &mut Choices) -> String {
    (0..c.below(4))
        .map(|_| c.pick(&["a", "b", "c", "x", "bb", "z"]))
        .collect::<String>()
        + c.pick(&[
            "", "", "", ";", "'", " ", "\n", "\\", "-", "no", "1", ")", ": ",
        ])
        + c.pick(&["", "", "a", " a", "2"])
}
