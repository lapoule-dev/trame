//! What a description says of text and of repetition, under both codes: at
//! each byte that its run looks at, how many bytes the description would go
//! on with.

use trame_cli::corpus::{manifest, store};
use trame_cli::{Engine, Parser};
use trame_core::expr::Expr;
use trame_core::model::{Attr, Constant, Library, Meaning, Repeat, Text, Type, Valid, What, known};
use trame_core::plan::ByteSet;
use trame_score::{Files, NoScore, Score, Why, free_bits_parser, score};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::inputs::words;
use trame_testing::lowering::library;
use trame_testing::model::{literal, named, number, sized, ty, user};
use trame_testing::texts;

/// The score of a description on files that are all seen.
#[track_caller]
fn scored(library: &Library, files: &[&[u8]]) -> Score {
    let files = Files {
        seen: files,
        held: &[],
    };
    score(library, &files).unwrap_or_else(|why| panic!("{why}"))
}

/// What a description determines of one file.
#[track_caller]
fn determined(library: &Library, file: &[u8]) -> f64 {
    scored(library, &[file]).structure.determined_bits
}

/// The bits of each file under the code of what a description allows, when
/// it reads it.
fn free_bits(library: &Library, files: &[&[u8]]) -> Vec<Option<f64>> {
    let parser = Parser::new(library, Engine::Reference).expect("a parser");
    free_bits_parser(&parser, files).expect("a rule for everything")
}

#[track_caller]
fn close(one: f64, other: f64) {
    let near = (one - other).abs() <= 1e-9 * one.abs().max(other.abs()).max(1.0);
    assert!(near, "{one} and {other}");
}

fn text(what: Text) -> Attr {
    Attr::new(What::Text(what))
}

/// The longest run of these bytes, of so many at least.
fn run(set: ByteSet, min: u64) -> Attr {
    let max = None;
    text(Text::Run { set, min, max })
}

fn choice(ways: Vec<Attr>) -> Attr {
    text(Text::Choice(ways))
}

fn means(attr: Attr, meaning: Meaning) -> Attr {
    let means = Some(meaning);
    Attr { means, ..attr }
}

/// As many as are there, and so many at least.
fn many(min: u64, attr: Attr) -> Attr {
    let repeat = Some(Repeat::Many { min });
    Attr { repeat, ..attr }
}

/// The end of the content: no byte is there.
fn end() -> Attr {
    let any = What::Text(Text::Run {
        set: ByteSet::EMPTY.inverted(),
        min: 1,
        max: Some(1),
    });
    text(Text::Not(Box::new(any)))
}

fn alone(seq: Vec<Attr>) -> Library {
    Library::alone(ty("t", seq))
}

fn types(first: Vec<Attr>, others: Vec<Type>) -> Library {
    Library::alone(Type {
        types: others,
        ..ty("t", first)
    })
}

const DIGITS: ByteSet = ByteSet::span(b'0', b'9');

/// A description that only says where a file is cut reads every file, and
/// gives nothing of any.
#[test]
fn a_file_that_is_only_cut_is_not_determined() {
    let kaitai = |fields: &str| library(&format!("meta: {{id: t}}\nseq:\n{fields}"));
    let lines = kaitai(
        "  - {id: lines, type: line, repeat: eos}
types:
  line:
    seq:
      - {id: bytes, terminator: 10, eos-error: false}
",
    );
    let pieces =
        kaitai("  - {id: a, terminator: 44, eos-error: false}\n  - {id: b, size-eos: true}\n");
    let kept = kaitai(
        "  - {id: a, terminator: 0, include: true, eos-error: false}\n  - {id: b, size-eos: true}\n",
    );
    let left = kaitai(
        "  - {id: a, terminator: 0, consume: false, eos-error: false}\n  - {id: b, size-eos: true}\n",
    );
    let padded = kaitai("  - {id: a, size: 3, pad-right: 32}\n  - {id: b, size-eos: true}\n");
    let ended = kaitai(
        "  - {id: a, type: str, encoding: UTF-8, size: 3, terminator: 0}\n  - {id: b, size-eos: true}\n",
    );
    let comma = ByteSet::of(b",");
    let texts = types(
        vec![
            named("first", run(comma.inverted(), 0)),
            named("others", many(0, Attr::new(user("piece")))),
        ],
        vec![ty(
            "piece",
            vec![literal(","), named("bytes", run(comma.inverted(), 0))],
        )],
    );
    let files: [&[u8]; 6] = [
        b"one,two\nthree\0four,,\n\n",
        b"nothing cuts this",
        b"\n,\0\n,\0",
        b"    ",
        b"\xff\xfe\x00\x00\x80 ,",
        b"a\nb",
    ];
    for library in [&lines, &pieces, &kept, &left, &padded, &ended] {
        for file in files {
            assert_eq!(determined(library, file), 0.0, "{file:?}");
        }
        let score = scored(library, &files);
        assert_eq!(score.structure.determined_bits, 0.0);
        close(score.structure.evidence_bits, -score.description_bits);
    }
    // The writer makes texts of characters: the files of a text are such.
    for file in [&b"one,two\nthree\0four,,\n\n"[..], b"nothing", b",", b""] {
        assert_eq!(determined(&texts, file), 0.0, "{file:?}");
    }
}

