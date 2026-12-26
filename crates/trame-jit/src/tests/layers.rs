//! A layer in machine code, against the reference engine.

use super::*;
use trame_core::plan::NO_LAYER;

/// The bytes of a view, but for one that says which codec they are in.
fn layer() -> Plan {
    let number = keep(Prim::from_name("s1").unwrap(), 0);
    let layer = Decoder::Layer(slot(0));
    one(1, seq([number, decode(layer, field(0, skip(Num::Left)))]))
}

/// The decoded bytes, the same by both engines.
fn stream(input: &[u8]) -> Option<Vec<u8>> {
    let mut streams = same(&layer(), input).unwrap()?.streams;
    assert_eq!(streams.len(), 1);
    streams.pop().map(|stream| stream.bytes)
}

#[test]
fn the_number_of_a_layer_is_worked_out_by_the_run() {
    let packed = |codec, text: &[u8]| {
        let (settings, mut one) = (trame_codec::Settings::default(), Vec::new());
        trame_codec::encode(codec, text, &settings, &mut one).unwrap();
        one
    };
    for codec in Codec::ALL {
        let input = [&[codec as u8], &packed(codec, b"warp")[..]].concat();
        assert_eq!(stream(&input), Some(b"warp".to_vec()), "{codec:?}");
        // One that is written in the plan is that one.
        let fixed = decode(Decoder::Layer(num(codec as i64)), field(0, skip(Num::Left)));
        let found = same(&one(0, fixed), &input[1..]).unwrap().unwrap();
        assert_eq!(found.streams[0].bytes, b"warp", "{codec:?}");
    }
    assert_eq!(stream(&[NO_LAYER as u8, 1, 2]), Some(vec![1, 2]));
    for number in [Codec::ALL.len() as i8, i8::MAX, -2, i8::MIN] {
        assert_eq!(stream(&[number as u8, 1, 2]), None, "{number}");
    }
    let gzip = Codec::Gzip as u8;
    let two = [packed(Codec::Gzip, b"warp"), packed(Codec::Gzip, b"weft")].concat();
    assert_eq!(
        stream(&[&[gzip], &two[..]].concat()),
        Some(b"warpweft".to_vec())
    );
    assert_eq!(stream(&[&[gzip], &two[..], &[0]].concat()), None);
}
