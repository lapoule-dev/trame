//! What is asked of an array as a whole, read by every engine: the compiled
//! engine gives the data the reference engine gives, on the same bytes, and
//! that data is what the bytes hold.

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
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// Every word over these letters, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

/// So many bytes of filler as the data writes them.
fn filler(count: u8) -> String {
    format!("\"{}\"", "ee".repeat(count.into()))
}

/// These numbers as the data writes an array of them.
fn listed(numbers: &[u8]) -> String {
    let numbers: Vec<String> = numbers.iter().map(u8::to_string).collect();
    format!("[{}]", numbers.join(","))
}

#[test]
fn the_engines_keep_the_least_and_the_greatest_of_an_array_the_same() {
    // A count, as many bytes, and a field of as many bytes as each says.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: a
    type: u1
    repeat: expr
    repeat-expr: n
  - id: least
    size: a.min
  - id: greatest
    size: a.max
";
    let parsers = parsers(source);
    for elements in words(&[0, 1, 3, 4], 4) {
        let input = [&[elements.len() as u8][..], &elements, &[0xee; 8]].concat();
        let expected = elements.iter().min().zip(elements.iter().max());
        let expected = expected.map(|(min, max)| {
            format!(
                r#"{{"n":{},"a":{},"least":{},"greatest":{}}}"#,
                elements.len(),
                listed(&elements),
                filler(*min),
                filler(*max)
            )
        });
        // An array with no element has neither: no match for any engine.
        assert_eq!(agreed(&parsers, &input), expected, "{elements:?}");
    }
}

#[test]
fn the_engines_keep_them_the_same_however_the_array_is_read() {
    // Signed numbers up to one that is zero, bits two to a byte up to the
    // end of their stream, and an array that an instance reads.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: until
    type: s2
    repeat: until
    repeat-until: _ == 0
  - id: len
    type: u1
  - id: halves
    size: len
    type: halves
  - id: low
    size: 0
    if: until.min == -2 and until.max == 0
  - id: spread
    size: halves.a.max - halves.a.min
  - id: far
    size: last.max
    if: last.min != 9
instances:
  last:
    pos: _io.size - 2
    type: u1
    repeat: expr
    repeat-expr: 2
types:
  halves:
    seq:
      - id: a
        type: b4
        repeat: eos
";
    let parsers = parsers(source);
    let input = [
        &[0xfe, 0xff, 0xff, 0xff, 0, 0][..],
        &[2, 0x3a, 0x51],
        &[0xee; 12],
        &[3, 1],
    ]
    .concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(
            r#"{"until":[-2,-1,0],"len":2,"halves":{"a":[3,10,5,1]},"low":"","spread":"eeeeeeeeeeeeeeeeee","far":"eeeeee","last":[3,1]}"#
        )
    );
    // Other numbers: the first field is passed over, the last one too.
    let input = [&[1, 0, 0, 0][..], &[1, 0x77], &[0xee; 9], &[9, 9]].concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(r#"{"until":[1,0],"len":1,"halves":{"a":[7,7]},"spread":"","last":[9,9]}"#)
    );
    // No element of bits: neither, and no match.
    let input = [&[0, 0][..], &[0], &[0xee; 9], &[3, 1]].concat();
    assert_eq!(agreed(&parsers, &input), None);
}