/// A syntax that is no other: a tree of names, each with its numbers
/// between bars and its children between angles, separated by dots; a name
/// may be anything between backquotes, where a caret says that the next
/// letter is itself.
fn tree() -> Library {
    let of = |name: &str| Attr::new(user(name));
    let quoted = ByteSet::of(b"`^").inverted();
    let itself = |two: &str, one: &str| means(literal(two), Meaning::Is(Constant::Str(one.into())));
    // One, then others after what separates them, between these.
    let between = |open: &str, of: Attr, more: &str, close: &str| {
        let more = many(0, Attr::new(user(more)));
        vec![literal(open), of, more, literal(close)]
    };
    let node = || means(of("node"), Meaning::List);
    let types = vec![
        ty(
            "node",
            vec![
                choice(vec![
                    means(run(ByteSet::span(b'a', b'z'), 1), Meaning::Text),
                    of("quoted"),
                ]),
                choice(vec![means(of("numbers"), Meaning::List), literal("")]),
                choice(vec![means(of("nodes"), Meaning::List), literal("")]),
            ],
        ),
        ty(
            "quoted",
            vec![
                literal("`"),
                means(
                    many(0, choice(vec![run(quoted, 1), of("itself")])),
                    Meaning::Text,
                ),
                literal("`"),
            ],
        ),
        ty(
            "itself",
            vec![choice(vec![itself("^`", "`"), itself("^^", "^")])],
        ),
        ty(
            "number",
            vec![means(run(DIGITS, 1), Meaning::Number { base: 10 })],
        ),
        ty("numbers", between("|", of("number"), "more_numbers", "|")),
        ty("more_numbers", vec![literal(" "), of("number")]),
        ty("nodes", between("<", node(), "more_nodes", ">")),
        ty("more_nodes", vec![literal("."), node()]),
    ];
    self::types(vec![node(), end()], types)
}

/// A text of [`tree`].
fn a_tree(c: &mut Choices, deep: usize) -> String {
    let mut text = match c.one_in(3) {
        true => "`it ^` s`".to_string(),
        false => c.pick(&["a", "root", "leaf", "node"]).to_string(),
    };
    if c.one_in(2) {
        let numbers: Vec<String> = (0..1 + c.below(4))
            .map(|_| c.below(1000).to_string())
            .collect();
        text += &format!("|{}|", numbers.join(" "));
    }
    if deep > 0 && !c.one_in(4) {
        let children: Vec<String> = (0..1 + c.below(3)).map(|_| a_tree(c, deep - 1)).collect();
        text += &format!("<{}>", children.join("."));
    }
    text
}

/// Texts of a syntax, always the same.
fn drawn_texts(count: usize, made: impl Fn(&mut Choices) -> Vec<u8>) -> Vec<Vec<u8>> {
    let mut word = 88_172_645_463_325_252u64;
    let mut next = || {
        word ^= word << 13;
        word ^= word >> 7;
        word ^= word << 17;
        (word >> 16) as u32
    };
    let mut choices = || Choices::of((0..600).map(|_| next()).collect());
    (0..count).map(|_| made(&mut choices())).collect()
}

