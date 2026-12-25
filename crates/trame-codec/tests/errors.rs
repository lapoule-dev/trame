//! Everything that can be wrong, by name and place.

mod common;

use std::cell::Cell;

use common::{data, decoded, encoded, error, noise, rows};
use trame_codec::{Codec, Error, Knob, Refused, Settings, Wrong, decode, encode};
use trame_testing::drawn::drawn;
use trame_testing::tag;

const COMPRESSED: [Codec; 5] = [
    Codec::Zlib,
    Codec::Gzip,
    Codec::Deflate,
    Codec::Lz4,
    Codec::Zstd,
];

fn files() -> Vec<(Codec, Vec<u8>)> {
    [
        (Codec::Zlib, "zlib-9.bin"),
        (Codec::Gzip, "gzip-name.bin"),
        (Codec::Gzip, "gzip-stdin.bin"),
        (Codec::Deflate, "deflate.bin"),
        (Codec::Lz4, "lz4-linked.bin"),
        (Codec::Lz4, "lz4-size.bin"),
        (Codec::Lz4, "lz4-high.bin"),
        (Codec::Zstd, "zstd-3.bin"),
        (Codec::Zstd, "zstd-19.bin"),
    ]
    .map(|(codec, name)| (codec, data(name)))
    .to_vec()
}

/// A stream with one byte changed.
fn changed(codec: Codec, name: &str, at: usize) -> (Wrong, usize) {
    let mut input = data(name);
    input[at] ^= 0x55;
    error(codec, &input)
}

#[test]
fn a_stream_cut_anywhere_is_truncated() {
    for (codec, input) in files() {
        // Every cut near the ends, where the headers and checksums are, and
        // some in between.
        let len = input.len();
        let near = |cut: &usize| *cut < 40 || cut.is_multiple_of(997) || cut + 12 > len;
        for cut in (0..len).filter(near) {
            let expected = (Wrong::Truncated, cut);
            assert_eq!(
                error(codec, &input[..cut]),
                expected,
                "{codec:?} {cut} of {len}"
            );
        }
    }
}

/// `lz4_flex` alone takes these for whole frames.
#[test]
fn an_lz4_frame_cut_between_two_blocks_is_truncated() {
    let input = data("lz4-linked.bin");
    let header = 15;
    let size = u32::from_le_bytes(input[header..header + 4].try_into().unwrap());
    // The size, the block and its checksum.
    let second = header + 4 + size as usize + 4;
    for cut in [header, second] {
        assert_eq!(error(Codec::Lz4, &input[..cut]), (Wrong::Truncated, cut));
    }
}

/// So what follows a stream is not read, whatever it is.
#[test]
fn a_file_of_several_members_is_read_one_by_one() {
    for (codec, one) in files() {
        let mut input = one.clone();
        input.extend(encoded(codec, b"weft", &Settings::default()));
        let (used, _) = decoded(codec, &input, 1 << 20).unwrap();
        assert_eq!(used, one.len());
        let rest = decoded(codec, &input[used..], 1 << 20).unwrap();
        assert_eq!(rest, (input.len() - used, b"weft".to_vec()), "{codec:?}");
    }
}

#[test]
fn a_skippable_frame_is_taken_and_gives_nothing() {
    for codec in [Codec::Lz4, Codec::Zstd] {
        for low in [0x50, 0x5f] {
            let frame = [low, 0x2a, 0x4d, 0x18, 3, 0, 0, 0, 1, 2, 3, 4];
            assert_eq!(decoded(codec, &frame, 0), Ok((11, vec![])));
            assert_eq!(error(codec, &frame[..10]), (Wrong::Truncated, 10));
            assert_eq!(error(codec, &frame[..7]), (Wrong::Truncated, 7));
        }
        let long = [0x50, 0x2a, 0x4d, 0x18, 0xff, 0xff, 0xff, 0xff, 0];
        assert_eq!(error(codec, &long), (Wrong::Truncated, 9));
        // Its neighbour is the start of nothing.
        assert_eq!(
            error(codec, &[0x60, 0x2a, 0x4d, 0x18, 0, 0, 0, 0]),
            (Wrong::Header, 0)
        );
    }
}

