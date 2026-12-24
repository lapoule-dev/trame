//! Floats worked out by every engine: compiled code finds the fields and
//! the data that the reference engine finds, on floats of every kind, in
//! files that match and in files that do not.
//!
//! The descriptions and the bytes of Kaitai's test suite and the
//! description of its gallery are read from their submodules when they are
//! there. The other descriptions are written for this file.

use std::fs;
use std::path::{Path, PathBuf};

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Engine::ALL.map(|engine| {
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// How far these bytes are read and their data, which every engine gives
/// with the same fields: nothing when they do not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<(usize, String)> {
    let [first, others @ ..] = parsers.each_ref();
    let fields = first.fields(input);
    let data = first.parse(input).unwrap();
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(other.fields(input), fields, "{engine:?} on {input:02x?}");
        assert_eq!(
            other.parse(input).unwrap(),
            data,
            "{engine:?} on {input:02x?}"
        );
    }
    data
}

struct Drawn(u64);

impl Drawn {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    /// A float of every kind: small ones that count bytes, the edges of
    /// what an integer holds, zeros, infinities, what is no number with
    /// either sign and any bits, the smallest and the greatest, and any
    /// bits at all.
    fn float(&mut self) -> f64 {
        const EDGES: [u64; 12] = [
            0x7ff8_0000_0000_0000,
            0xfff8_0000_0000_0000,
            0x7ff0_0000_0000_0001,
            0xffff_ffff_ffff_ffff,
            0x7ff4_0000_dead_beef,
            0x0000_0000_0000_0001,
            0x8000_0000_0000_0001,
            0x000f_ffff_ffff_ffff,
            0x7fef_ffff_ffff_ffff,
            0xffef_ffff_ffff_ffff,
            0x43e0_0000_0000_0000,
            0xc3e0_0000_0000_0000,
        ];
        let any = self.next();
        match any % 20 {
            0..=6 => (self.next() % 9) as f64 / 2.0,
            7 => -((self.next() % 9) as f64) / 2.0,
            8 => 0.0,
            9 => -0.0,
            10 => f64::INFINITY,
            11 => f64::NEG_INFINITY,
            12..=14 => f64::from_bits(EDGES[(self.next() % 12) as usize]),
            15 => 9_223_372_036_854_774_784.0,
            16 => -9_223_372_036_854_777_856.0,
            17 => (self.next() as i64 >> (self.next() % 60)) as f64,
            18 => 0.1 * (self.next() % 50) as f64,
            _ => f64::from_bits(self.next() << 16 | self.next()),
        }
    }

    /// The same of four bytes, with bits that no float of eight bytes
    /// makes when it is narrowed.
    fn single(&mut self) -> f32 {
        match self.next() % 8 {
            0 => f32::from_bits(0x7fa0_0001),
            1 => f32::from_bits(0xffc1_2345),
            2 => f32::from_bits(self.next() as u32),
            3 => f32::from_bits(1 + (self.next() % 3) as u32),
            4 => f32::MAX,
            _ => self.float() as f32,
        }
    }

    /// The bytes of a file: `layout` says what each part is, and a few
    /// more follow, or the last are missing.
    fn input(&mut self, layout: &str) -> Vec<u8> {
        let mut input = Vec::new();
        for part in layout.chars() {
            match part {
                // A float of eight bytes, of either order.
                'd' => input.extend(self.float().to_le_bytes()),
                'D' => input.extend(self.float().to_be_bytes()),
                // A float of four bytes.
                'f' => input.extend(self.single().to_le_bytes()),
                'F' => input.extend(self.single().to_be_bytes()),
                // A small number, and a wide one near what a float holds.
                'n' => input.push((self.next() % 5) as u8),
                'w' => {
                    let wide = match self.next() % 4 {
                        0 => (1_i64 << 53) + (self.next() % 5) as i64 - 2,
                        1 => i64::MAX - (self.next() % 3) as i64,
                        2 => self.next() as i64,
                        _ => (self.next() % 9) as i64 - 4,
                    };
                    input.extend(wide.to_le_bytes());
                }
                _ => unreachable!("{part}"),
            }
        }
        match self.next() % 8 {
            0 => {
                let less = input.len() - (self.next() % 3) as usize;
                input.truncate(less);
            }
            more => input.extend((1..more).map(|byte| byte as u8)),
        }
        input
    }
}

