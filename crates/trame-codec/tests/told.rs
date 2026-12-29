//! What the bytes of a file tell of the encoder that wrote them, on streams
//! that the reference tools wrote (`data/make.py` says how each was made),
//! and the bound on what an encoder writes.

mod common;

use common::{data, encoded, rows};
use trame_codec::{Codec, Knob, Settings, TRIALS, most, shown, told};
use trame_testing::drawn::drawn;

/// What is found of the encoder of a file when nothing is known of it: its
/// settings, as they are told, or `none`.
fn found(name: &str, codec: Codec, decoded: &[u8]) -> String {
    let file = data(name);
    let nothing = Settings::default();
    match told(codec, &file, decoded, &nothing, codec.knobs()) {
        None => "none".into(),
        Some(settings) => {
            // What is told gives the bytes back.
            let (decoded, file) = (decoded.to_vec(), file.clone());
            let settings: Settings<'static> = Settings {
                line_end: settings.line_end.map(|end| &*end.to_vec().leak()),
                ..settings
            };
            assert!(encoded(codec, &decoded, &settings) == file, "{name}");
            let end = settings.line_end.map(|end| end.escape_ascii().to_string());
            let said = [
                settings.padding.map(|is| format!("padding {is}")),
                settings.line_width.map(|is| format!("width {is}")),
                end.map(|is| format!("end {is}")),
                settings.upper.map(|is| format!("upper {is}")),
                settings.effort.map(|is| format!("effort {is}")),
                settings.window.map(|is| format!("window {is}")),
                settings.memory.map(|is| format!("memory {is}")),
                settings.strategy.map(|is| format!("strategy {is}")),
            ];
            said.into_iter().flatten().collect::<Vec<_>>().join(", ")
        }
    }
}

/// The settings of each file that a reference tool wrote are found, or they
/// are not, and the lines say which: a text that ends its last line, the
/// bytes of zlib with its own strategy, a header of gzip with a name, and
/// the encoders of LZ4 and of Zstandard, which are not those of this crate.
#[test]
fn the_settings_of_a_file_are_told_from_its_bytes_or_not_at_all() {
    let (short, long) = (rows(12), rows(3000));
    let every_byte: Vec<u8> = (0..=255).collect();
    let files: [(&str, Codec, &[u8], &str); 18] = [
        // The command `base64` ends the last line too, which no setting says.
        ("base64-76.txt", Codec::Base64, &short, "none"),
        ("base64-crlf.txt", Codec::Base64, &short, "none"),
        (
            "base64url.txt",
            Codec::Base64Url,
            &every_byte,
            "padding true, width 0",
        ),
        ("hex.txt", Codec::Hex, &short, "width 0, upper false"),
        (
            "hex-60.txt",
            Codec::Hex,
            &short,
            "width 60, end \\n, upper false",
        ),
        ("hex-upper.txt", Codec::Hex, &short, "width 0, upper true"),
        ("zlib-9.bin", Codec::Zlib, &long, "none"),
        (
            "zlib-runs.bin",
            Codec::Zlib,
            &long[..4000],
            "effort 6, window 12, memory 8, strategy 3",
        ),
        (
            "zlib-ng-3.bin",
            Codec::Zlib,
            &long[..20000],
            "effort 3, window 15, memory 8, strategy 0",
        ),
        (
            "zlib-ng-8.bin",
            Codec::Zlib,
            &long[..20000],
            "effort 8, window 15, memory 8, strategy 0",
        ),
        ("deflate.bin", Codec::Deflate, &long, "none"),
        ("gzip-name.bin", Codec::Gzip, &short, "none"),
        ("gzip-stdin.bin", Codec::Gzip, &long, "none"),
        ("lz4-linked.bin", Codec::Lz4, &long, "none"),
        ("lz4-size.bin", Codec::Lz4, &short, "none"),
        ("lz4-high.bin", Codec::Lz4, &long, "none"),
        ("zstd-3.bin", Codec::Zstd, &long, "none"),
        ("zstd-19.bin", Codec::Zstd, &long, "none"),
    ];
    for (name, codec, decoded, expected) in files {
        assert_eq!(found(name, codec, decoded), expected, "{name}");
    }
}