/// Three syntaxes, of which the sources of the scorer name none: what each
/// determines of a file is a good part of it, and is the same whatever the
/// other files; so the evidence grows by as much a file, and what the
/// description costs is paid once.
#[test]
fn the_evidence_of_a_syntax_grows_with_the_files_that_follow_it() {
    // Two hundred files of twenty bytes at least that the syntax reads: a
    // few texts of those that are known break it.
    let long = |library: Library, made: Vec<Vec<u8>>| {
        let made = made.iter().map(Vec::as_slice);
        let made: Vec<&[u8]> = made.filter(|file| file.len() >= 20).collect();
        let free = free_bits(&library, &made);
        let read = made.iter().zip(free);
        let read = read.filter_map(|(file, free)| Some((file.to_vec(), free?)));
        let read: Vec<(Vec<u8>, f64)> = read.take(200).collect();
        assert_eq!(read.len(), 200, "enough files");
        (library, read)
    };
    let trees = drawn_texts(400, |c| a_tree(c, 3).into_bytes());
    let json = drawn_texts(900, |c| texts::JSON.text(c));
    let yaml = drawn_texts(900, |c| texts::YAML.text(c));
    for (name, (library, files), share) in [
        ("tree", long(tree(), trees), 0.25),
        ("json", long(known::json(), json), 0.25),
        ("yaml", long(known::yaml(), yaml), 0.02),
    ] {
        let bits = |(file, free): &(Vec<u8>, f64)| 8.0 * file.len() as f64 - free;
        let each: Vec<f64> = files.iter().map(bits).collect();
        let files: Vec<&[u8]> = files.iter().map(|(file, _)| file.as_slice()).collect();
        for count in [1, 2, 20, 200] {
            let score = scored(&library, &files[..count]);
            let bits = 8.0 * score.bytes as f64;
            let structure = &score.structure;
            close(structure.determined_bits, each[..count].iter().sum());
            close(
                structure.evidence_bits,
                structure.determined_bits - score.description_bits,
            );
            assert!(structure.determined_bits > share * bits, "{name}");
            println!(
                "{name}: {count} files, {} bytes, determined {:.1}, described {:.1}, \
                 evidence {:.1}, data {:.1}, null {:.1}; against the background of the files, \
                 determined {:.1}, regret {:.1}, evidence {:.1}",
                score.bytes,
                structure.determined_bits,
                score.description_bits,
                structure.evidence_bits,
                score.data_bits,
                score.null_bits,
                structure.background.determined_bits,
                structure.background.regret_bits,
                structure.background.evidence_bits
            );
            // Letters that come more or less often are not all that the
            // syntax says of them: against the background of the files a
            // third to a half of it is left.
            let kept = structure.background.determined_bits / structure.determined_bits;
            assert!((0.25..0.9).contains(&kept), "{name}: {kept}");
            // What is left is paid once for all files too, but two hundred
            // of them do not show the syntax that allows nearly anything.
            let background = structure.background.evidence_bits;
            let shown = count == 200 && name != "yaml";
            assert_eq!(background > 1000.0, shown, "{name}: {background}");
        }
        // The same file again shows as much again.
        let twice = scored(&library, &[files[0], files[0]]);
        close(twice.structure.determined_bits, 2.0 * each[0]);
    }
}

/// Bytes that a description tells apart, each with how many are like it to
/// the description: the files of these bytes stand for all files.
type Letters = &'static [(u8, f64)];

/// The letters `a`, `b` and `c`, and one for the 253 others.
const ABC: Letters = &[(b'a', 1.0), (b'b', 1.0), (b'c', 1.0), (b'x', 253.0)];

/// The files of these letters, up to so many, with how many files each
/// stands for.
fn files_of(letters: Letters, longest: usize) -> Vec<(Vec<u8>, f64)> {
    let these: Vec<u8> = letters.iter().map(|(letter, _)| *letter).collect();
    let count = |byte: &u8| {
        letters
            .iter()
            .find(|(letter, _)| letter == byte)
            .map_or(0.0, |one| one.1)
    };
    let files = words(&these, longest).into_iter();
    files
        .map(|file| {
            let stands = file.iter().map(count).product();
            (file, stands)
        })
        .collect()
}

/// The sum, over every file of each length that a description reads, of
/// `2^-free`.
fn shares(library: &Library, files: &[(Vec<u8>, f64)]) -> Vec<f64> {
    let bytes: Vec<&[u8]> = files.iter().map(|(file, _)| file.as_slice()).collect();
    let mut shares = Vec::new();
    for ((file, stands), free) in files.iter().zip(free_bits(library, &bytes)) {
        shares.resize(shares.len().max(file.len() + 1), 0.0);
        shares[file.len()] += free.map_or(0.0, |free| stands * (-free).exp2());
    }
    shares
}

/// The files of a length that a description reads share one: all of it when
/// each wrong byte is refused as it comes.
#[test]
fn the_files_of_a_text_share_one_at_most() {
    const NUMBERS: Letters = &[(b'0', 10.0), (b'.', 1.0), (b'x', 245.0)];
    let digits = || named("digits", run(DIGITS, 1));
    let rest = || named("rest", run(ByteSet::EMPTY.inverted(), 0));
    let not = |what: What| text(Text::Not(Box::new(what)));
    let ahead = |what: What| text(Text::Ahead(Box::new(what)));
    let magic = |bytes: &str| What::Magic(bytes.as_bytes().to_vec());
    #[rustfmt::skip]
    let cases: Vec<(&str, Letters, Vec<Attr>, [f64; 5])> = vec![
        ("digits", NUMBERS, vec![digits(), end()], [0.0, 1.0, 1.0, 1.0, 1.0]),
        ("a constant after digits", NUMBERS, vec![digits(), literal("."), end()], [0.0, 0.0, 1.0, 1.0, 1.0]),
        ("a choice", ABC, vec![choice(vec![literal("ab"), literal("ac"), literal("b")]), rest()], [0.0, 1.0, 1.0, 1.0, 1.0]),
        ("what is not there", ABC, vec![not(magic("a")), rest()], [1.0; 5]),
        ("what is not there, of two bytes", ABC, vec![not(magic("ab")), rest()], [1.0; 5]),
        ("what is ahead", ABC, vec![ahead(magic("ab")), rest()], [0.0, 0.0, 1.0, 1.0, 1.0]),
        ("one or more", ABC, vec![named("all", many(1, choice(vec![literal("a"), literal("b")]))), end()], [0.0, 1.0, 1.0, 1.0, 1.0]),
        ("elements of two bytes", ABC, vec![named("all", many(0, literal("ab"))), rest()], [1.0; 5]),
    ];
    for (name, letters, seq, expected) in cases {
        let shares = shares(&alone(seq), &files_of(letters, 4));
        for (share, expected) in shares.iter().zip(expected) {
            assert!((share - expected).abs() < 1e-9, "{name}: {shares:?}");
        }
    }
}