/// One description for each way a float is worked out, with the layout of
/// the bytes it reads.
const DESCRIPTIONS: [(&str, &str); 12] = [
    // The four operations, each compared with a float that is read.
    (
        "ddd",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: f8\n  - id: b\n    type: f8\n  \
         - id: c\n    type: f8\n  - id: sum\n    size: 'a + b >= c ? 1 : 0'\n  - id: less\n    \
         size: 'a - b < c ? 1 : 0'\n  - id: times\n    size: 'a * b == c ? 1 : 0'\n  \
         - id: by\n    size: 'a / b != c ? 1 : 0'\n",
    ),
    // Floats of four bytes and of the other order.
    (
        "fFD",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: f4\n  - id: b\n    type: f4be\n  \
         - id: c\n    type: f8be\n  - id: x\n    size: 'a * b > c ? 1 : 0'\n  - id: y\n    \
         size: '(a / b <= c or a != a) ? 1 : 0'\n  - id: z\n    size: 'a == b ? 1 : 0'\n",
    ),
    // Cut to an integer: as many bytes as a float says.
    (
        "d",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: f8\n  - id: body\n    \
         size: a.to_i\n",
    ),
    (
        "F",
        "meta:\n  id: t\n  endian: be\nseq:\n  - id: a\n    type: f4\n  - id: body\n    \
         size: (a * 2).to_i\n",
    ),
    // An integer that meets a float.
    (
        "wd",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: n\n    type: s8\n  - id: a\n    type: f8\n  \
         - id: x\n    size: 'n < a ? 1 : 0'\n  - id: y\n    size: 'n == a ? 1 : 0'\n  \
         - id: z\n    size: (n + a).to_i & 3\n  - id: v\n    size: (a / n * 2).to_i & 1\n",
    ),
    // One float or another, and a float negated.
    (
        "ndd",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: f8\n  \
         - id: b\n    type: f8\n  - id: x\n    size: '(n % 2 == 0 ? -a : b).to_i & 3'\n  \
         - id: y\n    size: '1 / -a < 0 ? 1 : 0'\n  - id: z\n    \
         size: 'n == 1 ? a.to_i & 1 : 1'\n",
    ),
    // A float handed to a structure, and one given back.
    (
        "fnd",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: f4\n  - id: n\n    type: u1\n  \
         - id: sub\n    type: sub(a * 2, n)\n  - id: x\n    size: 'sub.sum > 4.5 ? 1 : 0'\n  \
         - id: y\n    size: sub.more.to_i & 1\ntypes:\n  sub:\n    params:\n      - id: p\n        \
         type: f8\n      - id: k\n        type: f8\n    seq:\n      - id: more\n        \
         type: f8\n      - id: body\n        size: (p + more + k).to_i & 3\n    instances:\n      \
         sum:\n        value: p + more\n",
    ),
    // An element of an array of floats.
    (
        "nfff",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: n\n    type: u1\n  - id: reals\n    \
         type: f4\n    repeat: expr\n    repeat-expr: 3\n  - id: x\n    size: reals[n].to_i & 3\n  \
         - id: y\n    size: 'reals.first < reals.last ? 1 : 0'\n",
    ),
    // Floats read until one says so.
    (
        "ddd",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: reals\n    type: f8\n    repeat: until\n    \
         repeat-until: _ > 1.0 or _ != _\n  - id: x\n    size: 'reals.last > 2 ? 1 : 0'\n",
    ),
    // What is checked of a float by an expression and by numbers.
    (
        "ff",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: f4\n    valid:\n      \
         expr: _ >= 0.5 and _ < 100\n  - id: b\n    type: f4\n    valid:\n      min: -2.5\n      \
         max: 4.0\n  - id: body\n    size: (a + b).to_i & 3\n",
    ),
    // Computed instances, one of them under a condition, and a float of
    // the structure above.
    (
        "ndf",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: f8\n  \
         - id: sub\n    type: sub\n  - id: x\n    size: 'n == 1 ? whole & 3 : 1'\ninstances:\n  \
         more:\n    value: a + n\n  twice:\n    value: more * 2\n  whole:\n    \
         value: twice.to_i\n    if: n == 1\ntypes:\n  sub:\n    seq:\n      - id: b\n        \
         type: f4\n      - id: y\n        size: '_parent.twice > b ? 1 : 0'\n      - id: z\n        \
         size: (_root.a - b).to_i & 1\n        if: _parent.n == 2\n",
    ),
    // As many floats as two floats say, in the way of the gallery.
    (
        "ff",
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: first\n    type: f4\n  - id: last\n    \
         type: f4\n  - id: spectrum\n    type: u1\n    repeat: expr\n    \
         repeat-expr: last.to_i - first.to_i - 1\n",
    ),
];

