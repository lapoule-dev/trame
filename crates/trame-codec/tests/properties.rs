//! What holds for any input, over random ones from fixed seeds.

mod common;
#[path = "../benches/own/mod.rs"]
mod own;

use base64::Engine;
use common::{Rng, decoded, encoded};
use trame_codec::{Codec, Settings};

fn settings(rng: &mut Rng, codec: Codec) -> Settings<'static> {
    let mut settings = Settings::default();
    match codec {
        Codec::Base64 | Codec::Base64Url | Codec::Hex => {
            settings.line_width = Some([0, 1, 3, 4, 64, 76, 101][rng.below(7)]);
            settings.line_end = Some([&b"\n"[..], b"\r\n", b"\r", b"\n\n"][rng.below(4)]);
            match codec {
                Codec::Hex => settings.upper = Some(rng.below(2) == 0),
                _ => settings.padding = Some(rng.below(2) == 0),
            }
        }
        Codec::Zlib | Codec::Gzip | Codec::Deflate => {
            settings.effort = Some(rng.below(10) as i32);
            settings.window = Some(9 + rng.below(7) as i32);
            settings.memory = Some(1 + rng.below(9) as i32);
            settings.strategy = Some(rng.below(5) as i32);
        }
        Codec::Lz4 | Codec::Zstd => {}
    }
    settings
}

#[test]
fn decoding_what_was_encoded_gives_the_input_back() {
    let mut rng = Rng(0x7765_6674);
    for codec in Codec::ALL {
        for round in 0..150 {
            let input =
                rng.bytes([40, 1000, 200_000][usize::from(round > 60) + usize::from(round > 140)]);
            let settings = settings(&mut rng, codec);
            let text = encoded(codec, &input, &settings);
            let back = decoded(codec, &text, input.len());
            assert!(back == Ok((text.len(), input)), "{codec:?} {settings:?}");
        }
    }
}

#[test]
fn lines_have_the_width_asked() {
    let mut rng = Rng(0x6c69_6e65);
    for _ in 0..300 {
        let input = rng.bytes(300);
        for codec in [Codec::Base64, Codec::Hex] {
            let settings = settings(&mut rng, codec);
            let (width, end) = (settings.line_width.unwrap(), settings.line_end.unwrap());
            let one = Settings {
                line_width: None,
                ..settings
            };
            let one = encoded(codec, &input, &one);
            let lines: Vec<&[u8]> = match width {
                0 => vec![&one],
                width => one.chunks(width).collect(),
            };
            assert_eq!(encoded(codec, &input, &settings), lines.join(end));
        }
    }
}

/// Three implementations of base64 and three of hex, the one kept and those
/// it was measured against, say the same of the same input.
#[test]
fn what_was_measured_gives_the_same_bytes() {
    use base64_simd::{STANDARD, URL_SAFE};
    use hex_simd::AsciiCase;
    let mut rng = Rng(0x6f77_6e00);
    let general = [
        base64::engine::general_purpose::STANDARD,
        base64::engine::general_purpose::URL_SAFE,
    ];
    for _ in 0..500 {
        let input = rng.bytes(700);
        for (url, codec) in [Codec::Base64, Codec::Base64Url].into_iter().enumerate() {
            let text = encoded(codec, &input, &Settings::default());
            let mut own = Vec::new();
            own::base64_encode(&input, url == 1, &mut own);
            assert_eq!(own, text);
            assert_eq!(general[url].encode(&input).as_bytes(), text);
            let simd = &[STANDARD, URL_SAFE][url];
            assert_eq!(simd.encode_to_string(&input).as_bytes(), text);
            let mut back = Vec::new();
            own::base64_decode(&text, url == 1, &mut back).unwrap();
            assert_eq!(back, input);
        }
        for upper in [false, true] {
            let settings = Settings {
                upper: Some(upper),
                ..Settings::default()
            };
            let text = encoded(Codec::Hex, &input, &settings);
            let mut own = Vec::new();
            own::hex_encode(&input, upper, &mut own);
            assert_eq!(own, text);
            let case = if upper {
                AsciiCase::Upper
            } else {
                AsciiCase::Lower
            };
            assert_eq!(hex_simd::encode_to_string(&input, case).as_bytes(), text);
            let mut back = Vec::new();
            own::hex_decode(&text, &mut back).unwrap();
            assert_eq!(back, input);
        }
    }
}

/// A digit replaced by any other byte: the crate kept and trame's own
/// refuse the same texts, wherever the vectors start and stop.
#[test]
fn what_was_measured_refuses_the_same_texts() {
    let mut rng = Rng(0x6261_6400);
    for _ in 0..4000 {
        let input = rng.bytes(200);
        for codec in [Codec::Base64, Codec::Base64Url, Codec::Hex] {
            let mut text = encoded(codec, &input, &Settings::default());
            if text.is_empty() {
                continue;
            }
            let at = rng.below(text.len());
            // Line breaks are stepped over before the digits are read.
            text[at] = rng.next() as u8;
            if b"\r\n".contains(&text[at]) {
                continue;
            }
            let mut back = Vec::new();
            let own = match codec {
                Codec::Hex => own::hex_decode(&text, &mut back),
                _ => own::base64_decode(&text, codec == Codec::Base64Url, &mut back),
            };
            let kept = decoded(codec, &text, 1000).ok().map(|(_, bytes)| bytes);
            assert_eq!(
                own.map(|()| back),
                kept,
                "{}",
                String::from_utf8_lossy(&text)
            );
        }
    }
}

/// Any text at all, close to base64: what is refused has a reason and a
/// place, and nothing crashes.
#[test]
fn any_text_is_read_or_refused() {
    let mut rng = Rng(0x7465_7874);
    for _ in 0..20_000 {
        let len = rng.below(12);
        let text: Vec<u8> = (0..len).map(|_| b"AAAb7===\n+-!"[rng.below(12)]).collect();
        for codec in [Codec::Base64, Codec::Base64Url, Codec::Hex] {
            for max in [0, 3, 100] {
                if let Err(error) = decoded(codec, &text, max) {
                    assert!(error.at <= len, "{text:?} {error:?}");
                }
            }
        }
    }
}

/// `miniz_oxide` shares no code with the crate kept.
#[test]
fn another_inflater_reads_the_same() {
    let mut rng = Rng(0x696e_666c);
    for _ in 0..100 {
        let input = rng.bytes(5000);
        let settings = settings(&mut rng, Codec::Deflate);
        let text = encoded(Codec::Deflate, &input, &settings);
        let other = miniz_oxide::inflate::decompress_to_vec(&text).unwrap();
        assert!(other == input, "{settings:?}");
        let text = miniz_oxide::deflate::compress_to_vec_zlib(&input, rng.below(11) as u8);
        let back = decoded(Codec::Zlib, &text, input.len());
        assert!(back == Ok((text.len(), input)));
    }
}
