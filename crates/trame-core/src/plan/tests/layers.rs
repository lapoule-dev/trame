//! All the bytes of a view through the codec of a number, or as they stand:
//! [`Decoder::Layer`].

use super::*;

/// The bytes of a view, but for one that says which codec they are in.
fn layer() -> Plan {
    let number = keep(Prim::from_name("s1").unwrap(), 0);
    let layer = Decoder::Layer(slot(0));
    let body = seq([number, decode(layer, field(A, skip(Num::Left)))]);
    rules(vec![(0, 1, body)])
}

/// `text` in a codec, after the number of that codec.
fn packed(codec: Codec, texts: &[&[u8]]) -> Vec<u8> {
    let mut all = vec![codec as u8];
    for text in texts {
        let (settings, mut one) = (trame_codec::Settings::default(), Vec::new());
        trame_codec::encode(codec, text, &settings, &mut one).unwrap();
        all.extend(one);
    }
    all
}

fn stream(input: &[u8]) -> Option<Vec<u8>> {
    let parsed = run(&layer(), input).unwrap()?;
    let [stream] = &parsed.streams[..] else {
        panic!("{:?}", parsed.streams)
    };
    assert_eq!(stream.read, 1..input.len() as u64);
    Some(stream.bytes.clone())
}

#[test]
fn a_layer_is_the_codec_of_its_number_or_none() {
    for codec in Codec::ALL {
        let input = packed(codec, &[b"warp"]);
        assert_eq!(stream(&input), Some(b"warp".to_vec()), "{codec:?}");
    }
    let none = NO_LAYER as i8 as u8;
    assert_eq!(stream(&[none, 1, 2]), Some(vec![1, 2]));
    assert_eq!(stream(&[none]), Some(vec![]));
    for number in [Codec::ALL.len() as i8, i8::MAX, -2, i8::MIN] {
        let reason = Reason::Undecoded(Undecoded::NoCodec(number.into()));
        assert_eq!(why(&layer(), &[number as u8, 1, 2]), (1, reason));
    }
}

/// What a codec reads alone ([`Decoder::Codec`]) stops at the end of a
/// stream. A layer has no byte that is in none.
#[test]
fn a_layer_takes_all_the_bytes_of_its_view() {
    let two: [&[u8]; 2] = [b"warp", b"weft"];
    let whole = Some(b"warpweft".to_vec());
    assert_eq!(stream(&packed(Codec::Gzip, &two)), whole);
    let after = |input: &[u8]| match why(&layer(), input) {
        (1, Reason::Undecoded(Undecoded::Codec(error))) => (error.wrong, error.at),
        other => panic!("{other:?}"),
    };
    let end = packed(Codec::Zlib, &two[..1]).len() - 1;
    let after_end = (trame_codec::Wrong::After, end);
    assert_eq!(after(&packed(Codec::Zlib, &two)), after_end);
}

/// One for the rule and one for the stream, one for each sixteen bytes read
/// and written, and one for each member after the first.
#[test]
fn members_cost_a_step_each() {
    let nothing: [&[u8]; 5] = [b""; 5];
    let one = packed(Codec::Gzip, &nothing[..1]).len() as u64 - 1;
    for count in 1..=nothing.len() {
        let input = packed(Codec::Gzip, &nothing[..count]);
        let count = count as u64;
        assert_eq!(steps(&layer(), &input), 2 + count * one / 16 + count - 1);
        let most = 2 + count * one / 16 + count - 2;
        let short = run_bounded(&layer(), &input, most).0;
        assert_eq!(short, Err(Error::TooManySteps { most }), "{count}");
    }
    let copied = steps(
        &layer(),
        &[[NO_LAYER as u8; 1].as_slice(), &[7; 40]].concat(),
    );
    assert_eq!(copied, 2 + 2 + 2);
}
