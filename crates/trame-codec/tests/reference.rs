//! Streams written by the reference tool of each format (`data/make.py` says
//! how each was made), and what encoding again gives.

mod common;

use common::{data, decoded, encoded, rows};
use trame_codec::{Codec, Settings};

const DEFAULT: Settings<'static> = Settings {
    padding: None,
    line_width: None,
    line_end: None,
    upper: None,
    effort: None,
    window: None,
    memory: None,
    strategy: None,
};

#[test]
fn what_the_reference_tools_wrote_is_read() {
    let (short, long) = (rows(12), rows(3000));
    let every_byte: Vec<u8> = (0..=255).collect();
    let files: [(&str, Codec, &[u8]); 17] = [
        ("base64-76.txt", Codec::Base64, &short),
        ("base64-crlf.txt", Codec::Base64, &short),
        ("base64url.txt", Codec::Base64Url, &every_byte),
        ("hex.txt", Codec::Hex, &short),
        ("hex-60.txt", Codec::Hex, &short),
        ("hex-upper.txt", Codec::Hex, &short),
        ("zlib-9.bin", Codec::Zlib, &long),
        ("zlib-runs.bin", Codec::Zlib, &long[..4000]),
        ("zlib-ng-3.bin", Codec::Zlib, &long[..20000]),
        ("deflate.bin", Codec::Deflate, &long),
        ("gzip-name.bin", Codec::Gzip, &short),
        ("gzip-stdin.bin", Codec::Gzip, &long),
        ("lz4-linked.bin", Codec::Lz4, &long),
        ("lz4-size.bin", Codec::Lz4, &short),
        ("lz4-high.bin", Codec::Lz4, &long),
        ("zstd-3.bin", Codec::Zstd, &long),
        ("zstd-19.bin", Codec::Zstd, &long),
    ];
    for (name, codec, expected) in files {
        let input = data(name);
        // The bound is exact: a stream that holds that much still ends.
        let (used, out) = decoded(codec, &input, expected.len()).expect(name);
        assert_eq!(used, input.len(), "{name}");
        assert!(out == expected, "{name}");
    }
}

#[test]
fn base64_and_hex_are_written_as_the_tools_wrote_them() {
    let short = rows(12);
    let every_byte: Vec<u8> = (0..=255).collect();
    let lines = |width, end| Settings {
        line_width: Some(width),
        line_end: end,
        ..DEFAULT
    };
    let upper = Settings {
        upper: Some(true),
        ..DEFAULT
    };
    // These two tools end the last line too, which no setting says.
    let ended = |name, end: &[u8]| data(name).strip_suffix(end).unwrap().to_vec();
    let files: [(Vec<u8>, Codec, &[u8], Settings<'static>); 6] = [
        (
            ended("base64-76.txt", b"\n"),
            Codec::Base64,
            &short,
            lines(76, None),
        ),
        (
            ended("base64-crlf.txt", b"\r\n"),
            Codec::Base64,
            &short,
            lines(76, Some(b"\r\n")),
        ),
        (
            data("base64url.txt"),
            Codec::Base64Url,
            &every_byte,
            DEFAULT,
        ),
        (data("hex.txt"), Codec::Hex, &short, DEFAULT),
        (data("hex-60.txt"), Codec::Hex, &short, lines(60, None)),
        (data("hex-upper.txt"), Codec::Hex, &short, upper),
    ];
    for (file, codec, input, settings) in files {
        let text = encoded(codec, input, &settings);
        assert_eq!(text, file, "{codec:?} {settings:?}");
    }
}

#[test]
fn some_settings_give_the_bytes_of_zlib() {
    let long = rows(3000);
    let runs = Settings {
        effort: Some(6),
        window: Some(12),
        strategy: Some(3),
        ..DEFAULT
    };
    let text = encoded(Codec::Zlib, &long[..4000], &runs);
    assert!(text == data("zlib-runs.bin"));
    // And the others do not, which is why a file says nothing of its
    // encoder until it is tried.
    let best = Settings {
        effort: Some(9),
        ..DEFAULT
    };
    assert!(encoded(Codec::Zlib, &long, &best) != data("zlib-9.bin"));

    for (effort, name) in [(3, "zlib-ng-3.bin"), (8, "zlib-ng-8.bin")] {
        let level = Settings {
            effort: Some(effort),
            ..DEFAULT
        };
        assert!(
            encoded(Codec::Zlib, &long[..20000], &level) == data(name),
            "{name}"
        );
    }
}

#[test]
fn level_0_stores_the_data_in_blocks_as_long_as_can_be() {
    let long = rows(3000);
    let store = Settings {
        effort: Some(0),
        ..DEFAULT
    };
    let mut expected = Vec::new();
    let blocks = long.chunks(65_535);
    let last = blocks.len() - 1;
    for (index, block) in blocks.enumerate() {
        expected.push(u8::from(index == last));
        expected.extend((block.len() as u16).to_le_bytes());
        expected.extend((!block.len() as u16).to_le_bytes());
        expected.extend(block);
    }
    assert!(last > 0);
    assert!(encoded(Codec::Deflate, &long, &store) == expected);
}

/// FNV-1a.
fn hash(bytes: &[u8]) -> u64 {
    let step = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, step)
}