#[test]
fn the_start_of_something_else_is_a_wrong_header() {
    for codec in COMPRESSED
        .into_iter()
        .filter(|codec| *codec != Codec::Deflate)
    {
        assert_eq!(
            error(codec, b"not a stream at all"),
            (Wrong::Header, 0),
            "{codec:?}"
        );
    }
    // The legacy frame of LZ4 is another format.
    assert_eq!(
        error(Codec::Lz4, &[2, 0x21, 0x4c, 0x18, 0, 0, 0, 0]),
        (Wrong::Header, 0)
    );
    // A stream of zlib is none of gzip, and the other way round.
    assert_eq!(error(Codec::Gzip, &data("zlib-9.bin")), (Wrong::Header, 0));
    assert_eq!(
        error(Codec::Zlib, &data("gzip-name.bin")),
        (Wrong::Header, 0)
    );
}

#[test]
fn a_header_that_is_not_allowed_is_refused() {
    // zlib: a method that is not deflate, then a window that is too wide.
    assert_eq!(error(Codec::Zlib, &[0x77, 0x85, 3, 0]), (Wrong::Header, 0));
    assert_eq!(error(Codec::Zlib, &[0x88, 0x1c, 3, 0]), (Wrong::Header, 0));
    // gzip: the method, then flags of no meaning.
    assert_eq!(
        changed(Codec::Gzip, "gzip-stdin.bin", 2),
        (Wrong::Header, 0)
    );
    let mut flags = data("gzip-stdin.bin");
    flags[3] = 0xe0;
    assert_eq!(error(Codec::Gzip, &flags), (Wrong::Header, 0));
    // LZ4: the version, a reserved bit, a size of block that does not exist.
    for (at, value) in [(4, 0x20), (4, 0x62), (5, 0x30), (5, 0xf0)] {
        let mut input = data("lz4-high.bin");
        input[at] = value;
        assert_eq!(
            error(Codec::Lz4, &input),
            (Wrong::Header, 4),
            "{at} {value:x}"
        );
    }
    // Zstandard: a reserved bit.
    let mut input = data("zstd-3.bin");
    input[4] |= 8;
    assert_eq!(error(Codec::Zstd, &input), (Wrong::Header, 4));
}

#[test]
fn a_wrong_checksum_is_told_with_its_place() {
    let len = |name: &str| data(name).len();
    let last = [
        // Adler-32, then CRC-32 with the length after it, then xxHash.
        (Codec::Zlib, "zlib-9.bin", 4),
        (Codec::Gzip, "gzip-stdin.bin", 8),
        (Codec::Lz4, "lz4-linked.bin", 4),
        (Codec::Zstd, "zstd-19.bin", 4),
    ];
    for (codec, name, back) in last {
        let at = len(name) - back;
        for byte in at..at + 4 {
            assert_eq!(changed(codec, name, byte), (Wrong::Checksum, at), "{name}");
        }
    }
    // LZ4: of the header, which any change of the header shows, and of the
    // first block.
    for at in [6, 13, 14] {
        assert_eq!(
            changed(Codec::Lz4, "lz4-linked.bin", at),
            (Wrong::Checksum, 14)
        );
    }
    let input = data("lz4-linked.bin");
    let sum = 19 + u32::from_le_bytes(input[15..19].try_into().unwrap()) as usize;
    for at in [19, sum - 1, sum] {
        assert_eq!(
            changed(Codec::Lz4, "lz4-linked.bin", at),
            (Wrong::Checksum, sum)
        );
    }
    // gzip: of the header, when there is one.
    let mut input = vec![0x1f, 0x8b, 8, 2, 0, 0, 0, 0, 0, 3, 0, 0];
    input.extend(&encoded(Codec::Gzip, b"weft", &Settings::default())[10..]);
    assert_eq!(error(Codec::Gzip, &input), (Wrong::Checksum, 10));
}