/// Draws a piece of text, of the letters `a`, `b` and `c`.
fn piece(c: &mut Choices, deep: usize) -> Attr {
    const SETS: [&[u8]; 5] = [b"a", b"ab", b"bc", b"abc", b"c"];
    let set = |c: &mut Choices| match c.one_in(3) {
        true => ByteSet::of(c.pick(&SETS)).inverted(),
        false => ByteSet::of(c.pick(&SETS)),
    };
    let word = |c: &mut Choices| c.pick(&["a", "b", "c", "ab", "ba", "cab"]);
    let what = |c: &mut Choices| match c.one_in(2) {
        true => What::Magic(word(c).as_bytes().to_vec()),
        false => What::Text(Text::Run {
            set: set(c),
            min: 1,
            max: c.one_in(2).then_some(1),
        }),
    };
    match c.below(if deep == 0 { 3 } else { 9 }) {
        0 => literal(word(c)),
        1 | 2 => {
            let min = c.below(3) as u64;
            let max = c.one_in(3).then(|| min.max(1) + c.below(2) as u64);
            let set = set(c);
            text(Text::Run { set, min, max })
        }
        3 | 4 => choice((0..1 + c.below(3)).map(|_| piece(c, deep - 1)).collect()),
        5 => {
            let min = c.below(3) as u64;
            let one = match c.one_in(3) {
                true => Attr::new(user("held")),
                false => choice(vec![literal(word(c)), run(set(c), 1)]),
            };
            many(min, one)
        }
        6 => text(Text::Not(Box::new(what(c)))),
        7 => text(Text::Ahead(Box::new(what(c)))),
        _ => Attr::new(user("held")),
    }
}

/// Descriptions made of the constructs of text, one of which may hold
/// itself.
fn drawn_text(c: &mut Choices) -> Library {
    // The pieces have names: the writer finds what they were by them.
    let shown = |name: &str, piece: Attr| match piece.what {
        What::Text(Text::Ahead(_) | Text::Not(_)) => piece,
        _ => named(name, piece),
    };
    let mut held: Vec<Attr> = (0..1 + c.below(2))
        .map(|at| shown(&format!("h{at}"), piece(c, 1)))
        .collect();
    if c.one_in(3) {
        held = vec![named(
            "h",
            choice(vec![Attr::new(user("nested")), held.remove(0)]),
        )];
    }
    let nested = vec![literal("a"), named("in", user("held")), literal("b")];
    let mut seq: Vec<Attr> = (0..1 + c.below(3))
        .map(|at| shown(&format!("p{at}"), piece(c, 2)))
        .collect();
    if c.one_in(2) {
        seq.push(end());
    }
    types(seq, vec![ty("held", held), ty("nested", nested)])
}

/// A text drawn at random, and the files of few letters that it reads: none
/// when it has no parser, or one that gives up on a file, as on a text that
/// holds itself before it reads a byte.
fn read(library: &Library, files: &[(Vec<u8>, f64)]) -> Option<Vec<Option<f64>>> {
    let parser = Parser::new(library, Engine::Reference).ok()?;
    let files: Vec<&[u8]> = files.iter().map(|(file, _)| file.as_slice()).collect();
    match free_bits_parser(&parser, &files) {
        Err(NoScore::Impossible(why)) => {
            assert!(matches!(why.why, Why::GaveUp(_)), "{why}");
            None
        }
        free => Some(free.expect("a rule for everything")),
    }
}

#[test]
fn texts_drawn_at_random_are_a_code() {
    let files = files_of(ABC, 3);
    let counted = std::cell::Cell::new([0; 2]);
    drawn(300, 80, |c| {
        let library = drawn_text(c);
        let Some(free) = read(&library, &files) else {
            return;
        };
        let mut shares = [0.0; 4];
        for ((file, stands), free) in files.iter().zip(&free) {
            let Some(free) = free else { continue };
            // No byte costs more than itself.
            assert!(
                (0.0..=8.0 * file.len() as f64).contains(free),
                "{library:?}"
            );
            shares[file.len()] += stands * (-free).exp2();
        }
        let most = shares.iter().copied().fold(0.0, f64::max);
        assert!(most <= 1.0 + 1e-9, "{shares:?} {library:?}");
        let [all, some] = counted.get();
        counted.set([all + 1, some + usize::from(most > 0.0)]);
    });
    let [all, some] = counted.get();
    assert!(some > 100, "{all} descriptions, {some} read a file");
}

