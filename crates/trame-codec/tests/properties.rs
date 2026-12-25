//! What holds for any input.

mod common;
#[path = "../benches/own/mod.rs"]
mod own;

use std::cell::Cell;

use base64::Engine;
use common::{bytes, decoded, encoded};
use trame_codec::{Codec, Settings, Wrong};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::tag;

fn settings(c: &mut Choices, codec: Codec) -> Settings<'static> {
    let mut settings = Settings::default();
    match codec {
        Codec::Base64 | Codec::Base64Url | Codec::Hex => {
            settings.line_width = Some(c.pick(&[0, 1, 3, 4, 64, 76, 101]));
            settings.line_end = Some(c.pick(&[&b"\n"[..], b"\r\n", b"\r", b"\n\n"]));
            match codec {
                Codec::Hex => settings.upper = Some(c.one_in(2)),
                _ => settings.padding = Some(c.one_in(2)),
            }
        }
        Codec::Zlib | Codec::Gzip | Codec::Deflate => {
            settings.effort = Some(c.below(10) as i32);
            settings.window = Some(15 - c.below(7) as i32);
            settings.memory = Some(1 + c.below(9) as i32);
            settings.strategy = Some(c.below(5) as i32);
        }
        Codec::Lz4 | Codec::Zstd | Codec::Snappy | Codec::Lz4Block => {}
    }
    settings
}

/// What a stream says is read back, with the room it takes and no less, and
/// a stream that is cut anywhere is not whole.
#[tag(drawn)]
#[test]
fn decoding_what_was_encoded_gives_the_input_back() {
    let packed = Cell::new(0);
    drawn(400, 60, |c| {
        let codec = c.pick(&Codec::ALL);
        let settings = settings(c, codec);
        let most = c.pick(&[40, 1000, 200_000]);
        let input = bytes(c, most);
        let text = encoded(codec, &input, &settings);
        let what = || format!("{codec:?} {settings:?} on {} bytes: {input:?}", input.len());
        let back = decoded(codec, &text, input.len());
        assert!(back == Ok((text.len(), input.clone())), "{}", what());
        if !input.is_empty() {
            let less = decoded(codec, &text, input.len() - 1).unwrap_err();
            assert_eq!(less.wrong, Wrong::TooMuch, "{}", what());
        }
        let text_alone = matches!(codec, Codec::Base64 | Codec::Base64Url | Codec::Hex);
        // A block of Snappy has no mark of its end: cut, it is refused, for
        // one reason or another.
        if codec == Codec::Snappy {
            let cut = c.below(text.len());
            assert!(
                decoded(codec, &text[..cut], input.len()).is_err(),
                "{}",
                what()
            );
        } else if codec == Codec::Lz4Block {
            // Cut between two of its copies, it is a block of less.
            let cut = c.below(text.len());
            if let Ok((_, less)) = decoded(codec, &text[..cut], input.len()) {
                let start = less.len() < input.len() && input.starts_with(&less);
                assert!(start, "{}", what());
            }
        } else if !text_alone {
            let cut = c.below(text.len());
            let less = decoded(codec, &text[..cut], input.len()).unwrap_err();
            assert_eq!((less.wrong, less.at), (Wrong::Truncated, cut), "{}", what());
        }
        packed.set(packed.get() + usize::from(text.len() < input.len()));
    });
    assert!(packed.get() > 50, "{packed:?} are shorter once encoded");
}

#[tag(drawn)]
#[test]
fn lines_have_the_width_asked() {
    drawn(300, 40, |c| {
        let codec = c.pick(&[Codec::Base64, Codec::Hex]);
        let settings = settings(c, codec);
        let input = bytes(c, 300);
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
        let text = encoded(codec, &input, &settings);
        assert_eq!(text, lines.join(end), "{settings:?} on {input:?}");
    });
}