#[test]
fn a_length_that_is_not_that_of_the_data_is_told() {
    let len = data("gzip-stdin.bin").len();
    let wrong = changed(Codec::Gzip, "gzip-stdin.bin", len - 1);
    assert_eq!(wrong, (Wrong::Length, len - 4));

    // Zstandard: raw blocks, with the length on each number of bytes.
    let frame = |flags: u8, window: &[u8], length: &[u8]| {
        let start = [&[0x28, 0xb5, 0x2f, 0xfd, flags][..], window, length].concat();
        let mut frame = start.clone();
        let data = [b'w'; 300];
        frame.extend(&(300 << 3 | 1u32).to_le_bytes()[..3]);
        frame.extend(data);
        frame
    };
    let at = |flags, window: &[u8], length: &[u8]| {
        decoded(Codec::Zstd, &frame(flags, window, length), 1000).map(|(used, _)| used)
    };
    let wrong = |at| {
        let wrong = Wrong::Length;
        Err(Error { wrong, at })
    };
    assert_eq!(at(0, &[0x38], &[]), Ok(309));
    // Two bytes count from 256.
    assert_eq!(at(0x40, &[0x38], &[44, 0]), Ok(311));
    assert_eq!(at(0x40, &[0x38], &[45, 0]), wrong(6));
    assert_eq!(at(0x80, &[0x38], &[44, 1, 0, 0]), Ok(313));
    assert_eq!(at(0xa0, &[], &[45, 1, 0, 0]), wrong(5));
    assert_eq!(at(0xc0, &[0x38], &[0; 8]), wrong(6));

    // LZ4: the length, with the checksum of the header made right.
    let mut input = data("lz4-linked.bin");
    input[6] ^= 1;
    let known = (0..=255).map(|sum| {
        input[14] = sum;
        error(Codec::Lz4, &input)
    });
    let mut found: Vec<_> = known
        .filter(|(wrong, _)| *wrong != Wrong::Checksum)
        .collect();
    assert_eq!(found.pop(), Some((Wrong::Length, 6)));
    assert_eq!(found, []);
}

#[test]
fn a_stream_that_needs_a_dictionary_is_told() {
    // zlib: the header says one is used, and which.
    assert_eq!(
        error(Codec::Zlib, &[0x78, 0xbb, 1, 2, 3, 4, 3, 0]),
        (Wrong::Dictionary, 2)
    );
    let zstd = [0x28, 0xb5, 0x2f, 0xfd, 1, 0x38, 7, 1, 0, 0];
    assert_eq!(error(Codec::Zstd, &zstd), (Wrong::Dictionary, 6));
    let one_segment = [0x28, 0xb5, 0x2f, 0xfd, 0x21, 7, 0, 1, 0, 0];
    assert_eq!(error(Codec::Zstd, &one_segment), (Wrong::Dictionary, 5));
    // LZ4: with the checksum of this header.
    let known = (0..=255u8).map(|sum| {
        error(
            Codec::Lz4,
            &[4, 0x22, 0x4d, 0x18, 0x61, 0x40, 7, 0, 0, 0, sum, 0, 0, 0, 0],
        )
    });
    let found: Vec<_> = known
        .filter(|(wrong, _)| *wrong != Wrong::Checksum)
        .collect();
    assert_eq!(found, [(Wrong::Dictionary, 6)]);
}

#[test]
fn data_that_means_nothing_is_corrupt() {
    // Deflate: a block of no type, a stored block whose two lengths differ,
    // a match that starts before the data.
    assert_eq!(error(Codec::Deflate, &[7]).0, Wrong::Corrupt);
    assert_eq!(error(Codec::Deflate, &[1, 1, 0, 1, 0, 9]).0, Wrong::Corrupt);
    assert_eq!(
        error(Codec::Deflate, &[3, 2, 0, 0, 0, 0]),
        (Wrong::Corrupt, 2)
    );
    // LZ4: a match that starts before the data, in the first block.
    let header = &data("lz4-high.bin")[..7];
    let block = [2, 0, 0, 0, 0x0f, 1, 0, 0, 0, 0];
    let input = [header, &block].concat();
    assert_eq!(error(Codec::Lz4, &input), (Wrong::Corrupt, 7));
    // Zstandard: a block of no type, after a good one.
    let input = [0x28, 0xb5, 0x2f, 0xfd, 0, 0x38, 8, 0, 0, b'w', 7, 0, 0];
    assert_eq!(error(Codec::Zstd, &input), (Wrong::Corrupt, 10));
}

/// Damage is an error or other data, never a crash, and never without end.
#[tag(drawn)]
#[test]
fn damaged_streams_do_not_crash() {
    let files = files();
    let wrong = Cell::new(0);
    drawn(500, 8, |c| {
        let (codec, input) = &files[c.below(files.len())];
        let mut input = input.clone();
        for _ in 0..=c.below(3) {
            let within = c.pick(&[64, input.len()]);
            let at = c.below(input.len().min(within));
            input[at] = c.byte();
        }
        wrong.set(wrong.get() + usize::from(decoded(*codec, &input, 200_000).is_err()));
    });
    assert!(wrong.get() > 200, "{wrong:?}");
}