#[test]
fn compiled_code_works_floats_out_as_the_reference_engine_does() {
    let mut drawn = Drawn(0x9e37_79b9_7f4a_7c15);
    for (layout, source) in DESCRIPTIONS {
        let parsers = parsers(source);
        let [tiered, compiled, reference] = &parsers;
        assert!(compiled.compiled() && !reference.compiled());
        let (mut matched, mut unmatched) = (0, 0);
        for _ in 0..1500 {
            let input = drawn.input(layout);
            match agreed(&parsers, &input) {
                Some(_) => matched += 1,
                None => unmatched += 1,
            }
        }
        // Both ways are met: files that match, and files that do not.
        assert!(
            matched >= 50 && unmatched >= 50,
            "{matched} {unmatched}\n{source}"
        );
        // By then the default engine runs compiled code too.
        tiered.expect(1 << 30);
        let input = drawn.input(layout);
        agreed(&parsers, &input);
    }
}

#[test]
fn every_engine_cuts_a_float_at_the_edges_of_what_an_integer_holds() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f8
  - id: high
    size: '(real.to_i >> 56) & 3'
  - id: low
    size: 'real.to_i & 3'
";
    let parsers = parsers(source);
    let of = |real: f64| {
        let mut input = real.to_le_bytes().to_vec();
        input.extend([7; 6]);
        agreed(&parsers, &input).map(|(end, _)| end - 8)
    };
    // Toward zero, each side of it.
    assert_eq!(of(2.75), Some(2));
    assert_eq!(of(-2.75), Some(3 + 2));
    assert_eq!(of(-0.75), Some(0));
    assert_eq!(of(0.999_999), Some(0));
    assert_eq!(of(3.0), Some(3));
    // The greatest float below 2^63, and the least an integer holds.
    assert_eq!(of(9_223_372_036_854_774_784.0), Some(3));
    assert_eq!(of(-9_223_372_036_854_775_808.0), Some(0));
    assert_eq!(of(2.0_f64.powi(62) + 3.0 * 2.0_f64.powi(56)), Some(3));
    // Past them, and what is no number: no engine matches.
    for real in [
        9_223_372_036_854_775_808.0,
        -9_223_372_036_854_777_856.0,
        1.0e19,
        -1.0e19,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
        f64::from_bits(0x7ff0_0000_0000_0001),
    ] {
        assert_eq!(of(real), None, "{real}");
    }
}

