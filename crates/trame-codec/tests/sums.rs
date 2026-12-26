//! Checksums held to known values, and to their definitions.

use trame_codec::sums::{Algorithm, Sum, sum};
use trame_testing::drawn::drawn;
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

fn shown(sum: Sum) -> String {
    match sum {
        Sum::Number(number) => format!("{number:x}"),
        Sum::Bytes(bytes) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        Sum::Unknown => "unknown".into(),
    }
}

/// Each line: the names, the bytes, what the first of them is worth.
#[test]
fn an_algorithm_gives_the_values_that_are_known() {
    table(
        "
        ## `check` of the catalogue of CRCs of Greg Cook: the one of `123456789`.
        crc32 => '123456789' => cbf43926
        crc32c => '123456789' => e3069283
        crc32-bzip2 => '123456789' => fc891918
        crc32-ogg => '123456789' => 89a1897f
        crc16-arc => '123456789' => bb3d
        crc16-modbus => '123456789' => 4b37
        crc16-umts => '123456789' => fee8
        crc16-xmodem => '123456789' => 31c3
        crc16-ccitt => '123456789' => 29b1
        crc16-kermit => '123456789' => 2189
        crc16-x25 => '123456789' => 906e
        ## Annex D of the specification of PNG, and RFC 1950.
        crc32 => 'IEND' => ae426082
        adler32 => => 1
        adler32 => 'Wikipedia' => 11e60398
        ## The example of RFC 1071, section 3, and a header of IPv4.
        internet => 0001 f203 f4f5 f6f7 => 220d
        internet => 4500 0073 0000 4000 4011 0000 c0a8 0001 c0a8 00c7 => b861
        internet => => ffff
        internet => ffff => 0
        internet => 01 => feff
        sum => ff*300 => 12ad4
        sum-u2le => 0102 03 => 204
        sum-u2be => 0102 03 => 402
        sum-u4le => 01020304 05 => 4030206
        sum-u4be => ffffffff*2 05 => 204fffffe
        xor => 0102 ff => fc
        xor-u2le => 0102 03 => 202
        xor-u2be => 0102 03 => 202
        xor-u2be => 0102 0304 => 206
        xor-u4le => 01020304 05 => 4030204
        xor-u4be => 01020304 05 => 4020304
        ## RFC 1321, and FIPS 180 for `abc`.
        md5 => 'abc' => 900150983cd24fb0d6963f7d28e17f72
        sha1 => 'abc' => a9993e364706816aba3e25717850c26c9cd0d89d
        sha256 => 'abc' => ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
        sha512 => 'abc' => ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f
        sha512-start16 => 'abc' => ddaf35a193617abacc417349ae204131
        ## One that is said not to be known.
        unknown => 'abc' => unknown
        ",
        |cells| {
            let algorithm = Algorithm::named(cells[0]).expect("a name");
            shown(sum(algorithm, &bytes(cells[1])))
        },
    );
}

#[test]
fn each_algorithm_has_its_number_and_its_name() {
    for (number, (algorithm, name)) in Algorithm::ALL.into_iter().enumerate() {
        assert_eq!(algorithm as usize, number);
        assert_eq!(Algorithm::numbered(number as u8), Some(algorithm));
        assert_eq!(Algorithm::named(name), Some(algorithm));
        assert_eq!(algorithm.name(), name);
        let digest = !matches!(sum(algorithm, b""), Sum::Number(_));
        assert_eq!(algorithm.is_digest(), digest, "{name}");
    }
    assert_eq!(Algorithm::named("crc"), None);
    assert_eq!(Algorithm::numbered(Algorithm::ALL.len() as u8), None);
}

/// A CRC, bit after bit: its width, its polynomial, what it starts from,
/// whether bits are taken from the lowest, and what it is complemented with.
type Bits = (u32, u32, u32, bool, u32);

fn bit_by_bit((width, polynomial, start, lowest, last): Bits, bytes: &[u8]) -> u32 {
    let turned = |bits: u32, width: u32| bits.reverse_bits() >> (32 - width);
    let mut crc = start;
    for byte in bytes {
        let byte = match lowest {
            true => turned(u32::from(*byte), 8),
            false => u32::from(*byte),
        };
        crc ^= byte << (width - 8);
        for _ in 0..8 {
            let high = (crc >> (width - 1)) & 1;
            crc = ((crc << 1) ^ (high * polynomial)) & (u32::MAX >> (32 - width));
        }
    }
    last ^ if lowest { turned(crc, width) } else { crc }
}

#[tag(drawn)]
#[test]
fn a_crc_is_what_its_definition_says_of_any_bytes() {
    const ONES: u32 = u32::MAX;
    let all: [(Algorithm, Bits); 11] = [
        (Algorithm::Crc32, (32, 0x04c1_1db7, ONES, true, ONES)),
        (Algorithm::Crc32c, (32, 0x1edc_6f41, ONES, true, ONES)),
        (Algorithm::Crc32Bzip2, (32, 0x04c1_1db7, ONES, false, ONES)),
        (Algorithm::Crc32Ogg, (32, 0x04c1_1db7, 0, false, 0)),
        (Algorithm::Crc16Arc, (16, 0x8005, 0, true, 0)),
        (Algorithm::Crc16Modbus, (16, 0x8005, 0xffff, true, 0)),
        (Algorithm::Crc16Umts, (16, 0x8005, 0, false, 0)),
        (Algorithm::Crc16Xmodem, (16, 0x1021, 0, false, 0)),
        (Algorithm::Crc16Ccitt, (16, 0x1021, 0xffff, false, 0)),
        (Algorithm::Crc16Kermit, (16, 0x1021, 0, true, 0)),
        (Algorithm::Crc16X25, (16, 0x1021, 0xffff, true, 0xffff)),
    ];
    drawn(200, 80, |c| {
        let long = c.below(300);
        let bytes: Vec<u8> = (0..long).map(|_| c.below(256) as u8).collect();
        for (algorithm, bits) in all {
            let expected = Sum::Number(bit_by_bit(bits, &bytes).into());
            assert_eq!(sum(algorithm, &bytes), expected, "{algorithm:?} {bytes:?}");
        }
    });
}

/// Longer than what is added at once, with a last word that is not whole.
#[tag(drawn)]
#[test]
fn a_sum_is_that_of_each_word_of_any_bytes() {
    let all = [
        (Algorithm::Sum, 1, false),
        (Algorithm::SumU2Le, 2, false),
        (Algorithm::SumU2Be, 2, true),
        (Algorithm::SumU4Le, 4, false),
        (Algorithm::SumU4Be, 4, true),
    ];
    drawn(60, 80, |c| {
        let long = c.below(3) * (1 << 16) + c.below(9);
        let (start, step) = (c.below(256), c.below(256));
        let bytes: Vec<u8> = (0..long).map(|at| (start + at * step) as u8).collect();
        for (algorithm, wide, is_high_first) in all {
            let place = |at: usize| match is_high_first {
                true => wide - 1 - at % wide,
                false => at % wide,
            };
            let each = bytes.iter().enumerate();
            let each = each.map(|(at, byte)| u128::from(*byte) << (8 * place(at)));
            let expected = Sum::Number(each.sum());
            assert_eq!(sum(algorithm, &bytes), expected, "{algorithm:?} {long}");
        }
    });
}
