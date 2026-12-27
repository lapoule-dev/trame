use trame_codec::{Codec, Settings};

use super::{Coded, MORE, TIMES};
use crate::expr::{Expr, Value, parse};
use crate::model::{self, Coding, Knob, Layer, Level, Setting, Switch};

const CONTENT: &[u8] = b"warp and weft, warp and weft, warp and weft";

/// What an expression is worth in these tests: a number is itself, and a
/// name is what `named` says of it.
fn worth<'a>(named: &'a [(&'a str, Value)]) -> impl Fn(&Expr) -> Option<Value> + 'a {
    move |expr: &Expr| match expr {
        Expr::Int(number) => Some(Value::Int(*number)),
        Expr::Bool(flag) => Some(Value::Bool(*flag)),
        Expr::Str(text) => Some(Value::Str(text.clone())),
        Expr::Name(name) => {
            let found = named.iter().find(|(known, _)| *known == name.as_str());
            found.map(|(_, value)| value.clone())
        }
        _ => None,
    }
}

fn coded(layer: &Layer) -> Coded {
    Coded::of(layer, &worth(&[])).unwrap()
}

fn written(codec: Codec, content: &[u8], settings: &Settings<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    trame_codec::encode(codec, content, settings, &mut out).unwrap();
    out
}

fn stated(knob: Knob, value: &str) -> Setting {
    Setting {
        knob,
        value: Some(parse(value).unwrap()),
    }
}

fn recorded(knob: Knob) -> Setting {
    Setting { knob, value: None }
}

/// A codec that the value of `codec` chooses.
fn chosen(cases: &[(Option<i128>, Option<model::Codec>)]) -> Coding {
    let case = |(key, codec): &(Option<i128>, Option<model::Codec>)| (key.map(Expr::Int), *codec);
    Coding::Switch(Switch {
        on: parse("codec").unwrap(),
        cases: cases.iter().map(case).collect(),
    })
}

#[test]
fn what_is_as_it_was_is_not_encoded_at_any_level() {
    let effort = Settings {
        effort: Some(9),
        ..Settings::default()
    };
    let read = written(Codec::Zlib, CONTENT, &effort);
    let levels = [
        Level::Frozen,
        Level::Tree,
        Level::Exact(vec![stated(Knob::Effort, "1")]),
        Level::Exact(vec![recorded(Knob::Effort)]),
    ];
    for level in levels {
        let layer = Layer::new(model::Codec::Zlib, level);
        assert_eq!(coded(&layer).encode(&read, CONTENT, None), Ok(None));
    }
}

#[test]
fn what_changed_is_encoded_as_its_level_says() {
    let other = b"weft and warp";
    let with = |effort: i32| Settings {
        effort: Some(effort),
        ..Settings::default()
    };
    let read = written(Codec::Zlib, CONTENT, &with(9));
    let by_default = written(Codec::Zlib, other, &Settings::default());
    assert_ne!(by_default, written(Codec::Zlib, other, &with(9)));
    assert_ne!(by_default, written(Codec::Zlib, other, &with(1)));
    // What each level uses, and whether it gives the bytes of the file back
    // for what it held.
    let levels = [
        (Level::Frozen, None, false),
        // A tree of bytes is not one that a description can say: it is as
        // frozen.
        (Level::Tree, None, false),
        (Level::Exact(vec![stated(Knob::Effort, "9")]), Some(9), true),
        (
            Level::Exact(vec![stated(Knob::Effort, "1")]),
            Some(1),
            false,
        ),
        (Level::Exact(vec![recorded(Knob::Effort)]), Some(9), true),
    ];
    for (level, effort, is_as_read) in levels {
        let layer = Layer::new(model::Codec::Zlib, level.clone());
        let coded = coded(&layer);
        let settings = effort.map_or(Settings::default(), with);
        let wanted = written(Codec::Zlib, other, &settings);
        let encoded = coded.encode(&read, CONTENT, Some(other));
        assert_eq!(encoded, Ok(Some(wanted)), "{level:?}");
        assert_eq!(coded.is_as_read(&read, CONTENT), is_as_read, "{level:?}");
    }
}

#[test]
fn nothing_that_was_read_is_encoded_as_stated() {
    let upper = Level::Exact(vec![stated(Knob::Upper, "true")]);
    let layer = Layer::new(model::Codec::Hex, upper);
    let encoded = coded(&layer).encode(&[], &[], Some(b"\xab"));
    assert_eq!(encoded, Ok(Some(b"AB".to_vec())));
}

#[test]
fn the_first_case_that_is_equal_chooses_the_codec() {
    let (zlib, hex) = (model::Codec::Zlib, model::Codec::Hex);
    let coding = chosen(&[
        (Some(1), Some(zlib)),
        (Some(2), None),
        (None, Some(hex)),
        (Some(1), Some(hex)),
        (Some(3), Some(zlib)),
    ]);
    let layer = Layer::new(coding, Level::Frozen);
    let of = |codec: i128| {
        let named = [("codec", Value::Int(codec))];
        let coded = Coded::of(&layer, &worth(&named)).unwrap();
        coded.encode(&[], &[], Some(b"\xab")).unwrap().unwrap()
    };
    assert_eq!(of(1), written(Codec::Zlib, b"\xab", &Settings::default()));
    // No layer: the bytes stand as they are.
    assert_eq!(of(2), b"\xab");
    // A case that comes after the one for any other is still looked at.
    assert_eq!(of(3), written(Codec::Zlib, b"\xab", &Settings::default()));
    assert_eq!(of(4), b"ab");
}

#[test]
fn a_value_that_is_no_case_is_wrong_and_one_that_is_not_known_is_not() {
    let coding = chosen(&[(Some(1), Some(model::Codec::Zlib))]);
    let layer = Layer::new(coding, Level::Frozen);
    let named = [("codec", Value::Int(2))];
    let no_case = Coded::of(&layer, &worth(&named)).unwrap_err();
    assert!(no_case.is_wrong);
    assert_eq!(
        no_case.why,
        "the value that chooses the codec of its layer is no case of it"
    );
    let unknown = Coded::of(&layer, &worth(&[])).unwrap_err();
    assert!(!unknown.is_wrong);
    assert_eq!(
        unknown.why,
        "what chooses the codec of its layer cannot be worked out"
    );
}

#[test]
fn bytes_that_the_codec_now_chosen_does_not_decode_are_encoded_by_it() {
    let coding = chosen(&[(Some(0), None), (Some(1), Some(model::Codec::Hex))]);
    let layer = Layer::new(coding, Level::Frozen);
    let of = |codec: i128| {
        let named = [("codec", Value::Int(codec))];
        Coded::of(&layer, &worth(&named)).unwrap()
    };
    // The file had the bytes as they are, and nothing under them changed.
    assert_eq!(of(0).encode(b"\xab\xcd", b"\xab\xcd", None), Ok(None));
    let encoded = of(1).encode(b"\xab\xcd", b"\xab\xcd", None);
    assert_eq!(encoded, Ok(Some(b"abcd".to_vec())));
    // And the other way.
    assert_eq!(of(1).encode(b"abcd", b"\xab\xcd", None), Ok(None));
    let encoded = of(0).encode(b"abcd", b"\xab\xcd", None);
    assert_eq!(encoded, Ok(Some(b"\xab\xcd".to_vec())));
}

#[test]
fn the_settings_of_a_codec_that_is_chosen_are_for_those_that_take_them() {
    let cases = [
        (Some(1), Some(model::Codec::Zlib)),
        (Some(2), Some(model::Codec::Snappy)),
        (Some(3), Some(model::Codec::Hex)),
    ];
    let settings = vec![stated(Knob::Effort, "1"), stated(Knob::Upper, "true")];
    let layer = Layer::new(chosen(&cases), Level::Exact(settings));
    let of = |codec: i128| {
        let named = [("codec", Value::Int(codec))];
        let coded = Coded::of(&layer, &worth(&named)).unwrap();
        coded.encode(&[], &[], Some(CONTENT)).unwrap().unwrap()
    };
    let effort = Settings {
        effort: Some(1),
        ..Settings::default()
    };
    assert_eq!(of(1), written(Codec::Zlib, CONTENT, &effort));
    assert_eq!(of(2), written(Codec::Snappy, CONTENT, &Settings::default()));
    let upper = Settings {
        upper: Some(true),
        ..Settings::default()
    };
    assert_eq!(of(3), written(Codec::Hex, CONTENT, &upper));
    // A codec that is not chosen is told all that is stated, and says so.
    let settings = vec![stated(Knob::Effort, "1")];
    let layer = Layer::new(model::Codec::Snappy, Level::Exact(settings));
    let refused = coded(&layer).encode(&[], &[], Some(CONTENT));
    let why = "its layer is not encoded: this encoder has no setting Effort";
    assert_eq!(refused, Err(why.to_string()));
}

#[test]
fn a_setting_is_a_value_of_its_kind_or_the_layer_is_not_encoded() {
    let of = |codec: model::Codec, knob: Knob, value: Value| {
        let settings = vec![stated(knob, "said")];
        let layer = Layer::new(codec, Level::Exact(settings));
        let named = [("said", value)];
        Coded::of(&layer, &worth(&named)).map_err(|no| (no.why, no.is_wrong))
    };
    let (zlib, hex) = (model::Codec::Zlib, model::Codec::Hex);
    let no = |why: &str| Err((format!("a setting of its layer is not one: {why}"), false));
    let text = || Value::Str("9".into());
    assert_eq!(
        of(zlib, Knob::Effort, text()),
        no("Effort is a small number")
    );
    let great = Value::Int(1 << 40);
    assert_eq!(
        of(zlib, Knob::Window, great),
        no("Window is a small number")
    );
    assert_eq!(
        of(zlib, Knob::Memory, text()),
        no("Memory is a small number")
    );
    assert_eq!(
        of(zlib, Knob::Strategy, text()),
        no("Strategy is a small number")
    );
    assert_eq!(
        of(hex, Knob::Upper, Value::Int(1)),
        no("Upper is true or false")
    );
    let padding = of(
        model::Codec::Base64(model::Alphabet::Standard),
        Knob::Padding,
        text(),
    );
    assert_eq!(padding, no("Padding is true or false"));
    let width = of(hex, Knob::LineWidth, Value::Int(-1));
    assert_eq!(width, no("LineWidth is a number of characters"));
    assert_eq!(
        of(hex, Knob::LineEnd, Value::Int(10)),
        no("LineEnd is bytes")
    );
    let bytes = Value::Array(vec![Value::Int(10), Value::Int(256)]);
    assert_eq!(of(hex, Knob::LineEnd, bytes), no("LineEnd is bytes"));
    // What cannot be worked out is said by its name.
    let settings = vec![stated(Knob::Effort, "said")];
    let layer = Layer::new(zlib, Level::Exact(settings));
    let unknown = Coded::of(&layer, &worth(&[])).unwrap_err();
    let why = "Effort, a setting of its layer, cannot be worked out";
    assert_eq!((unknown.why.as_str(), unknown.is_wrong), (why, false));
}

#[test]
fn each_setting_is_told_to_the_encoder() {
    let hex = |settings: Vec<Setting>, named: &[(&str, Value)]| {
        let layer = Layer::new(model::Codec::Hex, Level::Exact(settings));
        let coded = Coded::of(&layer, &worth(named)).unwrap();
        let encoded = coded.encode(&[], &[], Some(b"\xab\xcd\xef"));
        encoded.unwrap().unwrap()
    };
    let lines = vec![stated(Knob::LineWidth, "2"), stated(Knob::LineEnd, "end")];
    for end in [
        Value::Str("\r\n".into()),
        Value::Bytes(b"\r\n".to_vec()),
        Value::Array(vec![Value::Int(13), Value::Int(10)]),
    ] {
        assert_eq!(hex(lines.clone(), &[("end", end)]), b"ab\r\ncd\r\nef");
    }
    let base64 = |settings: Vec<Setting>| {
        let codec = model::Codec::Base64(model::Alphabet::Standard);
        let layer = Layer::new(codec, Level::Exact(settings));
        coded(&layer)
            .encode(&[], &[], Some(b"\xab"))
            .unwrap()
            .unwrap()
    };
    assert_eq!(base64(vec![stated(Knob::Padding, "false")]), b"qw");
    assert_eq!(base64(vec![stated(Knob::Padding, "true")]), b"qw==");
    // Enough for each setting to be seen in what is written.
    let row = |n: usize| format!("{n:05} the shuttle carries thread {}\n", n * n % 13);
    let rows = (0..400).map(row).collect::<String>().into_bytes();
    let zlib = |settings: Vec<Setting>| {
        let layer = Layer::new(model::Codec::Zlib, Level::Exact(settings));
        let encoded = coded(&layer).encode(&[], &[], Some(&rows));
        encoded.unwrap().unwrap()
    };
    let told = [
        (
            stated(Knob::Window, "9"),
            Settings {
                window: Some(9),
                ..Settings::default()
            },
        ),
        (
            stated(Knob::Memory, "1"),
            Settings {
                memory: Some(1),
                ..Settings::default()
            },
        ),
        (
            stated(Knob::Strategy, "2"),
            Settings {
                strategy: Some(2),
                ..Settings::default()
            },
        ),
    ];
    let by_default = written(Codec::Zlib, &rows, &Settings::default());
    for (setting, settings) in told {
        let wanted = written(Codec::Zlib, &rows, &settings);
        assert_ne!(wanted, by_default, "{setting:?}");
        assert_eq!(zlib(vec![setting]), wanted);
    }
}

#[test]
fn a_layer_writes_no_more_than_its_bound() {
    let lines = |end: usize| {
        let end = Value::Bytes(vec![b'\n'; end]);
        let settings = vec![stated(Knob::LineWidth, "1"), stated(Knob::LineEnd, "end")];
        let layer = Layer::new(model::Codec::Hex, Level::Exact(settings));
        let named = [("end", end)];
        Coded::of(&layer, &worth(&named)).unwrap()
    };
    // Two digits for a byte, and a line end after each.
    let content = vec![0xab; 4096];
    let room = content.len() * TIMES + MORE;
    assert!(content.len() * 2 * 8 <= room && content.len() * 2 * 9 > room);
    let within = lines(7).encode(&[], &[], Some(&content)).unwrap().unwrap();
    assert_eq!(within.len(), content.len() * 2 * 8 - 7);
    let refused = lines(8).encode(&[], &[], Some(&content)).unwrap_err();
    assert_eq!(
        refused,
        format!(
            "its layer would write more than {room} bytes for the 4096 that it holds: \
             a layer writes {TIMES} for one at most, and {MORE}"
        )
    );
    // What it holds is few bytes: the bound is not less than what is free.
    let few = lines(400).encode(&[], &[], Some(b"\xab")).unwrap().unwrap();
    assert_eq!(few.len(), 402);
    let refused = lines(MORE).encode(&[], &[], Some(b"\xab"));
    assert!(refused.is_err());
}

#[test]
fn what_is_kept_beside_the_values_is_kept_by_its_codec() {
    let of = |codec: model::Codec| coded(&Layer::new(codec, Level::Frozen));
    let (zlib, gzip) = (of(model::Codec::Zlib), of(model::Codec::Gzip));
    assert_eq!(zlib.key(CONTENT), zlib.key(CONTENT));
    assert_ne!(zlib.key(CONTENT), gzip.key(CONTENT));
    assert_ne!(zlib.key(CONTENT), zlib.key(b"weft"));
    assert_ne!(zlib.key(CONTENT), crate::hash::Hash::of(CONTENT));
}
