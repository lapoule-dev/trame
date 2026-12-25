//! Values that a function found: what is made is what is read, however it is
//! put together, and bytes that nothing wrote are refused.

use trame_core::found::{Event, Found, Item, Kind, MAX_NESTED};

fn written(found: &Found) -> Vec<u8> {
    let mut out = b"before".to_vec();
    found.write(&mut out);
    let written = out.split_off(6);
    assert_eq!(written.len(), found.size());
    written
}

/// A value of every kind, some inside others.
fn all() -> Found {
    Found::structure([
        ("null", Found::null()),
        ("bits", Found::list([Found::bool(true), Found::bool(false)])),
        (
            "numbers",
            Found::list([
                Found::int(0),
                Found::int(-1),
                Found::int(127),
                Found::int(u64::MAX),
                Found::int(i128::MAX),
                Found::int(i128::MIN),
            ]),
        ),
        ("eight", Found::float(0.1)),
        ("four", Found::single(0.1)),
        ("none", Found::float(f64::NAN)),
        ("text", Found::text("a \"é\"\n")),
        ("bytes", Found::bytes(b"\x00\xff")),
        ("kind", Found::named("deflate", 8)),
        ("lost", Found::undecoded(Some("KOI8-U"), b"\x01")),
        ("lost", Found::undecoded(None, b"")),
        (
            "deep",
            Found::structure([
                ("kind", Found::named("kind", -8)),
                ("empty", Found::structure([])),
                ("list", Found::list([])),
            ]),
        ),
    ])
}

const JSON: &str = "{\"null\":null,\"bits\":[true,false],\
    \"numbers\":[0,-1,127,18446744073709551615,\
    170141183460469231731687303715884105727,-170141183460469231731687303715884105728],\
    \"eight\":0.1,\"four\":0.1,\"none\":\"NaN\",\"text\":\"a \\\"é\\\"\\n\",\"bytes\":\"00ff\",\
    \"kind\":{\"name\":\"deflate\",\"value\":8},\
    \"lost\":{\"encoding\":\"KOI8-U\",\"bytes\":\"01\"},\"lost\":{\"encoding\":null,\"bytes\":\"\"},\
    \"deep\":{\"kind\":{\"name\":\"kind\",\"value\":-8},\"empty\":{},\"list\":[]}}";

#[test]
fn a_value_is_read_as_it_was_made() {
    let found = all();
    assert_eq!(found.to_string(), JSON);
    let bytes = written(&found);
    let read = Item::of(&bytes).unwrap();
    // Two that hold the same are equal, a float that is no number too.
    assert_eq!(found, all());
    assert_eq!(written(&all()), bytes);
    // A name is written once, whatever has it.
    let count = |name: &[u8]| bytes.windows(name.len()).filter(|at| *at == name).count();
    assert_eq!([count(b"kind"), count(b"lost"), count(b"deflate")], [1; 3]);

    let kind = |path: &[&str]| {
        let path: Vec<String> = path.iter().map(|name| name.to_string()).collect();
        read.at(&path).map(Item::kind)
    };
    assert_eq!(kind(&["null"]), Some(Kind::Null));
    assert_eq!(kind(&["eight"]), Some(Kind::Float(0.1)));
    assert_eq!(kind(&["four"]), Some(Kind::Single(0.1)));
    assert_eq!(kind(&["bytes"]), Some(Kind::Bytes(b"\x00\xff")));
    let named = |name, value| Some(Kind::Named { name, value });
    assert_eq!(kind(&["kind"]), named("deflate", 8));
    assert_eq!(kind(&["deep", "kind"]), named("kind", -8));
    // Of two of one name, the first.
    let encoding = Some("KOI8-U");
    let lost = Kind::Undecoded {
        encoding,
        bytes: b"\x01",
    };
    assert_eq!(kind(&["lost"]), Some(lost));
    assert!(matches!(kind(&[]), Some(Kind::Structure(_))));
    assert_eq!(kind(&["no"]), None);
    assert_eq!(kind(&["kind", "name"]), None);
    let Some(Kind::List(held)) = kind(&["numbers"]) else {
        panic!("no list");
    };
    let numbers: Vec<_> = held.elements().map(Item::kind).collect();
    let ints = [0, -1, 127, u64::MAX as i128, i128::MAX, i128::MIN];
    assert_eq!(numbers, ints.map(Kind::Int));
}

#[test]
fn a_whole_number_or_a_boolean_is_64_bits() {
    let word = |found: Found| found.root().word();
    assert_eq!(word(Found::int(i64::MIN)), Some(i64::MIN));
    assert_eq!(word(Found::int(i64::MAX)), Some(i64::MAX));
    assert_eq!(word(Found::int(1u64 << 63)), None);
    assert_eq!(word(Found::int(i128::from(i64::MIN) - 1)), None);
    assert_eq!(word(Found::named("x", 7)), Some(7));
    assert_eq!(word(Found::bool(true)), Some(1));
    assert_eq!(word(Found::bool(false)), Some(0));
    for none in [Found::null(), Found::float(1.0), Found::text("1"), all()] {
        assert_eq!(none.root().word(), None);
    }
}