/// Every attribute of a description, those of its alternatives too.
fn each_attr(library: &mut Library, on: &mut impl FnMut(&mut Attr)) {
    fn inside(attr: &mut Attr, on: &mut impl FnMut(&mut Attr)) {
        on(attr);
        if let What::Text(Text::Choice(ways)) = &mut attr.what {
            ways.iter_mut().for_each(|way| inside(way, on));
        }
    }
    for root in &mut library.roots {
        root.seq.iter_mut().for_each(|attr| inside(attr, on));
        let types = root.types.iter_mut();
        types.for_each(|ty| ty.seq.iter_mut().for_each(|attr| inside(attr, on)));
    }
}

/// The same description with one thing said less: a constant that is any
/// letter as many times, a class of more bytes, nothing that must not be
/// there or must be ahead, fewer elements, one more alternative.
fn said_less(c: &mut Choices, library: &Library) -> Library {
    let mut less = library.clone();
    let mut count = 0;
    each_attr(&mut less, &mut |_| count += 1);
    let chosen = c.below(count);
    let how = c.below(3);
    let mut at = 0;
    each_attr(&mut less, &mut |attr| {
        at += 1;
        if at != chosen + 1 {
            return;
        }
        let nothing = || What::Magic(Vec::new());
        match (&mut attr.what, &mut attr.repeat) {
            (_, Some(Repeat::Many { min })) if *min > 0 => *min -= 1,
            (What::Magic(bytes), _) if bytes.len() == 1 => {
                attr.what = What::Text(Text::Run {
                    set: match how {
                        0 => ByteSet::of(b"abc"),
                        1 => ByteSet::EMPTY.inverted(),
                        _ => ByteSet::of(bytes).and_bytes(b"x"),
                    },
                    min: 1,
                    max: Some(1),
                });
            }
            (What::Text(Text::Run { set, min, .. }), _) => match (how, *min) {
                (0, 1..) => *min -= 1,
                _ => *set = set.and_bytes(b"ax"),
            },
            (What::Text(Text::Not(_) | Text::Ahead(_)), _) => attr.what = nothing(),
            (What::Text(Text::Choice(ways)), _) => ways.push(literal(["c", "ab", ""][how])),
            _ => {}
        }
    });
    less
}

/// A description that refuses each wrong byte as it comes gives of a file
/// all that can be given: the files of a length then share one exactly. One
/// that reads all that it reads, and more, never gives more.
///
/// One that sees late that a byte was wrong gives less than it says, and
/// one that says less may then give more: it is held to share less than
/// one.
#[test]
fn a_text_that_allows_more_never_determines_more() {
    let files = files_of(ABC, 4);
    let compared = std::cell::Cell::new([0; 2]);
    drawn(600, 90, |c| {
        let library = drawn_text(c);
        let less = said_less(c, &library);
        if less == library {
            return;
        }
        let (Some(strict), Some(loose)) = (read(&library, &files), read(&less, &files)) else {
            return;
        };
        let pairs = strict.iter().zip(&loose);
        // One more alternative, or a run that goes on, may refuse what was
        // read: it does not allow more then.
        let mut refused = pairs.clone();
        if refused.any(|(strict, loose)| strict.is_some() && loose.is_none()) {
            return;
        }
        let mut shares = [0.0; 5];
        for ((file, stands), free) in files.iter().zip(&strict) {
            shares[file.len()] += free.map_or(0.0, |free| stands * (-free).exp2());
        }
        for ((file, _), (strict, loose)) in files.iter().zip(pairs) {
            let (Some(strict), Some(loose)) = (strict, loose) else {
                continue;
            };
            let whole = (shares[file.len()] - 1.0).abs() < 1e-9;
            assert!(
                !whole || *loose >= strict - 1e-9,
                "{file:?}: {strict} and {loose}, {library:?} and {less:?}"
            );
            let [all, more] = compared.get();
            let more = more + usize::from(whole && *loose > strict + 1e-9);
            compared.set([all + usize::from(whole), more]);
        }
    });
    let [all, more] = compared.get();
    assert!(
        all > 1000 && more > 100,
        "{all} files compared, {more} differ"
    );
}

