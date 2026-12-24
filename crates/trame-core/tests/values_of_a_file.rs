//! The values of a file in memory: how they are gone through, compared and
//! printed, and that they are what is written as JSON.

use trame_core::contents::{Builder, Contents, Item, Kind};
use trame_core::found::Found;

/// A map with one value of each kind, borrowed where it can be.
fn every_kind() -> Contents<'static> {
    let mut to = Builder::default();
    let map = to.map();
    to.str("null");
    to.null();
    to.str("truth");
    to.bool(true);
    to.str("ints");
    let ints = to.list();
    for int in [0, -1, i64::MAX.into(), i128::from(i64::MAX) + 1, 1 << 64] {
        to.int(int);
    }
    to.signed(-7);
    to.unsigned(u64::MAX);
    to.close(ints, 7);
    to.str("floats");
    let floats = to.list();
    to.float(0.1);
    to.single(0.1);
    to.float(2.0);
    to.float(f64::NAN);
    to.single(f32::INFINITY);
    to.float(f64::NEG_INFINITY);
    to.close(floats, 6);
    to.str("texts");
    let texts = to.list();
    to.str("a");
    to.made_str("é\n\u{1}\"\\");
    to.made_str("");
    to.close(texts, 3);
    to.made_str("raw");
    let raw = to.list();
    to.bytes(&[0, 0xaf]);
    to.made_bytes(&[1]);
    to.close(raw, 2);
    to.str("named");
    to.named("one", 1);
    to.str("undecoded");
    let undecoded = to.list();
    to.undecoded(Some("KOI8-R"), &[0xff]);
    to.undecoded(None, &[]);
    to.close(undecoded, 2);
    to.str("path");
    to.path("a/0");
    to.str("empty");
    let empty = to.map();
    to.close(empty, 0);
    to.close(map, 10);
    to.finish()
}

#[test]
fn a_value_gives_those_it_holds_by_name_and_by_number() {
    let contents = every_kind();
    let root = contents.root();
    let get = |name: &str| root.get(name).unwrap_or_else(|| panic!("{name}"));
    let names: Vec<_> = root
        .as_map()
        .unwrap()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(names.len(), 10);
    assert_eq!(names[..2], [Some("null"), Some("truth")]);
    assert_eq!(names[5], Some("raw"));
    assert!(get("null").is_null() && !get("truth").is_null());
    assert_eq!(get("truth").as_bool(), Some(true));
    let ints = get("ints").as_list().unwrap();
    assert_eq!(ints.len(), 7);
    let ints: Vec<i128> = ints.filter_map(Item::as_int).collect();
    let past = i128::from(i64::MAX) + 1;
    let expected = [0, -1, past - 1, past, 1 << 64, -7, u64::MAX.into()];
    assert_eq!(ints, expected);
    let nth = |name: &str, index| get(name).nth(index);
    assert_eq!(nth("floats", 0).unwrap().as_float(), Some(0.1));
    assert_eq!(nth("floats", 1).unwrap().as_float(), Some(0.1f32.into()));
    // A whole number is a float when it is asked for as one, not the other
    // way.
    assert_eq!(nth("ints", 1).unwrap().as_float(), Some(-1.0));
    assert_eq!(nth("floats", 2).unwrap().as_int(), None);
    assert_eq!(nth("texts", 1).unwrap().as_str(), Some("é\n\u{1}\"\\"));
    assert_eq!(nth("texts", 2).unwrap().kind(), Kind::Str(""));
    assert_eq!(nth("texts", 3), None);
    assert_eq!(nth("raw", 0).unwrap().as_bytes(), Some(&[0, 0xaf][..]));
    assert_eq!(nth("raw", 1).unwrap().kind(), Kind::Bytes(&[1]));
    let named = Kind::Named {
        name: "one",
        value: 1,
    };
    assert_eq!(
        (get("named").kind(), get("named").as_int()),
        (named, Some(1))
    );
    // Elements that are made of several are passed over whole.
    let undecoded = |encoding, bytes| Some(Kind::Undecoded { encoding, bytes });
    let kind = |index| nth("undecoded", index).map(Item::kind);
    assert_eq!(kind(0), undecoded(Some("KOI8-R"), &[0xff]));
    assert_eq!(kind(1), undecoded(None, &[]));
    assert_eq!(kind(2), None);
    assert_eq!(get("path").kind(), Kind::Path("a/0"));
    assert_eq!(get("empty").as_map().map(|map| map.len()), Some(0));
    // What is not there, and what is asked of a value that has none.
    assert_eq!(root.get("no"), None);
    assert_eq!(get("truth").get("a"), None);
    assert_eq!(root.nth(0), None);
    assert_eq!(get("texts").as_str(), None);
    assert_eq!(get("truth").as_bytes(), None);
    assert_eq!(get("null").as_bool(), None);
}

