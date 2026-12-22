//! Base64 and hex written by trame, with no `unsafe`: slower than the crates
//! kept, so they are only here, to be measured again (`benches/codecs.rs`) and to
//! check the crates (`tests/properties.rs`).
//!
//! The digits are on one line here: no line break, no padding but at the end.
//! `None` is a byte or a length that is not right.

const NONE: u32 = 0x8000_0000;

const fn digits(url: bool) -> [u8; 64] {
    let from = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut digits = *from;
    if url {
        digits[62] = b'-';
        digits[63] = b'_';
    }
    digits
}

/// The two digits of every twelve bits.
const fn pairs(url: bool) -> [[u8; 2]; 4096] {
    let digits = digits(url);
    let mut pairs = [[0; 2]; 4096];
    let mut at = 0;
    while at < 4096 {
        pairs[at] = [digits[at >> 6], digits[at & 63]];
        at += 1;
    }
    pairs
}

/// What each byte gives at each of the four places of a group.
const fn places(url: bool) -> [[u32; 256]; 4] {
    let digits = digits(url);
    let mut places = [[NONE; 256]; 4];
    let mut value = 0;
    while value < 64 {
        let byte = digits[value] as usize;
        places[0][byte] = (value as u32) << 18;
        places[1][byte] = (value as u32) << 12;
        places[2][byte] = (value as u32) << 6;
        places[3][byte] = value as u32;
        value += 1;
    }
    places
}

static PAIRS: [[[u8; 2]; 4096]; 2] = [pairs(false), pairs(true)];
static PLACES: [[[u32; 256]; 4]; 2] = [places(false), places(true)];

pub fn base64_encode(input: &[u8], url: bool, out: &mut Vec<u8>) {
    let pairs = &PAIRS[usize::from(url)];
    let start = out.len();
    out.resize(start + input.len().div_ceil(3) * 4, 0);
    let out = &mut out[start..];
    // Twelve bytes at a time come from two overlapping words of eight.
    let (mut from, mut to) = (0, 0);
    while let Some(group) = input.get(from..from + 8) {
        let word = u64::from_be_bytes(group.try_into().unwrap());
        let text: &mut [u8; 8] = (&mut out[to..to + 8]).try_into().unwrap();
        text[..2].copy_from_slice(&pairs[(word >> 52) as usize & 4095]);
        text[2..4].copy_from_slice(&pairs[(word >> 40) as usize & 4095]);
        text[4..6].copy_from_slice(&pairs[(word >> 28) as usize & 4095]);
        text[6..].copy_from_slice(&pairs[(word >> 16) as usize & 4095]);
        (from, to) = (from + 6, to + 8);
    }
    for (group, text) in input[from..].chunks(3).zip(out[to..].chunks_exact_mut(4)) {
        let byte = |at: usize| u32::from(group.get(at).copied().unwrap_or(0));
        let word = byte(0) << 16 | byte(1) << 8 | byte(2);
        text[..2].copy_from_slice(&pairs[(word >> 12) as usize]);
        text[2..].copy_from_slice(&pairs[word as usize & 4095]);
        text[group.len() + 1..].fill(b'=');
    }
}

pub fn base64_decode(input: &[u8], url: bool, out: &mut Vec<u8>) -> Option<()> {
    let places = &PLACES[usize::from(url)];
    let digits = match input {
        [start @ .., b'=', b'='] if input.len().is_multiple_of(4) => start,
        [start @ .., b'='] if input.len().is_multiple_of(4) => start,
        all => all,
    };
    let left = [0, usize::MAX, 1, 2][digits.len() % 4];
    if left == usize::MAX {
        return None;
    }
    let start = out.len();
    out.resize(start + digits.len() / 4 * 3 + left, 0);
    let bytes = &mut out[start..];
    let word = |group: &[u8; 4]| {
        places[0][group[0] as usize]
            | places[1][group[1] as usize]
            | places[2][group[2] as usize]
            | places[3][group[3] as usize]
    };
    let mut bad = 0;
    let (groups, rest) = digits.as_chunks::<4>();
    let (whole, last) = bytes.split_at_mut(groups.len() * 3);
    let mut eights = groups.chunks_exact(2);
    let mut sixes = whole.chunks_exact_mut(6);
    for (pair, six) in (&mut eights).zip(&mut sixes) {
        let (a, b) = (word(&pair[0]), word(&pair[1]));
        bad |= a | b;
        let all = (u64::from(a) << 24 | u64::from(b)) << 16;
        six.copy_from_slice(&all.to_be_bytes()[..6]);
    }
    for (group, three) in eights
        .remainder()
        .iter()
        .zip(sixes.into_remainder().chunks_exact_mut(3))
    {
        let word = word(group);
        bad |= word;
        three.copy_from_slice(&word.to_be_bytes()[1..]);
    }
    if !rest.is_empty() {
        // `A` stands for no bit.
        let mut group = [b'A'; 4];
        group[..rest.len()].copy_from_slice(rest);
        let word = word(&group);
        bad |= word;
        last.copy_from_slice(&word.to_be_bytes()[1..1 + left]);
    }
    (bad & NONE == 0).then_some(())
}

pub fn hex_encode(input: &[u8], upper: bool, out: &mut Vec<u8>) {
    let gap = if upper {
        b'A' - b'9' - 1
    } else {
        b'a' - b'9' - 1
    };
    let digit = |half: u8| half + b'0' + if half > 9 { gap } else { 0 };
    let start = out.len();
    out.resize(start + 2 * input.len(), 0);
    let (text, _) = out[start..].as_chunks_mut::<2>();
    for (two, byte) in text.iter_mut().zip(input) {
        *two = [digit(byte >> 4), digit(byte & 15)];
    }
}

pub fn hex_decode(input: &[u8], out: &mut Vec<u8>) -> Option<()> {
    // The value of a digit, and a high bit where it is none: no branch and
    // no table, so that the compiler makes vectors of it.
    let half = |digit: u8| {
        let number = digit.wrapping_sub(b'0');
        let letter = (digit | 0x20).wrapping_sub(b'a');
        let value = if number < 10 {
            number
        } else {
            letter.wrapping_add(10)
        };
        let bad = if number < 10 || letter < 6 { 0u8 } else { 0xff };
        (value, bad)
    };
    if input.len() % 2 == 1 {
        return None;
    }
    let start = out.len();
    out.resize(start + input.len() / 2, 0);
    let mut bad = 0;
    let (blocks, rest) = input.as_chunks::<32>();
    let (bytes, last) = out[start..].as_chunks_mut::<16>();
    for (block, bytes) in blocks.iter().zip(bytes) {
        let mut values = [0u8; 32];
        let mut wrong = 0;
        for (value, digit) in values.iter_mut().zip(block) {
            let (half, not) = half(*digit);
            *value = half;
            wrong |= not;
        }
        bad |= wrong;
        for (byte, two) in bytes.iter_mut().zip(values.as_chunks::<2>().0) {
            let two = u16::from_le_bytes(*two);
            *byte = (two << 4 | two >> 8) as u8;
        }
    }
    for (byte, two) in last.iter_mut().zip(rest.as_chunks::<2>().0) {
        let ((high, a), (low, b)) = (half(two[0]), half(two[1]));
        *byte = high << 4 | low;
        bad |= a | b;
    }
    (bad == 0).then_some(())
}