/// Bytes that no setting gives back show some of those that wrote them.
#[test]
fn what_the_bytes_show_is_told_when_no_setting_gives_them_back() {
    let nothing = Settings::default();
    let text = |width, end| Settings {
        line_width: Some(width),
        line_end: end,
        ..nothing
    };
    let padded = |padding, text| Settings {
        padding: Some(padding),
        ..text
    };
    let window = |window| Settings {
        window: Some(window),
        ..nothing
    };
    let cases: [(Codec, &[u8], usize, Settings<'_>); 12] = [
        // The command `base64` ends the last line too.
        (
            Codec::Base64,
            &data("base64-76.txt"),
            0,
            padded(true, text(76, Some(b"\n"))),
        ),
        (
            Codec::Base64,
            &data("base64-crlf.txt"),
            0,
            padded(true, text(76, Some(b"\r\n"))),
        ),
        (
            Codec::Base64,
            b"YWJj\nZGVm\nZw\n",
            1,
            padded(false, text(4, Some(b"\n"))),
        ),
        // One line has no width, whatever ends it.
        (Codec::Base64, b"YWI=\r\n", 2, padded(true, text(0, None))),
        (Codec::Base64, b"\n\n", 0, text(0, None)),
        // Lines that are not cut the same say nothing: by their widths, by
        // what ends them, and by the last one.
        (Codec::Base64, b"YWJj\nZG\nVm\n", 0, nothing),
        (Codec::Base64, b"YWJj\nZGVm\r\nYWJj", 0, nothing),
        (Codec::Base64, b"YWJj\nZGVmYWJj", 0, nothing),
        (Codec::Base64, b"\nYWJj", 0, nothing),
        // The header of zlib has the window, and that of gzip has none.
        (Codec::Zlib, &data("zlib-9.bin"), 0, window(15)),
        (Codec::Zlib, b"\x48", 0, window(12)),
        (Codec::Gzip, &data("gzip-name.bin"), 0, nothing),
    ];
    for (codec, bytes, len, expected) in cases {
        let shown = |recorded: &[Knob]| shown(codec, bytes, &vec![0; len], &nothing, recorded);
        let said = bytes[..bytes.len().min(20)].escape_ascii();
        assert_eq!(shown(codec.knobs()), expected, "{said}");
        // Only of what is recorded.
        assert_eq!(shown(&[]), nothing, "{said}");
    }
    // What is known stays where the bytes show nothing.
    let known = padded(true, text(8, Some(b"\r")));
    let uneven = shown(
        Codec::Base64,
        b"YWJj\nZG\nVm",
        b"abcdef",
        &known,
        Codec::Base64.knobs(),
    );
    assert_eq!(uneven, known);
}

/// What is known is not looked for, and what is not recorded is not found.
#[test]
fn only_what_is_recorded_is_looked_for() {
    let long = rows(3000);
    let (file, decoded) = (data("zlib-runs.bin"), &long[..4000]);
    let known = Settings {
        strategy: Some(3),
        ..Settings::default()
    };
    let with = |known: &Settings<'static>, recorded: &[Knob]| {
        told(Codec::Zlib, &file, decoded, known, recorded).map(|is| (is.effort, is.window))
    };
    // The window is in the header, and the strategy is given.
    assert_eq!(
        with(&known, &[Knob::Window, Knob::Effort]),
        Some((Some(6), Some(12)))
    );
    assert_eq!(with(&known, &[Knob::Effort]), None);
    assert_eq!(with(&Settings::default(), &[Knob::Window]), None);
    // A setting that the encoder of the codec does not take is none to find.
    let text = data("hex-60.txt");
    let found = told(
        Codec::Hex,
        &text,
        &rows(12),
        &Settings::default(),
        &[Knob::LineWidth, Knob::Effort, Knob::Padding],
    );
    assert_eq!(
        found.map(|is| (is.line_width, is.effort)),
        Some((Some(60), None))
    );
    // What the bytes do not show stays as it is known.
    let padded = Settings {
        padding: Some(false),
        ..Settings::default()
    };
    let found = told(Codec::Base64, b"YWJj", b"abc", &padded, &[Knob::Padding]);
    assert_eq!(found.map(|is| is.padding), Some(Some(false)));
    let found = told(
        Codec::Base64,
        b"YWI",
        b"ab",
        &Settings::default(),
        &[Knob::Padding],
    );
    assert_eq!(found.map(|is| is.padding), Some(Some(false)));
    assert_eq!(
        told(Codec::Base64, b"YWI", b"ab", &Settings::default(), &[]),
        None
    );
}