/// A few bytes that stand for four mebibytes of zeros.
fn bomb(codec: Codec) -> Vec<u8> {
    let bomb = encoded(codec, &vec![0; 4 << 20], &Settings::default());
    assert!(bomb.len() < 100_000, "{codec:?}: {}", bomb.len());
    bomb
}

#[test]
fn a_bomb_is_too_much() {
    for codec in COMPRESSED {
        let bomb = bomb(codec);
        for max in [0, 1000, 1 << 20, (4 << 20) - 1] {
            let error = decoded(codec, &bomb, max).unwrap_err();
            assert_eq!(error.wrong, Wrong::TooMuch, "{codec:?} {max}");
            assert!(error.at <= bomb.len());
            // It stops early, and does not read all of the bomb first.
            assert!(max > 1000 || error.at < bomb.len() / 8, "{codec:?} {max}");
        }
        assert_eq!(decoded(codec, &bomb, 4 << 20).unwrap().1.len(), 4 << 20);
    }
}

/// Nor is room made for more than was accepted, whatever the input holds.
#[test]
fn the_buffer_does_not_grow_past_the_bound() {
    let input = noise(0, 100_000);
    for codec in Codec::ALL {
        let text = encoded(codec, &input, &Settings::default());
        for max in [10, 1000] {
            let mut out = Vec::new();
            assert!(decode(codec, &text, max, &mut out).is_err());
            // A vector may take twice what it is asked for.
            assert!(out.capacity() <= 2 * max, "{codec:?} {}", out.capacity());
        }
    }
}

/// A frame of Zstandard can ask for a window of terabytes, and hold little.
#[test]
fn a_window_wider_than_memory_is_not_made() {
    let mut input = vec![0x28, 0xb5, 0x2f, 0xfd, 0, 0xff];
    input.extend([0x41, 0, 0]);
    input.extend(b"the weft");
    assert_eq!(
        decoded(Codec::Zstd, &input, 8),
        Ok((17, b"the weft".to_vec()))
    );
    // One segment: the size it states is that of its window.
    let mut input = vec![0x28, 0xb5, 0x2f, 0xfd, 0xe0];
    input.extend((1u64 << 60).to_le_bytes());
    input.extend([0x41, 0, 0]);
    input.extend(b"the weft");
    assert_eq!(error(Codec::Zstd, &input), (Wrong::TooMuch, 13));
}

const ZSTD: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
/// The types of block that need no compressor (RFC 8878, 3.1.1.2.2): the
/// bytes as they are, and one byte with the times it is repeated.
const RAW: u32 = 0;
const RUN: u32 = 1;

/// The header of a block (RFC 8878, 3.1.1.2): whether it is the last, its
/// type and its size, on three bytes.
fn block(last: bool, kind: u32, size: usize) -> [u8; 3] {
    let header = (size as u32) << 3 | kind << 1 | u32::from(last);
    let [low, middle, high, _] = header.to_le_bytes();
    [low, middle, high]
}

/// The name of a dictionary is a field of 1, 2 or 4 bytes between the
/// window and the size (RFC 8878, 3.1.1.1 and 3.1.1.1.1.6), and 0 names
/// none (section 5): the frame is read, and what follows the field is read
/// where it stands.
#[test]
fn a_frame_of_zstandard_that_names_dictionary_0_is_read() {
    let weft = [b"the weft".repeat(37), b"warp".to_vec()].concat();
    assert_eq!(weft.len(), 300);
    let blocks = [&block(true, RAW, 300)[..], &weft].concat();
    for (flag, name) in [(1, &[0; 4][..1]), (2, &[0; 4][..2]), (3, &[0; 4])] {
        let frame = |flags: u8, window: &[u8], size: &[u8]| {
            [&ZSTD[..], &[flags | flag], window, name, size, &blocks].concat()
        };
        let whole = |frame: &[u8]| {
            let read = decoded(Codec::Zstd, frame, 300);
            assert!(read == Ok((frame.len(), weft.clone())), "{flag} {read:?}");
        };
        // No size, then a size on two bytes, which count from 256, then
        // one segment, whose size takes the place of the window.
        whole(&frame(0, &[0x38], &[]));
        whole(&frame(0x40, &[0x38], &[44, 0]));
        whole(&frame(0x60, &[], &[44, 0]));
        // A size that is not that of the data is told where the size is.
        let after = 5 + name.len();
        assert_eq!(
            error(Codec::Zstd, &frame(0x40, &[0x38], &[45, 0])),
            (Wrong::Length, after + 1),
            "{flag}"
        );
        assert_eq!(
            error(Codec::Zstd, &frame(0x60, &[], &[45, 0])),
            (Wrong::Length, after),
            "{flag}"
        );
    }
}