/// The smallest case where saying less determines more: a number whose high
/// byte is wrong is refused once its low byte is there, so that any high
/// byte is counted as one that may come. What is said is not all counted,
/// and nothing is counted that is not said.
#[test]
fn a_number_that_is_refused_late_determines_less_than_it_says() {
    let small = Attr {
        valid: Some(Valid {
            max: Some(Expr::Int(255)),
            ..Valid::default()
        }),
        ..named("n", number("u2be"))
    };
    let one = |name: &str, set: ByteSet| {
        let (min, max) = (1, Some(1));
        named(name, text(Text::Run { set, min, max }))
    };
    let any = ByteSet::EMPTY.inverted();
    let all = named("all", many(1, Attr::new(user("small"))));
    let late = types(vec![all], vec![ty("small", vec![small])]);
    let less = alone(vec![one("high", ByteSet::span(0, 1)), one("low", any)]);
    let files: Vec<Vec<u8>> = (0..=u16::MAX).map(|n| n.to_be_bytes().to_vec()).collect();
    let files: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let free = |library: &Library| {
        let parser = Parser::new(library, Engine::Reference).expect("a parser");
        free_bits_parser(&parser, &files).expect("a rule for everything")
    };
    let (late, less) = (free(&late), free(&less));
    for (at, (late, less)) in late.iter().zip(&less).enumerate() {
        // Every file that the first reads, the second does.
        assert_eq!(*late, (at < 256).then_some(16.0), "{at}");
        assert_eq!(*less, (at < 512).then_some(9.0), "{at}");
    }
    let share = |free: &[Option<f64>]| {
        free.iter()
            .flatten()
            .map(|free| (-free).exp2())
            .sum::<f64>()
    };
    assert_eq!((share(&late), share(&less)), (1.0 / 256.0, 1.0));
}

/// Files that a description reads are counted one by one: no file lowers
/// what is determined, and none changes what another shows.
#[test]
fn one_more_file_never_lowers_what_is_determined() {
    let files = files_of(ABC, 3);
    drawn(100, 80, |c| {
        let library = drawn_text(c);
        let Some(free) = read(&library, &files) else {
            return;
        };
        let its = files.iter().zip(free);
        let its = its.filter_map(|((file, _), free)| Some((file.as_slice(), free?)));
        let its: Vec<(&[u8], f64)> = its.take(6).collect();
        let (mut before, mut sum) = (0.0, 0.0);
        for count in 1..=its.len() {
            let some: Vec<&[u8]> = its[..count].iter().map(|(file, _)| *file).collect();
            let determined = scored(&library, &some).structure.determined_bits;
            let (file, free) = its[count - 1];
            sum += 8.0 * file.len() as f64 - free;
            assert!(determined >= before - 1e-9, "{library:?}");
            close(determined, sum);
            before = determined;
        }
    });
}

/// A record of a constant and a number that measures what follows, so many
/// times in one file: so many times its bits.
#[test]
fn a_record_that_comes_back_in_one_file_shows_its_bits_each_time() {
    let record = |tag: Attr| {
        let fields = vec![
            tag,
            named("size", number("u1")),
            named("bytes", sized(What::Bytes, "size")),
        ];
        ty("record", fields)
    };
    let to_end = Attr {
        repeat: Some(Repeat::ToEnd),
        ..Attr::new(user("record"))
    };
    let tagged = named("tag", literal("TG"));
    let untagged = named("tag", sized(What::Bytes, "2"));
    // As many as are there: the same files, as a text says it.
    let as_text = many(0, Attr::new(user("record")));
    let one: &[u8] = b"TG\x04wxyz";
    for (records, exact) in [(to_end, true), (as_text, false)] {
        let seq = vec![named("records", records)];
        let library = types(seq.clone(), vec![record(tagged.clone())]);
        let weaker = types(seq, vec![record(untagged.clone())]);
        for times in [1, 2, 20, 200] {
            let file = one.repeat(times);
            // Read as a text, a number says less where a record does not fit
            // after it: how much less depends on what the record starts with.
            let given = determined(&library, &file) - determined(&weaker, &file);
            let bits = 16.0 * times as f64;
            assert!(
                (given - bits).abs() < if exact { 1e-9 } else { 0.1 * bits },
                "{given}"
            );
            // Nothing is learned: what the description costs is paid once.
            let score = scored(&library, &[&file]);
            let tag = score
                .constructions
                .iter()
                .find(|one| one.path == "t::record/tag");
            let tag = tag.expect("the constant");
            assert_eq!((tag.files, tag.views), (1, times as u64));
            close(tag.evidence_bits, 16.0 * times as f64 - 16.0);
        }
    }
}