#[test]
fn a_name_that_comes_twice_is_kept_twice_and_the_last_is_found() {
    let mut to = Builder::with_room(5);
    let map = to.map();
    for value in [1, 2] {
        to.str("a");
        to.signed(value);
    }
    to.close(map, 2);
    let contents = to.finish();
    assert_eq!(contents.len(), 5);
    assert_eq!(contents.root().get("a").unwrap().as_int(), Some(2));
    assert_eq!(contents.to_string(), r#"{"a":1,"a":2}"#);
}

#[test]
fn values_are_printed_as_json_and_told_apart_for_who_looks_for_a_fault() {
    let json = concat!(
        r#"{"null":null,"truth":true,"#,
        r#""ints":[0,-1,9223372036854775807,9223372036854775808,"#,
        r#"18446744073709551616,-7,18446744073709551615],"#,
        r#""floats":[0.1,0.1,2,"NaN","Infinity","-Infinity"],"#,
        r#""texts":["a","é\n\u0001\"\\",""],"raw":["00af","01"],"#,
        r#""named":{"name":"one","value":1},"#,
        r#""undecoded":[{"encoding":"KOI8-R","bytes":"ff"},"#,
        r#"{"encoding":null,"bytes":""}],"path":{"path":"a/0"},"empty":{}}"#
    );
    assert_eq!(every_kind().to_string(), json);
    assert_eq!(every_kind().root().to_string(), json);
    let debug = concat!(
        r#"{"null":null,"truth":true,"#,
        r#""ints":[0,-1,9223372036854775807,9223372036854775808,"#,
        r#"18446744073709551616,-7,18446744073709551615],"#,
        r#""floats":[0.1,0.1f32,2.0,NaN,inff32,-inf],"#,
        r#""texts":["a","é\n\u0001\"\\",""],"raw":[x"00af",x"01"],"#,
        r#""named":one=1,"#,
        r#""undecoded":[{"encoding":"KOI8-R","bytes":x"ff"},"#,
        r#"{"encoding":null,"bytes":x""}],"path":@"a/0","empty":{}}"#
    );
    assert_eq!(format!("{:?}", every_kind()), debug);
    let contents = every_kind();
    // And as what a function found, there and back: a value of each kind is
    // that kind there, and a float of four bytes has four.
    let found = Found::from(contents.root());
    assert_eq!(found.to_string(), json);
    let mut back = Builder::default();
    back.found(found.root(), "");
    assert_eq!(format!("{:?}", back.finish()), debug);
    let empty = contents.root().get("ints").unwrap().kind();
    assert!(format!("{empty:?}").starts_with("List([0, -1, 92"));
    let named = contents.root().get("empty").unwrap().kind();
    assert_eq!(format!("{named:?}"), "Map({})");
}

#[test]
fn a_key_that_is_no_string_is_written_as_one() {
    let mut to = Builder::default();
    let map = to.map();
    let keys: [fn(&mut Builder); 5] = [
        |to| to.null(),
        |to| to.bool(false),
        |to| to.signed(-1),
        |to| to.float(1.5),
        |to| to.float(f64::NAN),
    ];
    for key in keys {
        key(&mut to);
        to.signed(0);
    }
    to.close(map, 5);
    let contents = to.finish();
    let expected = r#"{"null":0,"false":0,"-1":0,"1.5":0,"NaN":0}"#;
    assert_eq!(contents.to_string(), expected);
    assert_eq!(Found::from(contents.root()).to_string(), expected);
    assert_eq!(format!("{contents:?}"), "{null:0,false:0,-1:0,1.5:0,NaN:0}");
    // It is not a name.
    assert_eq!(contents.root().get("null"), None);
}

#[test]
fn values_are_the_same_wherever_each_is_kept() {
    // One of each kind, made in one or in several ways.
    type Make = fn(&mut Builder);
    let same: [&[Make]; 17] = [
        &[|to| to.null()],
        &[|to| to.bool(true)],
        &[|to| to.bool(false)],
        &[|to| to.signed(1), |to| to.unsigned(1), |to| to.int(1)],
        &[|to| to.unsigned(1 << 63), |to| to.int(1 << 63)],
        &[|to| to.int(1 << 70)],
        &[|to| to.float(1.0)],
        &[|to| to.float(-0.0)],
        &[|to| to.float(0.0)],
        &[|to| to.float(f64::NAN)],
        &[|to| to.single(1.0)],
        &[|to| to.str("ab"), |to| to.made_str("ab")],
        &[|to| to.bytes(b"ab"), |to| to.made_bytes(b"ab")],
        &[|to| to.named("a", 1)],
        &[|to| to.path("ab")],
        &[|to| to.undecoded(None, b"ab")],
        &[|to| to.undecoded(Some("a"), b"ab")],
    ];
    let made = |make: &Make| {
        let mut to = Builder::default();
        // What was made before moves the places of what is kept.
        let list = to.list();
        to.made_str("other");
        make(&mut to);
        to.close(list, 2);
        to.finish()
    };
    let mut plain = Builder::default();
    let list = plain.list();
    plain.str("other");
    plain.null();
    plain.close(list, 2);
    assert_eq!(plain.finish(), made(&same[0][0]));
    for (index, one) in same.iter().enumerate() {
        for (there, other) in same.iter().enumerate() {
            for (a, b) in one.iter().flat_map(|a| other.iter().map(move |b| (a, b))) {
                assert_eq!(made(a) == made(b), index == there, "{:?}", made(a));
            }
        }
    }
    // What holds them.
    let holding = |map: bool, counts: &[usize]| {
        let mut to = Builder::default();
        let whole = to.list();
        for &count in counts {
            let held = if map { to.map() } else { to.list() };
            for _ in 0..count {
                to.str("a");
                if map {
                    to.null();
                }
            }
            to.close(held, count);
        }
        to.close(whole, counts.len());
        to.finish()
    };
    assert_eq!(holding(true, &[1, 2]), holding(true, &[1, 2]));
    assert_ne!(holding(true, &[1, 2]), holding(true, &[2, 1]));
    assert_ne!(holding(true, &[]), holding(true, &[0]));
    assert_ne!(holding(true, &[0]), holding(false, &[0]));
    let (one, other) = (holding(false, &[1, 2]), holding(false, &[1, 1]));
    let kinds = |contents: &Contents| {
        let list = contents.root().as_list().unwrap();
        let first = list.clone().next().unwrap();
        (
            list == other.root().as_list().unwrap(),
            first == other.root().nth(0).unwrap(),
        )
    };
    assert_eq!((kinds(&one), kinds(&other)), ((false, true), (true, true)));
}

#[test]
fn values_may_nest_as_deep_as_there_are_bytes() {
    let nested = |depth: usize| {
        let mut to = Builder::default();
        let open: Vec<_> = (0..depth)
            .map(|at| match at % 2 {
                0 => to.list(),
                _ => {
                    let map = to.map();
                    to.str("a");
                    map
                }
            })
            .collect();
        to.null();
        open.into_iter().rev().for_each(|one| to.close(one, 1));
        to.finish()
    };
    let deep = nested(200_000);
    assert_eq!(deep, nested(200_000));
    assert_ne!(deep, nested(200_002));
    assert_eq!(nested(4).to_string(), r#"[{"a":[{"a":null}]}]"#);
    assert_eq!(deep.to_string().len(), 100_000 * 8 + 4);
    assert_eq!(format!("{deep:?}"), deep.to_string());
    let found = Found::from(deep.root());
    assert_eq!(found.nested(), 200_000);
    assert_eq!(found.to_string(), deep.to_string());
}