/// A frame whose blocks are `count` runs of 128 KiB, the most a block holds
/// (RFC 8878, 3.1.1.2.4), in a window of 8 MiB, which is the one that
/// `data/zstd-19.bin` states: four bytes for each run.
fn runs(count: usize) -> Vec<u8> {
    let mut frame = [&ZSTD[..], &[0, 0x68]].concat();
    for index in 1..=count {
        frame.extend(block(index == count, RUN, 128 << 10));
        frame.push(b'w');
    }
    frame
}

/// The decoder keeps the window of the frame before it gives anything, and
/// a frame states the window it likes (RFC 8878, 3.1.1.1.2). So the window
/// is made as narrow as what is accepted: the smallest power of two that
/// holds it, and a block at least. Too much is then told at the first block
/// that neither the window nor what is accepted can take, and not once the
/// decoder holds all of a bomb.
#[test]
fn a_bomb_of_zstandard_is_stopped_whatever_window_it_states() {
    const BLOCK: usize = 128 << 10;
    let bomb = runs(64);
    for (max, blocks) in [
        // A window of one block: the second is one too many.
        (0, 2),
        (1000, 2),
        (BLOCK - 1, 2),
        // The first block is given, and the third finds no room.
        (BLOCK, 3),
        // A window of two blocks, and room for one more, then for two.
        (BLOCK + 1, 4),
        (2 * BLOCK, 5),
        // A window of four blocks, and room for two more.
        (300_000, 7),
    ] {
        let error = decoded(Codec::Zstd, &bomb, max).unwrap_err();
        let expected = (Wrong::TooMuch, 6 + 4 * blocks);
        assert_eq!((error.wrong, error.at), expected, "{max}");
    }
    // What is accepted is read to its end, in a window that is narrower
    // than the one stated.
    let frame = runs(5);
    let read = decoded(Codec::Zstd, &frame, 5 * BLOCK);
    assert!(read == Ok((frame.len(), vec![b'w'; 5 * BLOCK])));
}

#[test]
fn the_bound_of_base64_and_hex_is_told_where_it_is_passed() {
    let at = |codec, input: &[u8], max| {
        let error = decoded(codec, input, max).unwrap_err();
        (error.wrong, error.at)
    };
    assert_eq!(at(Codec::Base64, b"d2\nVmdA==", 0), (Wrong::TooMuch, 1));
    assert_eq!(at(Codec::Base64, b"d2\nVmdA==", 3), (Wrong::TooMuch, 6));
    assert_eq!(
        decoded(Codec::Base64, b"d2\nVmdA==", 4),
        Ok((9, b"weft".to_vec()))
    );
    assert_eq!(at(Codec::Hex, b"77\n6566", 1), (Wrong::TooMuch, 4));
    assert_eq!(at(Codec::Hex, b"77\n6566", 2), (Wrong::TooMuch, 6));
    assert_eq!(
        decoded(Codec::Hex, b"77\n6566", 3),
        Ok((7, b"wef".to_vec()))
    );
    // What is wrong before the bound is told first.
    assert_eq!(at(Codec::Hex, b"7x6566", 1), (Wrong::Digit, 1));
}

#[test]
fn a_byte_that_is_no_digit_is_told_with_its_place() {
    for (codec, input, at) in [
        (Codec::Base64, &b"d2Vm\nd2V?"[..], 8),
        (Codec::Base64, b"d2Vm d2Vm", 4),
        (Codec::Base64, b"d2Vm\0", 4),
        // Each alphabet refuses the other.
        (Codec::Base64, b"ab-_", 2),
        (Codec::Base64Url, b"ab+/", 2),
        (Codec::Hex, b"0g", 1),
        (Codec::Hex, b"0123\n45 67", 7),
        (Codec::Hex, b"0x10", 1),
    ] {
        let text = String::from_utf8_lossy(input);
        assert_eq!(error(codec, input), (Wrong::Digit, at), "{text}");
    }
    let every = |codec: Codec| {
        let digit = |byte: &u8| decoded(codec, &[*byte; 4], 9).is_ok();
        (0..=255).filter(digit).map(char::from).collect::<String>()
    };
    let letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let breaks = |more: &str| {
        let mut all: Vec<char> = format!("\n\r0123456789{more}").chars().collect();
        all.sort();
        all.into_iter().collect::<String>()
    };
    let small = letters.to_lowercase();
    assert_eq!(every(Codec::Base64), breaks(&format!("+/{letters}{small}")));
    assert_eq!(
        every(Codec::Base64Url),
        breaks(&format!("-_{letters}{small}"))
    );
    assert_eq!(every(Codec::Hex), breaks("ABCDEFabcdef"));
}