#[test]
fn every_engine_makes_what_is_no_number_of_the_same_operations() {
    // The floats are worked out where they are handed, and looked at by
    // the structure that takes them.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: a
    type: f8
  - id: b
    type: f8
  - id: sub
    type: 'sub(a + b, a * b, a - b, a / b, -a)'
types:
  sub:
    params:
      - id: sum
        type: f8
      - id: times
        type: f8
      - id: less
        type: f8
      - id: by
        type: f8
      - id: minus
        type: f8
    seq:
      - id: v
        size: '(sum != sum ? 1 : 0) + (times != times ? 1 : 0)'
      - id: w
        size: '(less != less ? 1 : 0) + (by != by ? 1 : 0)'
      - id: x
        size: '(minus != minus ? 1 : 0) + (1 / minus < 0 ? 1 : 0)'
";
    let parsers = parsers(source);
    let of = |a: f64, b: f64| {
        let mut input = a.to_le_bytes().to_vec();
        input.extend(b.to_le_bytes());
        input.extend([7; 6]);
        agreed(&parsers, &input).map(|(end, _)| end - 16)
    };
    // Every operation on what is no number gives what is no number.
    for none in [
        f64::NAN,
        -f64::NAN,
        f64::from_bits(0x7ff0_0000_0000_0001),
        f64::from_bits(0xfff4_0000_dead_beef),
    ] {
        assert_eq!(of(none, 1.5), Some(5), "{:x}", none.to_bits());
        assert_eq!(of(1.5, none), Some(5), "{:x}", none.to_bits());
    }
    // An infinity less itself and by itself; one and its opposite added
    // and divided; zero times an infinity and zero by zero, where the
    // negative of zero is below zero as well.
    assert_eq!(of(f64::INFINITY, f64::INFINITY), Some(2));
    assert_eq!(of(f64::INFINITY, f64::NEG_INFINITY), Some(2));
    assert_eq!(of(0.0, f64::INFINITY), Some(1 + 1));
    assert_eq!(of(0.0, 0.0), Some(1 + 1));
    // Numbers stay numbers, and the negative of zero is below zero.
    assert_eq!(of(1.5, 2.5), Some(1));
    assert_eq!(of(-1.5, 2.5), Some(0));
    assert_eq!(of(-0.0, 2.5), Some(0));
}

