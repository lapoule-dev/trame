//! Floats worked out by every engine, where what they are is known: at the
//! edges of what an integer holds, from what is no number, and in files that
//! Kaitai's suite and its gallery describe.

use trame_testing::agreement::{kaitai, loaded, source as bytes_of, whole};
use trame_testing::engines::parsers;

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
        whole(&parsers, &input).map(|(end, _)| end - 8)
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
        whole(&parsers, &input).map(|(end, _)| end - 16)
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

#[test]
fn every_engine_reads_the_floats_of_the_suite() {
    let Some(kaitai) = kaitai() else { return };
    let formats = kaitai.join("tests/formats");
    let input = bytes_of(&kaitai, "floating_points.bin");
    let read = |name: &str| {
        let parsers = loaded(&formats.join(format!("{name}.ksy")), &formats);
        whole(&parsers, &input).map(|(_, data)| data)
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
    let read = whole(&parsers(&source(&expected)), &input);
    assert_eq!(read.map(|(end, _)| end), Some(input.len()));
    for index in 0..expected.len() {
        let mut other = expected;
        other[index].1 = "7";
        assert_eq!(whole(&parsers(&source(&other)), &input), None, "{index}");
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
        whole(&parsers, &input).map(|(end, data)| (end == input.len(), data))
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