#[test]
fn padding_is_whole_or_absent() {
    let good = |text: &[u8]| decoded(Codec::Base64, text, 100).unwrap().1;
    assert_eq!(good(b"dw=="), b"w");
    assert_eq!(good(b"dw"), b"w");
    assert_eq!(good(b"d2U="), b"we");
    assert_eq!(good(b"d2U"), b"we");
    assert_eq!(good(b"dw=\n=\n"), b"w");
    // Unused bits that are not zero: an encoder should not, and some do.
    assert_eq!(good(b"dx=="), b"w");
    assert_eq!(good(b"d2V="), b"we");
    for (text, at) in [
        (&b"dw="[..], 3),
        (b"dw===", 4),
        (b"d2U==", 4),
        (b"d2Vm=", 4),
        (b"d===", 1),
        (b"=", 0),
        (b"d=w=", 1),
        (b"dw=\nw", 4),
        (b"dw==dw==", 4),
    ] {
        let name = String::from_utf8_lossy(text);
        assert_eq!(error(Codec::Base64, text), (Wrong::Padding, at), "{name}");
    }
    assert_eq!(error(Codec::Base64, b"d2Vmd"), (Wrong::Truncated, 5));
    assert_eq!(error(Codec::Hex, b"776"), (Wrong::Truncated, 3));
}

#[test]
fn a_setting_the_encoder_does_not_take_is_refused_by_name() {
    let none = Settings::default();
    let told = |codec, settings: Settings<'_>| encode(codec, b"", &settings, &mut Vec::new());
    let knob = |knob| Err(Refused::Knob(knob));
    let value = |knob| Err(Refused::Value(knob));
    let effort = |n| Settings {
        effort: Some(n),
        ..none
    };
    let window = |n| Settings {
        window: Some(n),
        ..none
    };
    let memory = |n| Settings {
        memory: Some(n),
        ..none
    };
    let strategy = |n| Settings {
        strategy: Some(n),
        ..none
    };
    let upper = Settings {
        upper: Some(true),
        ..none
    };
    let padding = Settings {
        padding: Some(true),
        ..none
    };
    let line_width = Settings {
        line_width: Some(4),
        ..none
    };
    let line_end = |end| Settings {
        line_end: Some(end),
        ..none
    };

    let one_of_each = [
        (Knob::Padding, padding),
        (Knob::LineWidth, line_width),
        (Knob::LineEnd, line_end(b"\r\n")),
        (Knob::Upper, upper),
        (Knob::Effort, effort(5)),
        (Knob::Window, window(12)),
        (Knob::Memory, memory(5)),
        (Knob::Strategy, strategy(1)),
    ];
    for codec in Codec::ALL {
        for (one, settings) in one_of_each {
            let expected = if codec.knobs().contains(&one) {
                Ok(())
            } else {
                knob(one)
            };
            assert_eq!(told(codec, settings), expected, "{codec:?}");
        }
    }
    assert_eq!(told(Codec::Lz4, effort(1)), knob(Knob::Effort));
    assert_eq!(told(Codec::Zstd, window(20)), knob(Knob::Window));
    assert_eq!(told(Codec::Base64, upper), knob(Knob::Upper));
    assert_eq!(told(Codec::Hex, padding), knob(Knob::Padding));

    for (settings, low, high, name) in [
        (
            &effort as &dyn Fn(i32) -> Settings<'static>,
            0,
            9,
            Knob::Effort,
        ),
        (&window, 9, 15, Knob::Window),
        (&memory, 1, 9, Knob::Memory),
        (&strategy, 0, 4, Knob::Strategy),
    ] {
        for codec in [Codec::Zlib, Codec::Gzip, Codec::Deflate] {
            let low = if codec == Codec::Zlib && name == Knob::Window {
                8
            } else {
                low
            };
            assert_eq!(told(codec, settings(low)), Ok(()));
            assert_eq!(told(codec, settings(high)), Ok(()));
            assert_eq!(told(codec, settings(low - 1)), value(name));
            assert_eq!(told(codec, settings(high + 1)), value(name));
        }
    }
    for end in [&b""[..], b" ", b"\n#"] {
        assert_eq!(told(Codec::Hex, line_end(end)), value(Knob::LineEnd));
    }
    // What was in the buffer stays there.
    let mut out = b"before".to_vec();
    assert!(encode(Codec::Lz4, &rows(1), &effort(1), &mut out).is_err());
    assert_eq!(out, b"before");
}