/// The directory of the submodules of Kaitai Struct, when both are there.
fn kaitai() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    if !root.join("tests/formats").is_dir() || !root.join("formats/scientific").is_dir() {
        eprintln!("skipped: no suite and gallery of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(root)
}

/// The parsers of a description of Kaitai, one for each engine.
fn loaded(description: &Path, root: &Path) -> [Parser; 3] {
    Engine::ALL.map(|engine| {
        Parser::load(description, root, engine).unwrap_or_else(|error| panic!("{error}"))
    })
}

#[test]
fn every_engine_reads_the_floats_of_the_suite() {
    let Some(kaitai) = kaitai() else { return };
    let formats = kaitai.join("tests/formats");
    let input = fs::read(kaitai.join("tests/src/floating_points.bin")).unwrap();
    let read = |name: &str| {
        let parsers = loaded(&formats.join(format!("{name}.ksy")), &formats);
        agreed(&parsers, &input).map(|(_, data)| data)
    };
    assert_eq!(
        read("float_to_i").as_deref(),
        Some(concat!(
            r#"{"single_value":0.5,"double_value":0.25,"single_value_if":0.5,"#,
            r#""double_value_if":0.25,"calc_float1":1.234,"calc_float2":1.5,"#,
            r#""calc_float3":1.9,"calc_float4":-2.7,"calc_if":13.9,"single_i":0,"#,
            r#""double_i":0,"single_if_i":0,"double_if_i":0,"float1_i":1,"float2_i":1,"#,
            r#""float3_i":1,"float4_i":-2,"calc_if_i":13}"#
        ))
    );
    assert_eq!(
        read("floating_points").as_deref(),
        Some(concat!(
            r#"{"single_value":0.5,"double_value":0.25,"single_value_be":0.5,"#,
            r#""double_value_be":0.25,"approximate_value":1.2345,"#,
            r#""single_value_plus_int":1.5,"single_value_plus_float":1,"#,
            r#""double_value_plus_float":0.3}"#
        ))
    );
    // The values that the suite expects of that file, each worked out by
    // every engine: a byte is wanted, which the file does not have, when
    // one is not the value expected.
    let source = |values: &[(&str, &str)]| {
        let mut source = String::from(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: single_value\n    type: f4\n  \
             - id: double_value\n    type: f8\n  - id: single_value_be\n    type: f4be\n  \
             - id: double_value_be\n    type: f8be\n  - id: approximate_value\n    type: f4\n",
        );
        for (index, (actual, expected)) in values.iter().enumerate() {
            source +=
                &format!("  - id: v{index}\n    size: '({actual}) == ({expected}) ? 0 : 1'\n");
        }
        source += "instances:\n  calc_float4:\n    value: -2.7\n  calc_if:\n    value: 13.9\n  \
                   f_2pi:\n    value: 6.28\n  f_e:\n    value: 2.72\n";
        source
    };
    let expected = [
        ("single_value + 1", "1.5"),
        ("single_value + 0.5", "1.0"),
        ("double_value + 0.05", "0.3"),
        ("single_value.to_i", "0"),
        ("double_value_be.to_i", "0"),
        ("calc_float4.to_i", "-2"),
        ("calc_if.to_i", "13"),
        ("(f_2pi + f_e).to_i", "9"),
        ("true ? 0.0 : 3.14", "0.0"),
        ("true ? -0.0 : -2.72", "-0.0"),
    ];
    let whole = agreed(&parsers(&source(&expected)), &input);
    assert_eq!(whole.map(|(end, _)| end), Some(input.len()));
    for index in 0..expected.len() {
        let mut other = expected;
        other[index].1 = "7";
        assert_eq!(agreed(&parsers(&source(&other)), &input), None, "{index}");
    }
}

#[test]
fn every_engine_reads_the_spectrum_that_two_floats_count() {
    let Some(kaitai) = kaitai() else { return };
    let formats = kaitai.join("formats");
    let description = formats.join("scientific/spectroscopy/avantes_roh60.ksy");
    let parsers = loaded(&description, &formats);
    for parser in &parsers {
        assert_eq!(parser.unread(), Vec::<String>::new());
    }
    // No file of this format is in the corpus: one is written here, with
    // 22 floats before the spectrum and 3 after it.
    let file = |first: f32, last: f32, pixels: usize| {
        let mut floats = vec![0.5_f32; 15];
        floats.extend([first, last]);
        floats.extend([0.25; 4]);
        floats.extend((0..pixels).map(|pixel| pixel as f32 * 1.5));
        floats.extend([10.0, 2.0, 1.0]);
        let bytes: Vec<[u8; 4]> = floats.iter().map(|float| float.to_le_bytes()).collect();
        bytes.concat()
    };
    let read = |first: f32, last: f32, pixels: usize| {
        let input = file(first, last, pixels);
        let whole = input.len();
        agreed(&parsers, &input).map(|(end, data)| (end == whole, data))
    };
    // From pixel 211 to pixel 2032, as its author says of the files that
    // were tested: 1820 floats.
    let (whole, data) = read(211.0, 2032.0, 1820).expect("a spectrum");
    assert!(whole);
    assert!(
        data.contains(r#""ipixfirst":211,"ipixlast":2032,"#),
        "{data}"
    );
    assert!(data.contains(r#","integration_ms":10,"averaging":2,"pixel_smoothing":1}"#));
    assert!(data.contains(r#""spectrum":[0,1.5,3,4.5,"#), "{data}");
    assert!(data.contains("2727,2728.5]"), "{data}");
    // A pixel number that is not whole counts as its whole part.
    let (whole, data) = read(3.75, 9.25, 5).expect("a spectrum");
    assert!(
        whole && data.contains(r#""spectrum":[0,1.5,3,4.5,6],"#),
        "{data}"
    );
    // One float less is no file of the format, and one more is not read.
    assert_eq!(read(3.0, 9.0, 4), None);
    assert_eq!(read(3.0, 9.0, 6).map(|(whole, _)| whole), Some(false));
    // No spectrum at all, and fewer than none, which is none.
    assert_eq!(read(3.0, 4.0, 0).map(|(whole, _)| whole), Some(true));
    assert_eq!(read(3.0, 3.0, 0).map(|(whole, _)| whole), Some(true));
    // Pixel numbers that are no integers.
    assert_eq!(read(3.0, f32::NAN, 5), None);
    assert_eq!(read(f32::NEG_INFINITY, 9.0, 5), None);
    assert_eq!(read(3.0, 1.0e30, 5), None);
}