/// A number and bits after a text cost what they cost anywhere: which of
/// their values may come is told by what is said of them.
#[test]
fn numbers_after_a_text_are_taken_whole() {
    let kaitai = |fields: &str| library(&format!("meta: {{id: t, endian: be}}\nseq:\n{fields}"));
    let values = "  - {id: n, type: u2, valid: {max: 9}}
  - {id: a, type: b4}
  - {id: b, type: b12, valid: {any-of: [1, 2, 300]}}
  - {id: size, type: u2}
  - {id: body, size: size}
  - {id: same, type: u2, valid: n}
  - {id: rest, size-eos: true}
";
    let file = b"\0\x05\x51\x2c\0\x03abc\0\x05and more";
    let alone = determined(&kaitai(values), file);
    // From 0 to 9, one of three, one of the twelve sizes that fit, and one.
    let given = 16.0 - 10f64.log2() + 12.0 - 3f64.log2() + 16.0 - 12f64.log2() + 16.0;
    close(alone, given);
    let after = kaitai(&format!(
        "  - {{id: name, type: strz, encoding: ASCII}}\n{values}"
    ));
    let named = [&b"name\0"[..], file].concat();
    // The bytes of the name may all come, and so may its zero: there is
    // room for what follows after each.
    close(determined(&after, &named), given);
}

/// Where a run may give up what it reads for something else, a number is
/// read byte by byte, and what is refused once it is whole is seen in its
/// last byte.
#[test]
fn a_number_that_may_be_given_up_is_taken_byte_by_byte() {
    let mut marked = named("n", number("u2be"));
    marked.valid = Some(Valid {
        eq: Some(Expr::Int(0x4142)),
        ..Valid::default()
    });
    let records = named("records", many(1, Attr::new(user("one"))));
    let library = types(vec![records], vec![ty("one", vec![marked])]);
    // Any first byte may come, since a number fails when it is whole; the
    // second is one byte.
    for times in [1, 2, 7] {
        let file = b"AB".repeat(times);
        let score = scored(&library, &[&file]);
        assert_eq!(score.structure.determined_bits, 8.0 * times as f64);
        let [one] = &score.constructions[..] else {
            panic!("{:?}", score.constructions);
        };
        assert_eq!(
            (&*one.path, one.determined_bits),
            ("t::one/n", 8.0 * times as f64)
        );
    }
    let files = Files {
        seen: &[b"ABAC"],
        held: &[],
    };
    assert!(score(&library, &files).is_err());
}

/// What is said of an alternative with a name is a construction, with its
/// own places; two that share a name are not told apart, and are none.
#[test]
fn an_alternative_with_a_name_is_a_construction() {
    let one = |yes: &str, no: &str| {
        let ways = vec![named(yes, literal("yes")), named(no, literal("no"))];
        alone(vec![choice(ways), end()])
    };
    let files: [&[u8]; 3] = [b"yes", b"no", b"yes"];
    let score = scored(&one("y", "n"), &files);
    let found = |path: &str| {
        let its = score.constructions.iter().find(|one| one.path == path);
        its.map(|one| (one.files, one.views, one.determined_bits, one.stated_bits))
    };
    // The first of three bytes is one of two, that of two is one: the
    // longer word does not fit.
    assert_eq!(found("t/y"), Some((2, 2, 46.0, 24.0)));
    assert_eq!(found("t/n"), Some((1, 1, 16.0, 16.0)));
    let score = scored(&one("n", "n"), &files);
    assert_eq!(score.constructions, []);
    assert_eq!(score.structure.determined_bits, 62.0);
    // The weaker description is that without the alternative's constant.
    let weaker = trame_score::evidence::without(&one("y", "n"), "t/y", "contents");
    let weaker = weaker.expect("the constant is said");
    assert_eq!(reads(&weaker, b"abc"), Some(true));
    assert_eq!(reads(&one("y", "n"), b"abc"), Some(false));
}

/// Whether a description reads a file.
fn reads(library: &Library, file: &[u8]) -> Option<bool> {
    let parser = Parser::new(library, Engine::Reference).ok()?;
    let parsed = parser.fields(file).ok()?;
    Some(parsed.is_some_and(|parsed| parsed.end == file.len()))
}

/// Under the code that learns, what may not come costs nothing, and what
/// comes back costs less and less: never more than the bits that are free
/// and one bit for each place of the description where a byte is needed.
#[test]
fn a_text_that_comes_back_is_learned() {
    let library = tree();
    let one = b"root|1 22 333|<leaf.leaf>";
    let bits = |times: usize| {
        let files: Vec<&[u8]> = vec![one; times];
        let score = scored(&library, &files);
        (
            score.data_bits - score.length_bits,
            score.structure.free_bits,
        )
    };
    let ((first, free), (all, frees)) = (bits(1), bits(100));
    assert!(first <= free + 24.0, "{first} and {free}");
    assert!(first >= free - 24.0, "{first} and {free}");
    close(frees, 100.0 * free);
    assert!(all < 0.7 * 100.0 * first, "{all} and {first}");
    // The names of the fields of a score hold each byte once.
    let score = scored(&library, &[one]);
    let paid: u64 = score.fields.iter().map(|field| field.bytes).sum();
    assert_eq!(paid + score.gaps.bytes, one.len() as u64);
    let shown: f64 = score.fields.iter().map(|field| field.free_bits).sum();
    close(shown + score.gaps.free_bits, free);
}