/// The settings kept with a file give its bytes back as long as the encoder
/// is the same one. If this fails after a crate was updated, the encoder
/// changed: what was recorded as exact is not any more.
#[test]
fn an_encoder_gives_the_bytes_it_gave() {
    let long = rows(3000);
    let given = [Codec::Deflate, Codec::Gzip, Codec::Lz4, Codec::Zstd].map(|codec| {
        let text = encoded(codec, &long, &DEFAULT);
        (text.len(), hash(&text))
    });
    assert_eq!(
        given,
        [
            (14389, 3555174104718044780),
            (14407, 1346813929329448112),
            (30210, 15173411620752922152),
            (22053, 6962140968451272694),
        ]
    );
}

/// At levels 5 and 6 `zlib-rs` looks one match ahead, and forgets what it
/// saw when a block finds no room to go to. There the bytes follow the room
/// the encoder makes: a quarter of the input, then twice as much each time
/// it is full. So the room is part of the encoder, and the settings kept
/// with a file give its bytes back as long as the room grows the same way.
#[test]
fn an_encoder_gives_the_bytes_it_gave_when_its_room_had_to_grow() {
    // What LZ4 wrote leaves something to pack, and more than a quarter.
    let input = data("lz4-high.bin");
    let given = [4, 1].map(|memory| {
        let settings = Settings {
            effort: Some(6),
            memory: Some(memory),
            ..Settings::default()
        };
        let text = encoded(Codec::Deflate, &input, &settings);
        assert!(text.len() > input.len() / 4);
        let back = decoded(Codec::Deflate, &text, input.len());
        assert!(back == Ok((text.len(), input.clone())));
        (text.len(), hash(&text))
    });
    assert_eq!(
        given,
        [(5818, 16958687814382253626), (6476, 13274557815419585590)]
    );
}

#[test]
fn a_window_of_8_is_one_of_9_as_in_zlib() {
    let window = |window| {
        let settings = Settings {
            window: Some(window),
            ..DEFAULT
        };
        encoded(Codec::Zlib, &rows(100), &settings)
    };
    assert_eq!(window(8), window(9));
    assert_ne!(window(9), window(10));
}

#[test]
fn the_settings_by_default_are_those_of_zlib() {
    let long = rows(12_000);
    let with = |effort, window, memory, strategy| {
        let settings = Settings {
            effort: Some(effort),
            window: Some(window),
            memory: Some(memory),
            strategy: Some(strategy),
            ..DEFAULT
        };
        encoded(Codec::Deflate, &long, &settings)
    };
    let default = encoded(Codec::Deflate, &long, &DEFAULT);
    assert!(default == with(6, 15, 8, 0));
    let others = [(7, 15, 8, 0), (6, 14, 8, 0), (6, 15, 7, 0), (6, 15, 8, 2)];
    for (effort, window, memory, strategy) in others {
        assert!(default != with(effort, window, memory, strategy));
    }
}
