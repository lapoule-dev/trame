//! `decode_all`: members and frames one after the other, to the last byte.

mod common;

use common::{bytes, data, encoded, in_time};
use trame_codec::{Codec, Error, Settings, Wrong, decode_all};
use trame_testing::drawn::drawn;
use trame_testing::tag;

/// How many streams there are and the data, or what is wrong and where.
/// Nothing is left in the buffer after an error.
fn all(codec: Codec, input: &[u8], max: usize) -> Result<(usize, Vec<u8>), (Wrong, usize)> {
    let input = input.to_vec();
    in_time(move || {
        let mut out = b"what was there before".to_vec();
        let streams = decode_all(codec, &input, max, &mut out);
        assert!(out.len() <= max && (streams.is_ok() || out.is_empty()));
        let streams = streams.map_err(|Error { wrong, at }| (wrong, at))?;
        Ok((streams, out))
    })
}

fn packed(codec: Codec, text: &[u8]) -> Vec<u8> {
    encoded(codec, text, &Settings::default())
}

#[test]
fn what_follows_a_stream_is_another_one_or_is_wrong() {
    for codec in Codec::ALL {
        let one = packed(codec, b"warp");
        let two = [&one[..], &packed(codec, b"weft")].concat();
        let end = one.len();
        assert_eq!(all(codec, &one, 4), Ok((1, b"warp".to_vec())), "{codec:?}");
        let (both, more) = match codec {
            Codec::Gzip | Codec::Lz4 | Codec::Zstd => (
                Ok((2, b"warpweft".to_vec())),
                Some((Wrong::Truncated, end + 1)),
            ),
            Codec::Zlib | Codec::Deflate => (Err((Wrong::After, end)), Some((Wrong::After, end))),
            // These have no end of their own: the input is one text, or one
            // block, and is right or wrong as that.
            _ => continue,
        };
        assert_eq!(all(codec, &two, 8), both, "{codec:?}");
        let cut = [&one[..], &one[..1]].concat();
        assert_eq!(all(codec, &cut, 8).err(), more, "{codec:?}");
    }
}

#[test]
fn an_error_is_placed_from_the_start_of_the_input() {
    let member = data("gzip-name.bin");
    let len = member.len();
    let bad = |at: usize| {
        let mut two = [&member[..], &member].concat();
        two[len + at] ^= 0x55;
        all(Codec::Gzip, &two, 1 << 20)
    };
    // The bytes that start a member, and the checksum that ends it.
    assert_eq!(bad(0), Err((Wrong::Header, len)));
    assert_eq!(bad(len - 8), Err((Wrong::Checksum, 2 * len - 8)));
    // Zeros after the last member are no member.
    let padded = [&member[..], &[0; 40]].concat();
    assert_eq!(
        all(Codec::Gzip, &padded, 1 << 20),
        Err((Wrong::Header, len))
    );
}

#[test]
fn an_input_of_no_byte_is_a_text_of_none_and_no_stream() {
    for codec in Codec::ALL {
        let expected = match codec {
            Codec::Base64 | Codec::Base64Url | Codec::Hex => Ok((1, Vec::new())),
            _ => Err(Wrong::Truncated),
        };
        let found = all(codec, b"", 8).map_err(|(wrong, _)| wrong);
        assert_eq!(found, expected, "{codec:?}");
    }
}

/// The bound is that of all the streams together.
#[tag(drawn)]
#[test]
fn a_series_holds_what_each_of_its_streams_does() {
    drawn(60, 40, |c| {
        let codec = c.pick(&[Codec::Gzip, Codec::Lz4, Codec::Zstd]);
        let texts: Vec<Vec<u8>> = (0..1 + c.below(4)).map(|_| bytes(c, 3000)).collect();
        let input: Vec<u8> = texts.iter().flat_map(|text| packed(codec, text)).collect();
        let whole = texts.concat();
        let found = all(codec, &input, whole.len());
        assert_eq!(found, Ok((texts.len(), whole.clone())), "{codec:?}");
        if let Some(less) = whole.len().checked_sub(1) {
            let wrong = all(codec, &input, less).unwrap_err().0;
            assert_eq!(wrong, Wrong::TooMuch, "{codec:?} {texts:?}");
        }
    });
}