#[test]
fn a_number_is_asked_for_by_names() {
    let found = Found::structure([
        ("a", Found::structure([("b", Found::int(5))])),
        (
            "one",
            Found::list([Found::int(1), Found::structure([("x", Found::int(2))])]),
        ),
        ("few", Found::list([4, -3, 2].map(Found::int))),
        ("size", Found::int(-9)),
        ("text", Found::text("éa")),
        ("bytes", Found::bytes(b"\xf0\x01")),
        ("kind", Found::named("k", 7)),
        ("on", Found::bool(true)),
        ("empty", Found::list([])),
        ("none", Found::bytes(b"")),
    ]);
    let number = |names: &str| {
        let path: Vec<String> = names.split_terminator('.').map(str::to_string).collect();
        found.root().number(&path)
    };
    for (names, expected) in [
        ("a.b", Some(5)),
        ("one.first", Some(1)),
        ("one.last.x", Some(2)),
        ("one.size", Some(2)),
        ("one.length", Some(2)),
        // A structure has members, whatever they are called.
        ("size", Some(-9)),
        ("a.size", None),
        ("text.length", Some(2)),
        ("text.size", None),
        ("bytes.length", Some(2)),
        ("bytes.size", Some(2)),
        ("bytes.first", Some(0xf0)),
        ("bytes.last", Some(1)),
        ("kind", Some(7)),
        ("kind.to_i", Some(7)),
        ("on.to_i", Some(1)),
        ("size.to_i", None),
        ("bytes.min", Some(1)),
        ("bytes.max", Some(0xf0)),
        ("few.min", Some(-3)),
        ("few.max", Some(4)),
        // Not all of them are numbers, or there is none.
        ("one.max", None),
        ("empty.max", None),
        ("none.min", None),
        ("empty.first", None),
        ("empty.last", None),
        ("empty.size", Some(0)),
        ("none.first", None),
        ("none.last", None),
        ("", None),
        ("a", None),
        ("a.b.c", None),
        ("one.x", None),
        ("one.last", None),
    ] {
        assert_eq!(number(names), expected, "{names}");
    }
}

#[test]
fn the_parts_of_a_value_come_in_order() {
    let found = Found::structure([("a", Found::list([Found::int(1)])), ("b", Found::null())]);
    let kinds: Vec<String> = (found.root().events())
        .map(|event| match event {
            Event::Key(name) => name.into(),
            Event::Value(Kind::Structure(_)) => "{".into(),
            Event::Value(Kind::List(_)) => "[".into(),
            Event::Value(kind) => format!("{kind:?}"),
            Event::Close => "close".into(),
        })
        .collect();
    let expected = ["{", "a", "[", "Int(1)", "close", "b", "Null", "close"];
    assert_eq!(kinds, expected);
}

/// A list in a list, so many times, around a value.
fn lists(deep: usize, inside: Found) -> Found {
    (0..deep).fold(inside, |inside, _| Found::list([inside]))
}

#[test]
fn a_value_is_read_down_to_a_bound() {
    let most = lists(MAX_NESTED, Found::null());
    assert_eq!(most.nested(), MAX_NESTED);
    assert!(Item::of(&written(&most)).is_some());
    let more = lists(1, most);
    assert_eq!(more.nested(), MAX_NESTED + 1);
    assert_eq!(Item::of(&written(&more)), None);
    // What is made may nest deeper: nothing here calls itself for it.
    let far = MAX_NESTED + 256;
    let deep = lists(far - MAX_NESTED - 1, more);
    assert_eq!(deep.nested(), far);
    assert_eq!(deep.to_string().len(), 2 * far + "null".len());
    assert_eq!(deep.clone(), deep);
}

#[test]
fn bytes_that_nothing_wrote_are_refused() {
    let bytes = written(&all());
    // Cut anywhere, or with something after.
    for end in 0..bytes.len() {
        assert_eq!(Item::of(&bytes[..end]), None, "{end}");
    }
    let mut more = bytes.clone();
    more.push(0);
    assert_eq!(Item::of(&more), None);
    // Any byte changed: it is refused or it is another value, which is
    // then written without a fault.
    let mut read = 0;
    for at in 0..bytes.len() {
        for bit in 0..8 {
            let mut other = bytes.clone();
            other[at] ^= 1 << bit;
            if let Some(item) = Item::of(&other) {
                read += 1;
                item.events().count();
            }
        }
    }
    assert!(read > 100, "{read}");
    let of = |value: &[u8]| {
        let whole = [&0u64.to_le_bytes()[..], value].concat();
        Item::of(&whole).map(|item| format!("{:?}", item.kind()))
    };
    assert_eq!(of(&[3, 0x83, 0x01]).as_deref(), Some("Int(-66)"));
    // A number has one writing, of 128 bits at most.
    assert_eq!(of(&[3, 0x83, 0x00]), None);
    assert!(of(&[&[3][..], &[0xff; 18], &[0x03]].concat()).is_some());
    assert_eq!(of(&[&[3][..], &[0xff; 18], &[0x07]].concat()), None);
    assert_eq!(of(&[&[3][..], &[0xff; 19], &[0x01]].concat()), None);
    // No tag, no text, and lengths past the end.
    assert_eq!(of(&[]), None);
    assert_eq!(of(&[13]), None);
    assert_eq!(of(&[6, 1, 0xff]), None);
    assert_eq!(of(&[6, 2, b'a']), None);
    assert_eq!(of(&[&[8][..], &u64::MAX.to_le_bytes()].concat()), None);
    assert_eq!(Item::of(&u64::MAX.to_le_bytes()), None);
}