/// Three implementations of base64 and three of hex, the one kept and those
/// it was measured against, say the same of the same input. With a digit
/// replaced by any other byte they refuse the same texts, wherever the
/// vectors start and stop.
#[tag(drawn, slow)]
#[test]
fn what_was_measured_gives_the_same_bytes_and_refuses_the_same_texts() {
    use base64_simd::{STANDARD, URL_SAFE};
    use hex_simd::AsciiCase;
    let general = [
        base64::engine::general_purpose::STANDARD,
        base64::engine::general_purpose::URL_SAFE,
    ];
    let refused = Cell::new(0);
    drawn(500, 40, |c| {
        let input = bytes(c, 700);
        let codec = c.pick(&[Codec::Base64, Codec::Base64Url, Codec::Hex]);
        let url = codec == Codec::Base64Url;
        let mut settings = Settings::default();
        let (mut own, other, third) = match codec {
            Codec::Hex => {
                let upper = c.one_in(2);
                settings.upper = Some(upper);
                let mut own = Vec::new();
                own::hex_encode(&input, upper, &mut own);
                let case = [AsciiCase::Lower, AsciiCase::Upper][usize::from(upper)];
                (own, None, hex_simd::encode_to_string(&input, case))
            }
            _ => {
                let mut own = Vec::new();
                own::base64_encode(&input, url, &mut own);
                let general = general[usize::from(url)].encode(&input);
                let simd = &[STANDARD, URL_SAFE][usize::from(url)];
                (own, Some(general), simd.encode_to_string(&input))
            }
        };
        let mut text = encoded(codec, &input, &settings);
        assert_eq!(own, text, "{input:?}");
        assert_eq!(third.as_bytes(), text, "{input:?}");
        assert!(other.is_none_or(|other| other.as_bytes() == text));
        // As it was written, then with one byte changed.
        for changed in [false, true] {
            if changed && !text.is_empty() {
                let at = c.below(text.len());
                text[at] = c.byte();
                // Line breaks are stepped over before the digits are read.
                if b"\r\n".contains(&text[at]) {
                    return;
                }
            }
            own.clear();
            let read = match codec {
                Codec::Hex => own::hex_decode(&text, &mut own),
                _ => own::base64_decode(&text, url, &mut own),
            };
            let read = read.map(|()| own.clone());
            let kept = decoded(codec, &text, 1000).ok().map(|(_, bytes)| bytes);
            assert_eq!(read, kept, "{}", String::from_utf8_lossy(&text));
            assert!(changed || kept == Some(input.clone()), "{input:?}");
            refused.set(refused.get() + usize::from(kept.is_none()));
        }
    });
    assert!(refused.get() > 100, "{refused:?}");
}

/// Any text at all, close to base64: what is refused has a reason and a
/// place, and nothing crashes.
#[tag(drawn)]
#[test]
fn any_text_is_read_or_refused() {
    let (read, refused) = (Cell::new(0), Cell::new(0));
    drawn(2000, 16, |c| {
        let codec = c.pick(&[Codec::Base64, Codec::Base64Url, Codec::Hex]);
        let max = c.pick(&[100, 3, 0]);
        let len = c.below(12);
        let text: Vec<u8> = (0..len).map(|_| c.pick(b"Ab7=\n+-!")).collect();
        match decoded(codec, &text, max) {
            Ok(_) => read.set(read.get() + 1),
            Err(error) => {
                assert!(error.at <= len, "{text:?} {error:?}");
                refused.set(refused.get() + 1);
            }
        }
    });
    let (read, refused) = (read.get(), refused.get());
    assert!(read > 200 && refused > 200, "{read} {refused}");
}

/// `miniz_oxide` shares no code with the crate kept.
#[tag(drawn)]
#[test]
fn another_inflater_reads_the_same() {
    drawn(200, 40, |c| {
        let settings = settings(c, Codec::Deflate);
        let input = bytes(c, 5000);
        let text = encoded(Codec::Deflate, &input, &settings);
        let other = miniz_oxide::inflate::decompress_to_vec(&text).ok();
        assert_eq!(other.as_ref(), Some(&input), "{settings:?}");
        let text = miniz_oxide::deflate::compress_to_vec_zlib(&input, c.below(11) as u8);
        let back = decoded(Codec::Zlib, &text, input.len());
        assert!(back == Ok((text.len(), input.clone())), "{input:?}");
    });
}