#[test]
fn a_codec_is_a_number_and_what_is_wrong_is_told_in_words() {
    for (number, codec) in Codec::ALL.into_iter().enumerate() {
        assert_eq!(codec as usize, number);
    }
    let error = decoded(Codec::Hex, b"0g", 1).unwrap_err();
    assert_eq!(error.to_string(), "a byte that is not a digit, at byte 1");
    for (refused, told) in [
        (
            Refused::Knob(Knob::Upper),
            "this encoder has no setting Upper",
        ),
        (
            Refused::Value(Knob::LineEnd),
            "this encoder does not take this value of LineEnd",
        ),
    ] {
        assert_eq!(refused.to_string(), told);
    }
}

/// A block of Snappy states its length first. No room is made for one that
/// is more than accepted, or that its bytes cannot hold.
#[test]
fn a_block_of_snappy_that_claims_too_much_is_refused() {
    // Four mebibytes, then nothing.
    let claim = [0x80, 0x80, 0x80, 0x02];
    for (max, wrong) in [(1000, Wrong::TooMuch), (1 << 30, Wrong::Corrupt)] {
        let mut out = Vec::new();
        let error = decode(Codec::Snappy, &claim, max, &mut out).unwrap_err();
        assert_eq!((error.wrong, out.capacity()), (wrong, 0));
    }
    let zeros = encoded(Codec::Snappy, &vec![0; 4 << 20], &Settings::default());
    let error = decoded(Codec::Snappy, &zeros, (4 << 20) - 1).unwrap_err();
    assert_eq!(error.wrong, Wrong::TooMuch);
    let back = decoded(Codec::Snappy, &zeros, 4 << 20).unwrap();
    assert_eq!((back.0, back.1.len()), (zeros.len(), 4 << 20));
    for (input, wrong) in [
        (&b""[..], Wrong::Truncated),
        (&[0xff; 12], Wrong::Header),
        // Two bytes stated, one given.
        (&[2, 0, b'a'], Wrong::Corrupt),
    ] {
        assert_eq!(error_of(input), wrong, "{input:?}");
    }
}

fn error_of(input: &[u8]) -> Wrong {
    decoded(Codec::Snappy, input, 1000).unwrap_err().wrong
}

/// No room is made for more than the bytes of a block of LZ4 can hold.
#[test]
fn a_block_of_lz4_takes_the_room_it_can_fill() {
    let zeros = encoded(Codec::Lz4Block, &vec![0; 4 << 20], &Settings::default());
    let error = decoded(Codec::Lz4Block, &zeros, (4 << 20) - 1).unwrap_err();
    assert_eq!(error.wrong, Wrong::TooMuch);
    let back = decoded(Codec::Lz4Block, &zeros, 4 << 20).unwrap();
    assert_eq!((back.0, back.1.len()), (zeros.len(), 4 << 20));
    let mut out = Vec::new();
    // Two bytes with no copy.
    let read = decode(Codec::Lz4Block, b"\x20ab", 1 << 30, &mut out);
    assert_eq!((read, &out[..]), (Ok(3), &b"ab"[..]));
    assert!(out.capacity() < 1 << 12, "{}", out.capacity());
    for (input, wrong) in [
        (&b""[..], Wrong::Truncated),
        // Two bytes said, one given.
        (b"\x20a", Wrong::Corrupt),
        // A copy from before the start.
        (b"\x10a\x05\x00", Wrong::Corrupt),
    ] {
        let error = decoded(Codec::Lz4Block, input, 1000).unwrap_err();
        assert_eq!(error.wrong, wrong, "{input:?}");
    }
}