/// The scorer knows constructs, and no format and no syntax: none is named
/// in its sources, but for the two places that go through every layer that
/// the model has, and treat them alike.
#[test]
fn no_format_is_named_in_the_sources() {
    let names = [
        "json", "yaml", "xml", "csv", "html", "toml", "ini", "png", "gif", "jpeg", "bmp", "wav",
        "pdf", "elf", "docx", "xlsx", "udp", "tcp", "ipv4", "ipv6", "ethernet", "dns", "http",
        "pcap", "protobuf", "asn1", "kaitai",
    ];
    let sources = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut read = 0;
    for file in std::fs::read_dir(sources).expect("the sources") {
        let path = file.expect("a file").path();
        // The command writes its result, and that has a syntax.
        if path.ends_with("main.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a text");
        read += 1;
        for (at, line) in text.lines().enumerate() {
            let words = line.to_lowercase();
            let mut words = words.split(|letter: char| !letter.is_alphanumeric());
            let layer = line.contains("Codec::");
            let named = words.find(|word| names.contains(word) && !layer);
            assert_eq!(named, None, "{}:{}", path.display(), at + 1);
        }
    }
    assert!(read > 5, "{read} files");
}

/// Real files of a syntax, when a test is told where the store of the
/// corpus is: each that its structure reads has bits determined, and all
/// have the sum of them.
#[test]
fn real_texts_have_bits_determined() {
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE") else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return;
    };
    let store = std::path::Path::new(&store);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = std::fs::read(root.join("corpus/manifest.tsv")).expect("the manifest");
    let entries = manifest::parse(&manifest).expect("a manifest");
    for kind in ["text/json", "text/yaml", "text/plain"] {
        let (name, library) = trame_cli::corpus::read::text(kind).expect("a structure");
        let its = entries.iter().filter(|entry| entry.kind == kind);
        let files: Vec<Vec<u8>> = its
            .map(|entry| std::fs::read(store::place(store, entry)).expect("a file of the store"))
            .collect();
        let read = files
            .iter()
            .filter(|file| reads(&library, file) == Some(true));
        let read: Vec<&[u8]> = read.map(Vec::as_slice).collect();
        println!("{name}: {} files, {} read whole", files.len(), read.len());
        assert!(!read.is_empty(), "{name}");
        let mut sum = 0.0;
        for file in &read {
            let score = scored(&library, &[file]);
            let its = score.structure.determined_bits;
            println!(
                "{name}: {} bytes, determined {its:.1}, data {:.1}, null {:.1}",
                file.len(),
                score.data_bits,
                score.null_bits
            );
            assert!(its > 0.0, "{name}");
            sum += its;
        }
        let score = scored(&library, &read);
        println!(
            "{name}: {} files, determined {:.1}, described {:.1}, evidence {:.1}, data {:.1}, null {:.1}",
            read.len(),
            score.structure.determined_bits,
            score.description_bits,
            score.structure.evidence_bits,
            score.data_bits,
            score.null_bits
        );
        close(score.structure.determined_bits, sum);
    }
}

/// What is only looked at ahead asks for no more than what it takes to know
/// whether it is there: what follows then says of the other bytes all that
/// it says.
#[test]
fn what_is_ahead_asks_for_no_more_than_it_takes() {
    let set = ByteSet::span(b'a', b'd');
    let word = || run(set, 2);
    let ahead = text(Text::Ahead(Box::new(run(set, 1).what)));
    let digits = run(ByteSet::span(b'0', b'9'), 1).what;
    let absent = text(Text::Not(Box::new(digits)));
    // One of four, one of four, and one of four or the end: the length of
    // the file says that it is not the end.
    for before in [vec![], vec![ahead], vec![absent]] {
        let seq = [before, vec![named("word", word()), end()]].concat();
        close(determined(&alone(seq), b"abc"), 18.0);
    }
}

/// No run refuses bytes that are not in the encoding of a text, nor looks
/// at where the value of a text ends in its bytes: such a text determines
/// nothing, whatever it holds.
#[test]
fn an_encoding_refuses_no_byte() {
    let files: [&[u8]; 4] = [b"\xffab\x80", b"\x00\xd8ab", b"abcd", b"ab\0d"];
    for encoding in ["ASCII", "UTF-8", "UTF-16LE", "SHIFT_JIS"] {
        for keys in [
            "size: 4",
            "size: 4, terminator: 0",
            "size-eos: true",
            "size: 4, pad-right: 0",
        ] {
            let attr = format!("type: str, encoding: {encoding}, {keys}");
            let library = library(&format!("meta: {{id: t}}\nseq:\n  - {{id: s, {attr}}}\n"));
            assert_eq!(
                scored(&library, &files).structure.determined_bits,
                0.0,
                "{attr}"
            );
        }
    }
}
