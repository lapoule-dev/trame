//! The inputs of the benches: generated, each from a seed of its own, so
//! that a bench reads the same bytes on every machine and as another does.

use base64::Engine;

/// xorshift64*, the generator of the tests: small, fixed, good enough.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() >> 11) as usize % bound
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const WORDS: &[&str] = &[
    "trame", "fil", "navette", "lisse", "peigne", "ensouple", "duite", "armure", "sergé", "satin",
    "toile", "chaîne", "lin", "laine", "soie", "coton", "a", "de", "le", "et",
];
const ASCII_WORDS: &[&str] = &[
    "warp", "weft", "shuttle", "heddle", "reed", "beam", "pick", "weave", "twill", "satin",
    "plain", "thread", "linen", "wool", "silk", "cotton", "a", "of", "the", "and",
];

fn words(rng: &mut Rng, from: &[&str], count: usize) -> String {
    (0..count)
        .map(|_| rng.pick(from))
        .collect::<Vec<_>>()
        .join(" ")
}

/// An array of records, as an API would return it.
pub fn json_text(size: usize, pretty: bool) -> Vec<u8> {
    let mut rng = Rng(0x6a73_6f6e);
    let (nl, pad, pad2, colon) = if pretty {
        ("\n", "  ", "    ", ": ")
    } else {
        ("", "", "", ":")
    };
    let mut out = String::from("[");
    let mut first = true;
    while out.len() < size {
        if !first {
            out.push(',');
        }
        first = false;
        let tags: Vec<String> = (0..rng.below(5))
            .map(|_| format!("\"{}\"", rng.pick(WORDS)))
            .collect();
        let fields = [
            format!("\"id\"{colon}{}", rng.below(1_000_000)),
            format!("\"name\"{colon}\"{}\"", words(&mut rng, WORDS, 2)),
            format!(
                "\"note\"{colon}\"{} \\\"{}\\\"\\n\\u00e9\"",
                words(&mut rng, WORDS, 6),
                rng.pick(WORDS)
            ),
            format!(
                "\"active\"{colon}{}",
                ["true", "false", "null"][rng.below(3)]
            ),
            format!(
                "\"score\"{colon}-{}.{}e{}",
                rng.below(1000),
                rng.below(100),
                rng.below(20)
            ),
            format!("\"tags\"{colon}[{}]", tags.join(",")),
            format!(
                "\"place\"{colon}{{\"street\"{colon}\"{} {}\",\"geo\"{colon}[{}.{},{}.{}]}}",
                rng.below(200),
                words(&mut rng, WORDS, 3),
                rng.below(90),
                rng.below(100_000),
                rng.below(180),
                rng.below(100_000)
            ),
        ];
        out.push_str(&format!(
            "{nl}{pad}{{{nl}{pad2}{}{nl}{pad}}}",
            fields.join(&format!(",{nl}{pad2}"))
        ));
    }
    out.push_str(nl);
    out.push(']');
    out.push_str(nl);
    out.into_bytes()
}

/// Records in the block style that emitters write.
pub fn yaml_text(size: usize) -> Vec<u8> {
    let mut rng = Rng(0x7961_6d6c);
    let mut out = String::from("# generated\n---\nrecords:\n");
    while out.len() < size {
        out.push_str(&format!("  - id: {}\n", rng.below(1_000_000)));
        out.push_str(&format!(
            "    name: '{}'\n",
            words(&mut rng, ASCII_WORDS, 2)
        ));
        out.push_str(&format!(
            "    title: \"{} \\\"{}\\\"\"\n",
            words(&mut rng, ASCII_WORDS, 3),
            rng.pick(ASCII_WORDS)
        ));
        out.push_str(&format!(
            "    note: {}  # {}\n",
            words(&mut rng, ASCII_WORDS, 6),
            rng.pick(ASCII_WORDS)
        ));
        out.push_str("    tags:\n");
        for _ in 0..1 + rng.below(4) {
            out.push_str(&format!("      - {}\n", rng.pick(ASCII_WORDS)));
        }
        out.push_str("    place:\n");
        out.push_str(&format!(
            "      street: {} {}\n",
            rng.below(200),
            words(&mut rng, ASCII_WORDS, 3)
        ));
        out.push_str(&format!("      zip: {}\n\n", 10_000 + rng.below(89_999)));
    }
    out.into_bytes()
}

/// Lines of words, some long, some empty.
pub fn ascii_text(size: usize) -> Vec<u8> {
    let mut rng = Rng(0x61_7363_6969);
    let mut out = String::new();
    while out.len() < size {
        let count = rng.below(24);
        out.push_str(&words(&mut rng, ASCII_WORDS, count));
        out.push('\n');
    }
    out.into_bytes()
}

pub fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut rng = Rng(seed);
    (0..len).map(|_| rng.next() as u8).collect()
}

/// An image that neither compresses to nothing nor is pure noise.
fn pixels(side: usize) -> Vec<u8> {
    let mut rng = Rng(0x69_6d61_6765);
    let mut out = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let grain = (rng.next() >> 58) as usize;
            out.extend([
                (x / 4 + grain) as u8,
                (y / 4 + grain) as u8,
                ((x + y) / 8 + grain) as u8,
            ]);
        }
    }
    out
}

pub fn png_file(side: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, side as u32, side as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels(side)).unwrap();
    writer.finish().unwrap();
    out
}

pub fn jpeg_file(side: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut out, 90);
    encoder.set_restart_interval(64);
    encoder
        .encode(
            &pixels(side),
            side as u16,
            side as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .unwrap();
    out
}

/// 16-bit mono PCM.
pub fn wav_file(samples: usize) -> Vec<u8> {
    let data = noise(0x77_6176, samples * 2);
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    for field in [1u16, 1] {
        out.extend(field.to_le_bytes());
    }
    out.extend(44_100u32.to_le_bytes());
    out.extend(88_200u32.to_le_bytes());
    for field in [2u16, 16] {
        out.extend(field.to_le_bytes());
    }
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

/// About how many bytes of text, and how many pixels a picture has on a
/// side: a mebibyte or so, or as little as shows that a bench still runs.
pub fn sizes(quick: bool) -> (usize, usize) {
    match quick {
        true => (4 << 10, 32),
        false => (1 << 20, 1024),
    }
}

/// Noise in base64, on one line, padded.
pub fn base64_text(size: usize) -> Vec<u8> {
    let raw = noise(0x62_3634, size / 4 * 3 - 1);
    base64::engine::general_purpose::STANDARD.encode(raw).into()
}