/// The directory of the submodules of Kaitai Struct, when both are there.
fn kaitai() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    if !root.join("tests/formats").is_dir() || !root.join("formats/font").is_dir() {
        eprintln!("skipped: no suite and gallery of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(root)
}

/// A description with one field more at the end of its sequence: it is
/// given a sequence when it has none.
fn with_last_field(description: &str, field: &str) -> String {
    let mut lines: Vec<&str> = description.lines().collect();
    let top = |line: &&str| !line.is_empty() && !line.starts_with([' ', '#']);
    match lines.iter().position(|line| *line == "seq:") {
        Some(seq) => {
            let next = lines[seq + 1..].iter().position(top);
            lines.insert(next.map_or(lines.len(), |next| seq + 1 + next), field);
        }
        None => lines.extend(["seq:", field]),
    }
    lines.join("\n") + "\n"
}

/// What every engine gives of a file of the suite, read with a description
/// of the suite that has one field more: `all`, read only where a
/// condition holds.
fn of_suite_where(kaitai: &Path, name: &str, file: &str, cond: &str) -> String {
    let description = kaitai.join(format!("tests/formats/{name}.ksy"));
    let description = std::fs::read_to_string(description).unwrap();
    let field = format!("  - id: all\n    size: 0\n    if: '{cond}'");
    let source = with_last_field(&description, &field);
    let input = std::fs::read(kaitai.join("tests/src").join(file)).unwrap();
    agreed(&parsers(&source), &input).expect("a file of the suite")
}

#[test]
fn the_engines_hold_what_the_suite_says_of_the_extremes_of_an_array() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    let with = |cond: &str| of_suite_where(&kaitai, "expr_array", "expr_array.bin", cond);
    let read = with("aint_min == 49185 and aint_max == 1123362332");
    assert!(
        read.starts_with(r#"{"aint":[7657765,49185,1123362332,16272640],"afloat":["#),
        "{read}"
    );
    assert!(read.contains(r#","all":"","aint_size":4,"#), "{read}");
    for (one, other) in [
        ("aint_min == 49185", "aint_min == 7657765"),
        ("aint_max == 1123362332", "aint_max == 16272640"),
        ("aint.max - aint.min == 1123313147", "aint.max == aint.min"),
    ] {
        assert!(with(one).contains(r#","all":"","#), "{one}");
        assert!(!with(other).contains("\"all\""), "{other}");
    }
}

/// The data that every engine gives of a file of the corpus, read with the
/// description of the gallery for its type: nothing is read without the
/// gallery and the store of the corpus.
fn of_corpus(description: &str, file: &str) -> Option<Option<String>> {
    let kaitai = kaitai()?;
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return None;
    };
    let formats = kaitai.join("formats");
    let description = formats.join(description);
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    let input = std::fs::read(store.join(file)).unwrap();
    Some(agreed(&parsers, &input))
}

#[test]
fn the_engines_read_the_first_glyph_of_the_fonts_of_the_corpus_the_same() {
    // A glyph of TrueType has as many flags as its greatest end point
    // says, and one more: the end points of the first glyph of each font,
    // and how many instructions it has before its flags.
    for (file, glyph, flags) in [
        (
            "467316fb0eb734ee15c154e593ad9ed551edf670be35b156e6986741a8c7255f",
            r#""end_pts_of_contours":[3,7],"instruction_length":46,"#,
            8,
        ),
        (
            "7f23ca148a942e0f8320eeb85564ffa0e756f1ce90b6d34f231d739d81badbde",
            r#""end_pts_of_contours":[3,7,11,15],"instruction_length":0,"#,
            16,
        ),
        (
            "e073b60e609adc86395b107cad35e74eaebbc31dc3d0cae3a6ac3c5199d8fb06",
            r#""end_pts_of_contours":[15,20],"instruction_length":0,"#,
            21,
        ),
    ] {
        let Some(data) = of_corpus("font/ttf.ksy", &format!("font/ttf.ksy/{file}")) else {
            return;
        };
        let data = data.expect("a TrueType font");
        assert_eq!(data.matches(glyph).count(), 1, "{file}");
        assert_eq!(data.matches("\"on_curve\":").count(), flags, "{file}");
    }
}

#[test]
fn the_engines_ask_a_list_that_an_expression_makes_the_same() {
    // A number and two structures of one byte, then a field of as many
    // bytes as each thing asked of a list says.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: one
    type: piece
  - id: two
    type: piece
  - id: size
    size: list.size
  - id: first
    size: list.first
  - id: at
    size: list[n]
  - id: least
    size: '[n, one.v, two.v].min'
  - id: greatest
    size: raw.max
  - id: word
    size: 1
    if: words[1] == 'Cd' and words.first != 'Cd'
  - id: last
    size: both.last.v
instances:
  list:
    value: '[n, 3, 1]'
  raw:
    value: '[one.v, two.v].as<bytes>'
  words:
    value: '[\"aB\", \"Cd\"]'
  both:
    value: '[one, two]'
types:
  piece:
    seq:
      - id: v
        type: u1
";
    let parsers = parsers(source);
    for word in words(&[0, 1, 2], 3) {
        let Ok([n, a, b]) = <[u8; 3]>::try_from(&word[..]) else {
            continue;
        };
        let input = [&word[..], &[0xee; 20]].concat();
        let expected = format!(
            r#"{{"n":{n},"one":{{"v":{a}}},"two":{{"v":{b}}},"size":{},"first":{},"at":{},"least":{},"greatest":{},"word":"ee","last":{},"list":[{n},3,1],"raw":"{a:02x}{b:02x}","words":["aB","Cd"],"both":[{{"path":"one"}},{{"path":"two"}}]}}"#,
            filler(3),
            filler(n),
            filler([n, 3, 1][usize::from(n)]),
            filler(n.min(a).min(b)),
            filler(a.max(b)),
            filler(b)
        );
        assert_eq!(agreed(&parsers, &input), Some(expected), "{word:?}");
    }
    // A place that the list does not have is no match for any engine.
    assert_eq!(
        agreed(&parsers, &[&[3, 1, 1][..], &[0xee; 20]].concat()),
        None
    );
}

#[test]
fn the_engines_hold_what_the_suite_says_of_lists_that_expressions_make() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    // Each thing the suite expects, alone, and none of them once it is
    // said otherwise. What the description computes comes after.
    let held = |name: &str, file: &str, expected: &[&str], data: &str| {
        let with = |cond: &str| of_suite_where(&kaitai, name, file, cond);
        let all = format!(r#"{data}"all":"""#);
        assert!(with(&expected.join(" and ")).starts_with(&all), "{name}");
        for one in expected {
            assert!(with(one).starts_with(&all), "{one}");
            let other = one.replace("==", "!=");
            assert!(!with(&other).contains("\"all\""), "{other}");
        }
    };
    held(
        "expr_calc_array_ops",
        "fixed_struct.bin",
        &[
            "int_array_size == 7",
            "int_array_first == 10",
            "int_array_mid == 25",
            "int_array_last == 1000",
            "int_array_min == 10",
            "int_array_max == 1000",
            "double_array_size == 5",
            "str_array_size == 4",
            r#"str_array_first == "un""#,
            r#"str_array_mid == "deux""#,
            r#"str_array_last == "quatre""#,
        ],
        "{",
    );
    held(
        "expr_bytes_non_literal",
        "enum_negative.bin",
        &[
            "calc_bytes.size == 2",
            "calc_bytes[0] == 255",
            "calc_bytes[1] == 1",
        ],
        r#"{"one":255,"two":1,"#,
    );
    // What a parameter holds: a list for one field, an array that is
    // read for another.
    held(
        "params_pass_array_int",
        "position_to_end.bin",
        &[
            "pass_ints.nums.size == 3",
            "pass_ints.nums[0] == 513",
            "pass_ints.nums[1] == 1027",
            "pass_ints.nums[2] == 1541",
            "pass_ints_calc.nums.size == 2",
            "pass_ints_calc.nums[0] == 27643",
            "pass_ints_calc.nums[1] == 7",
        ],
        r#"{"ints":[513,1027,1541],"pass_ints":{},"pass_ints_calc":{},"#,
    );
    held(
        "params_pass_array_str",
        "term_strz.bin",
        &[
            "pass_str_array.strs.size == 3",
            "pass_str_array_calc.strs.size == 2",
        ],
        r#"{"str_array":["fo","o|","ba"],"pass_str_array":{},"pass_str_array_calc":{},"#,
    );
    held(
        "params_pass_array_struct",
        "position_to_end.bin",
        &[
            "pass_structs.structs.size == 2",
            "pass_structs.structs[0].as<foo>.f == 1",
            "pass_structs.structs[1].as<bar>.b == 2",
        ],
        r#"{"one":{"f":1},"two":{"b":2},"pass_structs":{},"#,
    );
    held(
        "params_pass_array_usertype",
        "position_to_end.bin",
        &[
            "pass_blocks.bar.size == 2",
            "pass_blocks.bar[0].foo == 1",
            "pass_blocks.bar[1].foo == 2",
        ],
        r#"{"blocks":[{"foo":1},{"foo":2}],"pass_blocks":{"one":"03","two":"0405"},"#,
    );
}

#[test]
fn the_engines_ask_the_structure_of_a_field_for_an_element_the_same() {
    // An array of two bytes and a structure of one, a structure that is
    // handed the array and one that is handed a list, then a field of as
    // many bytes as each element asked of them says.
    let source = "
meta:
  id: t
seq:
  - id: ints
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: one
    type: piece
  - id: of_read
    type: wanna(ints)
  - id: of_made
    type: wanna([one.v, 2])
  - id: read
    size: of_read.nums[1]
  - id: made
    size: of_made.nums[0]
  - id: twice
    size: one.twice[1]
  - id: word
    size: 1
    if: one.words[1] == 'Cd'
types:
  piece:
    seq:
      - id: v
        type: u1
    instances:
      twice:
        value: '[v, v * 2]'
      words:
        value: '[\"aB\", \"Cd\"]'
  wanna:
    params:
      - id: nums
        type: u1[]
";
    let parsers = parsers(source);
    for word in words(&[0, 1, 2], 3) {
        let Ok([a, b, v]) = <[u8; 3]>::try_from(&word[..]) else {
            continue;
        };
        let input = [&word[..], &[0xee; 12]].concat();
        let expected = format!(
            r#"{{"ints":[{a},{b}],"one":{{"v":{v},"twice":[{v},{}],"words":["aB","Cd"]}},"of_read":{{}},"of_made":{{}},"read":{},"made":{},"twice":{},"word":"ee"}}"#,
            2 * v,
            filler(b),
            filler(v),
            filler(2 * v),
        );
        assert_eq!(agreed(&parsers, &input), Some(expected), "{word:?}");
    }
}

#[test]
fn the_engines_say_the_same_of_elements_that_are_strings() {
    // A count and as many strings of one letter, then a byte for each
    // element that is the letter `a`: the first, the second, the last.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: words
    type: str
    size: 1
    encoding: ASCII
    repeat: expr
    repeat-expr: n
  - id: first
    size: 1
    if: words.first == 'a'
  - id: second
    size: 1
    if: words[1] == 'a'
  - id: last
    size: 1
    if: words.last == 'a'
";
    let parsers = parsers(source);
    for word in words(b"ab", 3) {
        let input = [&[word.len() as u8][..], &word, &[0xee; 3]].concat();
        // An array of fewer than two elements has no second one.
        if word.len() < 2 {
            assert_eq!(agreed(&parsers, &input), None, "{word:?}");
            continue;
        }
        let letters: Vec<String> = (word.iter())
            .map(|letter| format!("\"{}\"", char::from(*letter)))
            .collect();
        let mut expected = format!(r#"{{"n":{},"words":[{}]"#, word.len(), letters.join(","));
        let asked = [
            ("first", word[0]),
            ("second", word[1]),
            ("last", word[word.len() - 1]),
        ];
        for (name, letter) in asked {
            if letter == b'a' {
                expected.push_str(&format!(r#","{name}":"ee""#));
            }
        }
        expected.push('}');
        assert_eq!(agreed(&parsers, &input), Some(expected), "{word:?}");
    }
}

#[test]
fn the_engines_hold_what_the_suite_says_of_elements_that_are_strings() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    for (name, file, conds) in [
        (
            "expr_array",
            "expr_array.bin",
            &[
                r#"astr_first == "foo""#,
                r#"astr_last == "baz""#,
                r#"astr[1] == "bar""#,
            ][..],
        ),
        (
            "params_pass_array_str",
            "term_strz.bin",
            &[
                r#"pass_str_array.strs[0] == "fo""#,
                r#"pass_str_array.strs[1] == "o|""#,
                r#"pass_str_array.strs[2] == "ba""#,
                r#"pass_str_array_calc.strs[0] == "aB""#,
                r#"pass_str_array_calc.strs[1] == "Cd""#,
            ][..],
        ),
    ] {
        let with = |cond: &str| of_suite_where(&kaitai, name, file, cond);
        assert!(with(&conds.join(" and ")).contains(r#","all":"""#));
        for cond in conds {
            assert!(with(cond).contains(r#","all":"""#), "{cond}");
            let other = cond.replace("==", "!=");
            assert!(!with(&other).contains("\"all\""), "{other}");
        }
    }
}
