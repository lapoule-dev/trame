//! What `-layers` says of a field in the model, what is refused of it, and
//! the keys that are nearly one of trame's own or stand where none is read.

use trame_core::expr::Expr;
use trame_core::model::{
    Alphabet, Attr, Codec, Extent, Knob, Layer, Level, Setting, Size, Switch, What,
};
use trame_ksy::check::check_alone;
use trame_ksy::import::import;
use trame_ksy::layers::{CODECS, KNOBS, SYNTAXES};
use trame_testing::tables::table;

/// A description whose only field has these keys.
fn field(keys: &str) -> String {
    format!("meta: {{id: t, encoding: ASCII}}\nseq: [{{id: a, {keys}}}]\ntypes: {{u: {{}}}}\n")
}

#[track_caller]
fn attr(keys: &str) -> Attr {
    let source = field(keys);
    let ty = import(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    ty.seq[0].clone()
}

/// The construct that is refused and its line, or `read`.
fn refused(source: &str) -> String {
    import(source).map_or_else(
        |error| format!("{}: {}", error.line, error.construct),
        |_| "read".into(),
    )
}

#[test]
fn a_layer_is_a_name_or_a_name_with_what_its_encoder_was_told() {
    let layers = |said: &str| attr(&format!("size-eos: true, -layers: {said}")).layers;
    for (name, codec) in CODECS {
        let expected = [Layer::new(codec, Level::Frozen)];
        assert_eq!(layers(&format!("[{name}]")), expected, "{name}");
        assert_eq!(layers(&format!("[{{codec: {name}}}]")), expected, "{name}");
    }
    // A syntax is kept as its tree, whichever way it is said. A choice is not
    // one of trees: one that has a syntax is refused, whatever its level.
    for (name, codec) in SYNTAXES {
        let expected = [Layer::new(codec, Level::Tree)];
        assert_eq!(layers(&format!("[{name}]")), expected, "{name}");
        assert_eq!(layers(&format!("[{{codec: {name}}}]")), expected, "{name}");
        let choice = format!("{{switch-on: k, cases: {{0: {name}}}}}");
        for said in [format!("[{choice}]"), format!("[{{codec: {choice}}}]")] {
            assert_eq!(layers(&said)[0].level, Level::Frozen, "{said}");
        }
    }
    let base64 = Codec::Base64(Alphabet::Standard);
    let set = |knob, value| Setting {
        knob,
        value: Some(value),
    };
    for (name, knob) in KNOBS {
        let expected = Level::Exact(vec![set(knob, Expr::Name("n".into()))]);
        let found = layers(&format!("[{{codec: gzip, {name}: n}}]"));
        assert_eq!(found, [Layer::new(Codec::Gzip, expected)], "{name}");
    }
    // The outer one first, with its settings in their order.
    let settings = vec![
        set(Knob::Padding, Expr::Bool(false)),
        set(Knob::LineWidth, Expr::Int(76)),
    ];
    assert_eq!(
        layers("[{padding: false, codec: base64, line-width: 76}, gzip]"),
        [
            Layer::new(base64, Level::Exact(settings)),
            Layer::new(Codec::Gzip, Level::Frozen)
        ]
    );
}

/// As a type is, by `switch-on` and `cases`. `none` is no layer.
#[test]
fn a_codec_is_chosen_by_a_value() {
    let layers = |said: &str| attr(&format!("size-eos: true, -layers: {said}")).layers;
    let choice = |cases: &[(Option<Expr>, Option<Codec>)]| Switch {
        on: Expr::Name("k".into()),
        cases: cases.to_vec(),
    };
    let cases = [
        (Some(Expr::Int(0)), None),
        (Some(Expr::Str("s".into())), Some(Codec::Snappy)),
        (Some(Expr::Name("k".into())), Some(Codec::Hex)),
        (None, Some(Codec::Gzip)),
    ];
    let said = "{switch-on: k, cases: {0: none, '\"s\"': snappy, _on: hex, _: gzip}}";
    let frozen = Layer::new(choice(&cases), Level::Frozen);
    assert_eq!(layers(&format!("[{said}]")), std::slice::from_ref(&frozen));
    assert_eq!(layers(&format!("[{{codec: {said}}}]")), [frozen]);
    let effort = Setting {
        knob: Knob::Effort,
        value: Some(Expr::Int(9)),
    };
    let exact = Layer::new(choice(&cases), Level::Exact(vec![effort]));
    assert_eq!(layers(&format!("[{{codec: {said}, effort: 9}}]")), [exact]);
}

/// The size, the terminator and the padding are those of the bytes in the
/// file, with what a field without layers has none for.
#[test]
fn what_is_under_a_layer_has_an_extent() {
    let sized = |attr: &Attr| matches!(&attr.extent, Some(Extent::Sized { size, .. }) if *size == Size::Bytes(Expr::Int(4)));
    for keys in ["type: u1", "type: f4be", "contents: ab", "type: strz"] {
        let attr = attr(&format!("size: 4, -layers: [hex], {keys}"));
        assert!(sized(&attr), "{keys}: {attr:?}");
    }
    let what = |keys: &str| attr(&format!("terminator: 1, -layers: [hex], {keys}"));
    assert!(matches!(
        what("type: strz").what,
        What::Str {
            zero_ended: true,
            ..
        }
    ));
    assert!(matches!(
        what("type: u1").extent,
        Some(Extent::Terminated(_))
    ));
    assert_eq!(what("contents: ab").what, What::Magic(b"ab".to_vec()));
}

#[test]
fn what_is_said_wrong_is_refused_with_its_line() {
    table(
        "
        # A list, and not an empty one, of names that are known.
        -layers: gzip => 2: layers/not a list
        -layers: [] => 2: layers/not a list
        -layers: {codec: gzip} => 2: layers/not a list
        -layers: [gz] => 2: layers/codec
        # No layer is one that is not written.
        -layers: [none] => 2: layers/codec
        -layers: [{switch-on: k}] => read
        -layers: [{cases: {0: none}}] => 2: unknown key/layers: cases
        -layers: [{codec: {cases: {0: none}}}] => 2: layers/switch-on
        -layers: [{switch-on: k, cases: {0: gz}}] => 2: layers/codec
        -layers: [{switch-on: k, cases: {0: none}, effort: 9}] => 2: unknown key/switch: effort
        -layers: [[gzip]] => 2: layers/codec
        -layers: [{padding: true}] => 2: layers/codec
        -layers: [{codec: gzip, level: 9}] => 2: unknown key/layers: level
        -layers: [{codec: gzip, effort: 1 +}] => 2: layers/setting
        ",
        |cells| refused(&field(&format!("size: 4, {}", cells[0]))),
    );
    table(
        "
        -layers: [gzip] => 2: layers/with no size
        -layers: [gzip], type: u => 2: layers/with no size
        -layers: [gzip], type: u1 => 2: layers/with no size
        -layers: [gzip], type: strz => 2: layers/with no size
        -layers: [gzip], contents: ab => 2: layers/with no size
        -layers: [gzip], type: strz, size: 4, include: true => 2: layers/no terminator
        -layers: [gzip], type: strz, size: 4, terminator: 0, include: true => read
        ",
        |cells| refused(&field(cells[0])),
    );
}

/// What each codec is told is looked at with the relations, before any file
/// is read.
#[test]
fn a_setting_that_its_codec_does_not_take_is_told() {
    table(
        "
        gzip, effort: 9 => fine
        gzip, effort: 10 => /seq/0/-layers/0: `effort` has no such value
        gzip, padding: true => /seq/0/-layers/0: this codec is not told `padding`
        snappy, effort: 1 => /seq/0/-layers/0: this codec is not told `effort`
        {switch-on: 1, cases: {1: gzip, 2: none}}, effort: 9 => fine
        {switch-on: nil, cases: {1: gzip}} => /seq/0/-layers/0: `nil` is no field, parameter or instance of the type `t`
        {switch-on: 1, cases: {1: gzip, '\"a\"': none}} => /seq/0/-layers/0: a whole number is not compared with a string
        ",
        |cells| {
            let source = field(&format!("size: 4, -layers: [{{codec: {}}}]", cells[0]));
            check_alone(&source).map_or_else(|error| error.msg, |_| "fine".into())
        },
    );
}

/// A key that starts with `-` is a note of someone else, and is passed over.
/// One that was meant for trame would be lost that way.
#[test]
fn a_key_that_is_nearly_ours_or_misplaced_is_refused() {
    table(
        "
        # On a field that is read, and on nothing else.
        seq: [{id: a, size: 1, -layers: [hex]}] => read
        instances: {a: {pos: 0, size: 1, -layers: [hex]}} => read
        instances: {a: {value: 1, -layers: [hex]}} => 1: instance/value with -layers
        -layers: [hex] => 1: misplaced key/-layers
        -relation: {len: a} => 1: misplaced key/-relation
        types: {u: {-layers: [hex]}} => 1: misplaced key/-layers
        params: [{id: p, type: u1, -layers: [hex]}] => 1: misplaced key/-layers
        enums: {e: {0: {id: x, -layers: [hex]}}} => 1: misplaced key/-layers
        seq: [{id: a, type: {switch-on: 1, cases: {1: u1}, -layers: [hex]}}] => 1: misplaced key/-layers
        seq: [{id: a, type: u1, valid: {min: 1, -layers: [hex]}}] => 1: misplaced key/-layers
        # One letter away.
        seq: [{id: a, size: 1, -layer: [hex]}] => 1: unknown key/-layer
        seq: [{id: a, size: 1, -Layers: [hex]}] => 1: unknown key/-Layers
        seq: [{id: a, type: u1, -relations: {len: a}}] => 1: unknown key/-relations
        types: {u: {-layer: [hex]}} => 1: unknown key/-layer
        # The notes of others.
        seq: [{id: a, size: 1, -orig-id: x, -webide-representation: y, -players: 2}] => read
        -affected-by: 12, types: {u: {-orig-id: x}} => read
        ",
        |cells| refused(&format!("{{meta: {{id: t, -orig-id: x}}, {}}}", cells[0])),
    );
    for name in ["-layers", "-layer"] {
        let source = format!("meta: {{id: t, {name}: [hex]}}\n");
        assert_ne!(refused(&source), "read", "{name}");
    }
}
