//! What a description gives costs nothing: a field that has to be worth an
//! expression of what the decoder knows when it gets there.

use trame_core::expr::parse;
use trame_core::model::{Attr, Extent, Instance, InstanceBody, Library, Size, Type, Valid, What};
use trame_score::code::{Bytes, Whole, length_bits};
use trame_score::{Field, Files, Score, description_bits, score};
use trame_testing::model::{named, number, ty};

#[track_caller]
fn close(one: f64, other: f64) {
    assert!(
        (one - other).abs() <= 1e-9 * one.abs().max(1.0),
        "{one} and {other}"
    );
}

fn seen<'a>(files: &'a [&'a [u8]]) -> Files<'a> {
    Files {
        seen: files,
        held: &[],
    }
}

/// A field that has to be worth an expression.
fn given(attr: Attr, expr: &str) -> Attr {
    let valid = Valid {
        eq: Some(parse(expr).unwrap()),
        ..Valid::default()
    };
    Attr {
        valid: Some(valid),
        ..attr
    }
}

/// Bytes to the end of the stream.
fn rest() -> Attr {
    let extent = Extent::Sized {
        size: Size::ToEnd,
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..named("rest", What::Bytes)
    }
}

fn field<'a>(score: &'a Score, path: &str) -> &'a Field {
    let found = score.fields.iter().find(|field| field.path == path);
    found.unwrap_or_else(|| panic!("no field {path}"))
}

/// What a field is, how many times it was found, its bytes and their bits.
fn paid<'a>(score: &'a Score, path: &str) -> (&'a str, u64, u64, f64) {
    let field = field(score, path);
    (field.what.as_str(), field.found, field.bytes, field.bits)
}

#[test]
fn a_field_that_has_to_be_what_the_decoder_knows_costs_nothing() {
    // A number, one that is twice the first and one, the size of the file
    // less three, where the run is after five bytes, and bytes to the end.
    let fields = vec![
        named("n", number("u1")),
        given(named("twice", number("u1")), "2 * n + 1"),
        given(named("size", number("u2be")), "_io.size - 3"),
        given(named("place", number("u1")), "_io.pos"),
        rest(),
    ];
    let library = Library::alone(ty("t", fields));
    let files: [&[u8]; 3] = [
        b"\x03\x07\x00\x04\x05ab",
        b"\x05\x0b\x00\x02\x05",
        b"\x03\x07\x00\x06\x05abcd",
    ];
    let score = score(&library, &seen(&files)).unwrap();
    // Each is what a constant is: found, and paid nothing.
    assert_eq!(paid(&score, "t/twice"), ("constant", 3, 3, 0.0));
    assert_eq!(paid(&score, "t/size"), ("constant", 3, 6, 0.0));
    assert_eq!(paid(&score, "t/place"), ("constant", 3, 3, 0.0));
    // The first number is paid as a number, and the bytes as bytes.
    let mut whole = Whole::new(8);
    let n: f64 = [3, 5, 3].map(|value| whole.take(value)).iter().sum();
    let mut bytes = Bytes::new();
    let rest = bytes.take_all(b"ababcd");
    assert_eq!(paid(&score, "t/n"), ("u1", 3, 3, n));
    close(field(&score, "t/rest").bits, rest);
    let lengths: f64 = [7, 5, 9].map(length_bits).iter().sum();
    close(score.data_bits, lengths + n + rest);
    // The bytes of what is given are explained, as those of the number:
    // five in each file.
    assert_eq!((score.bytes, score.explained_bytes), (21, 15));
    // A file where one of them is worth something else is refused.
    for wrong in [
        &b"\x03\x08\x00\x04\x05ab"[..],
        b"\x03\x07\x00\x05\x05ab",
        b"\x03\x07\x00\x04\x04ab",
    ] {
        let files = [files[0], wrong];
        assert!(trame_score::score(&library, &seen(&files)).is_err());
    }
}

/// A number and a structure of one number, which has to be worth this.
fn nested(expr: &str) -> Library {
    let inner = ty("inner", vec![given(named("m", number("u1")), expr)]);
    let holds = What::User {
        path: vec!["inner".into()],
        args: Vec::new(),
    };
    let first = Type {
        types: vec![inner],
        ..ty(
            "t",
            vec![named("n", number("u1")), named("in", holds), rest()],
        )
    };
    Library::alone(first)
}

#[test]
fn a_field_whose_expression_names_anything_else_is_paid() {
    let files: [&[u8]; 2] = [b"\x03\x03a", b"\x05\x05b"];
    let mut whole = Whole::new(8);
    let twice: f64 = [3, 5].map(|value| whole.take(value)).iter().sum();
    // A field of the type above: the decoder knows it, and the scorer does
    // not look for it. The field is paid as the number that it is.
    for expr in ["_parent.n", "_root.n"] {
        let score = score(&nested(expr), &seen(&files)).unwrap();
        assert_eq!(paid(&score, "t::inner/m"), ("u1", 2, 2, twice), "{expr}");
    }
    // A value that the type works out, which is no field read before: the
    // decoder knows it too, and the scorer does not look for it.
    let worked = Instance {
        id: "worked".into(),
        body: InstanceBody::Value {
            value: parse("n + 0").unwrap(),
            enum_name: None,
            cond: None,
            evidence: None,
        },
    };
    let fields = vec![
        named("n", number("u1")),
        given(named("m", number("u1")), "worked"),
        rest(),
    ];
    let first = Type {
        instances: vec![worked],
        ..ty("t", fields)
    };
    let score = trame_score::score(&Library::alone(first), &seen(&files)).unwrap();
    assert_eq!(paid(&score, "t/m"), ("u1", 2, 2, twice));
    // The same field, said with the field itself, is given.
    let fields = vec![
        named("n", number("u1")),
        given(named("m", number("u1")), "n + 0"),
        rest(),
    ];
    let score = trame_score::score(&Library::alone(ty("t", fields)), &seen(&files)).unwrap();
    assert_eq!(paid(&score, "t/m"), ("constant", 2, 2, 0.0));
    // A field that is read later in the sequence is known to nobody when
    // the run gets there: the description has no parser, and no score.
    let later = given(named("m", number("u1")), "n");
    let fields = vec![later, named("n", number("u1")), rest()];
    let library = Library::alone(ty("t", fields));
    let why = trame_score::score(&library, &seen(&files)).unwrap_err();
    assert!(why.to_string().contains("not read yet"), "{why}");
}

#[test]
fn the_bits_of_a_description_count_the_expression() {
    let library = |valid: Option<&str>| {
        let size = named("size", number("u2be"));
        let size = match valid {
            Some(expr) => given(size, expr),
            None => size,
        };
        Library::alone(ty("t", vec![size, rest()]))
    };
    let bits = |valid: Option<&str>| description_bits(&library(valid));
    // Saying that a field is worth something costs bits, and a longer
    // expression costs more.
    assert!(bits(Some("7")) > bits(None));
    assert!(bits(Some("_io.size")) > bits(None));
    assert!(bits(Some("_io.size - 3")) > bits(Some("_io.size")));
    assert!(bits(Some("_io.size - 3")) > bits(Some("3")));
    assert!(bits(Some("2 * _io.size - 3")) > bits(Some("_io.size - 3")));
}