/// The trials of a compressor are counted: bytes that no setting gives are
/// given up after so many.
#[test]
fn the_trials_have_a_bound() {
    // Every setting of deflate is to find, and there are more than the bound.
    let all = 10 * 5 * 9 * 7;
    assert!(TRIALS < all);
    let found = told(
        Codec::Deflate,
        b"no stream of deflate",
        b"abc",
        &Settings::default(),
        Codec::Deflate.knobs(),
    );
    assert_eq!(found, None);
}

/// No encoder writes more than the bound says, whatever it is told.
#[test]
fn no_encoder_writes_more_than_the_bound() {
    drawn(300, 24, |choices| {
        let codec = choices.pick(&Codec::ALL);
        let len = match choices.below(4) {
            0 => choices.below(4),
            1 => choices.below(300),
            _ => choices.below(70_000),
        };
        // What cannot be compressed, or what can.
        let noise = choices.one_in(2);
        let mut state = choices.below(1 << 31) as u64 | 1;
        let mut next = |at: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if noise { state as u8 } else { (at / 7) as u8 }
        };
        let input: Vec<u8> = (0..len).map(&mut next).collect();
        let has = |knob: Knob| codec.knobs().contains(&knob);
        let mut number = |knob, lo: usize, hi: usize| {
            let is = (lo + choices.below(hi - lo + 1)) as i32;
            (has(knob) && choices.one_in(2)).then_some(is)
        };
        let effort = number(Knob::Effort, 0, 9);
        let window = number(Knob::Window, 9, 15);
        let memory = number(Knob::Memory, 1, 9);
        let strategy = number(Knob::Strategy, 0, 4);
        let ends: [&'static [u8]; 3] = [b"\n", b"\r\n", b"\n\n\r\n\n\n\n\n"];
        let width = choices.below(80);
        let end = choices.pick(&ends);
        let settings: Settings<'static> = Settings {
            padding: (has(Knob::Padding) && choices.one_in(2)).then_some(false),
            line_width: (has(Knob::LineWidth) && choices.one_in(2)).then_some(width),
            line_end: (has(Knob::LineEnd) && choices.one_in(2)).then_some(end),
            upper: (has(Knob::Upper) && choices.one_in(2)).then_some(true),
            effort,
            window,
            memory,
            strategy,
        };
        let written = encoded(codec, &input, &settings).len();
        let bound = most(codec, len, &settings).expect("it is counted");
        assert!(
            written <= bound,
            "{codec:?} {settings:?}: {written} for {len}, over {bound}"
        );
    });
    // What cannot be counted is nothing.
    let lines = Settings {
        line_width: Some(1),
        line_end: Some(b"\r\n"),
        ..Settings::default()
    };
    assert_eq!(most(Codec::Hex, usize::MAX / 2, &lines), None);
    assert_eq!(most(Codec::Hex, usize::MAX, &Settings::default()), None);
    assert_eq!(most(Codec::Zstd, usize::MAX, &Settings::default()), None);
    assert_eq!(most(Codec::Hex, 3, &lines), Some(6 + 6 * 2));
    assert_eq!(most(Codec::Base64, 4, &lines), Some(8 + 8 * 2));
}
