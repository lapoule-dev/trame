//! Inputs for the plans of text: those the tests of the plans written by
//! hand use, files written for these tests, and inputs made by a formula.
//!
//! Shared by the tests of the lowering and by those that hold the two
//! engines against each other.

pub const JSON: &[u8] = include_bytes!("../data/sample.json");
pub const COMPACT_JSON: &[u8] = include_bytes!("../data/compact.json");
pub const YAML: &[u8] = include_bytes!("../data/sample.yaml");
pub const LICENCE: &[u8] = include_bytes!("../../../../LICENSE");

pub const MENU: &[u8] = include_bytes!("../data/text/menu.json");
pub const EDGE: &[u8] = include_bytes!("../data/text/edge.json");
pub const BUILD: &[u8] = include_bytes!("../data/text/build.yaml");
pub const NOTES: &[u8] = include_bytes!("../data/text/notes.yaml");
pub const POEM: &[u8] = include_bytes!("../data/text/poem.txt");
pub const DOS: &[u8] = include_bytes!("../data/text/dos.txt");

fn bytes(texts: &[&str]) -> Vec<Vec<u8>> {
    texts.iter().map(|text| text.as_bytes().to_vec()).collect()
}

/// What the tests of `plan::known` and of the model give the plan of JSON:
/// the files, what follows the grammar, and what breaks it.
pub fn json_known() -> Vec<Vec<u8>> {
    let mut all = vec![JSON.to_vec(), COMPACT_JSON.to_vec()];
    all.extend(bytes(&[
        "0",
        "-0.5e-3",
        "\"\"",
        " [ ] ",
        "{\"a\":{\"b\":[null,true,false]}}",
        "\"\\u00e9\\n\"",
        "1E+2",
        "\t{}\r\n",
        "[[]]",
        "[1 , 2 ,3]",
        "{\"a\" : 1 , \"b\":2 ,\"c\": 3}",
        "\"\\uABCD\\uabcd\\u0189\"",
        "\"a\x7fb c\"",
        r#"["\u00e9\n", -0.5E+3, 10, 01, {"a" : [ ] , "b":{ }}]"#,
        r#"["\u00e9\n", -0.5E+3, 10, {"a" : [ ] , "b":{ }, "c":null}]"#,
    ]));
    all.extend(bytes(&[
        "",
        " ",
        "[1,]",
        "{\"a\":1,}",
        "01",
        "-",
        "1.",
        ".5",
        "1e",
        "+1",
        "\"\\x\"",
        "\"abc",
        "[1 2]",
        "tru",
        "nul",
        "{\"a\" 1}",
        "{a:1}",
        "\"a\\u12G4\"",
        "1 2",
        "\"a\nb\"",
        "[",
        "{",
        "]",
        "[1}",
        "{\"a\":}",
        "\"a\"\"b\"",
        "\"\\u12\"",
        "\"\\u123\"",
        "\"\\u00g0\"",
        "\"a\x1fb\"",
        "\"a\x00b\"",
    ]));
    all
}

/// The same for YAML.
pub fn yaml_known() -> Vec<Vec<u8>> {
    let mut all = vec![YAML.to_vec()];
    all.extend(bytes(&[
        "a: 1",
        "a: 1\n",
        "# only\na: 1\n",
        "a:\n  - x\n  - y\n",
        "a: 1 # why\n",
        "-\n  a: 1\n",
        "a:\n",
        "a:\nb: 1\n",
        "- 1\n- 2",
        "a:\n\n  b: 1\n\n# end\n",
        "---\na: 1\n",
        "\"a b\": 'c'\n",
        "a:   \n  b: 1\n",
        "a: b: c\n",
        "- - a\n  - b\n- c\n",
        "a: 1\r\nb: 2\r\n",
        "a: 'it''s'\n",
        "a: \"say \\\"hi\\\"\"\n",
        "-\n- a\n",
        "a:\n- b: 'it''s'\n  c: \"\\\"\" # said\n\n-\n  - x y\n-   - 1\n    - 2\nd: \r\n",
        "a: \"\\\" #\" # c\n",
        "a:\n  b: 1\n",
        "-\n  - a\n",
        "a: b # c\n",
        "a: b#c  \n",
    ]));
    all.extend(bytes(&[
        "",
        "a:\n\tb: 1\n",
        "a: 1\n  b: 2\n",
        "key value\n",
        "- a\nb: 1\n",
        "a: 1\n b: 2\n",
        "  a: 1\nb: 2\n",
        "a: 'open\n",
        "a:1\n",
        "a: 1\n- b\n",
        "a:\n  b: 1\n c: 2\n",
        "-\na: 1\n",
        "a: 'it's'\n",
        "a: \"say \"hi\"\"\n",
    ]));
    all
}

/// The same for lines.
pub fn lines_known() -> Vec<Vec<u8>> {
    let mut all = vec![LICENCE.to_vec(), COMPACT_JSON.to_vec()];
    all.extend(bytes(&[
        "one\r\n\ntwo\tthree\nlast",
        "a\r\nb",
        "",
        "\n",
        "a\tb\n",
        " ~\n",
        "caf\u{e9}\n",
        "\0",
        "a\rb\n",
        "a\x7f\n",
        "a\x1f\n",
    ]));
    all
}

/// Numbers that follow from a seed: the same on every machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // The state is never zero.
        Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, bound: usize) -> usize {
        (self.next() >> 33) as usize % bound
    }

    fn one_in(&mut self, bound: usize) -> bool {
        self.below(bound) == 0
    }

    fn pick<'a>(&mut self, among: &[&'a str]) -> &'a str {
        among[self.below(among.len())]
    }
}

fn json_space(rng: &mut Rng, out: &mut String) {
    for _ in 0..[0, 0, 0, 1, 1, 2][rng.below(6)] {
        out.push_str(rng.pick(&[" ", " ", "\n", "\t", "\r\n"]));
    }
}

fn json_string(rng: &mut Rng, out: &mut String) {
    out.push('"');
    for _ in 0..rng.below(4) {
        out.push_str(rng.pick(&[
            "a",
            "key",
            "two words",
            "\u{e9}",
            "\u{2713}",
            "\\n",
            "\\\"",
            "\\\\",
            "\\/",
            "\\u00e9",
            "\\uD83D\\uDE00",
            "\x7f",
            "{[,:]}",
        ]));
    }
    out.push('"');
}

fn json_number(rng: &mut Rng, out: &mut String) {
    if rng.one_in(3) {
        out.push('-');
    }
    out.push_str(rng.pick(&["0", "1", "7", "10", "42", "9007199254740993"]));
    if rng.one_in(3) {
        out.push_str(rng.pick(&[".0", ".5", ".125", ".000"]));
    }
    if rng.one_in(4) {
        out.push_str(rng.pick(&["e0", "E3", "e+10", "E-2", "e-07"]));
    }
}

fn json_value(rng: &mut Rng, depth: usize, out: &mut String) {
    let kinds = if depth == 0 { 4 } else { 7 };
    match rng.below(kinds) {
        0 => out.push_str(rng.pick(&["true", "false", "null"])),
        1 => json_number(rng, out),
        2 | 3 => json_string(rng, out),
        kind => {
            let (open, close) = if kind == 4 { ('[', ']') } else { ('{', '}') };
            out.push(open);
            json_space(rng, out);
            for index in 0..rng.below(4) {
                if index > 0 {
                    json_space(rng, out);
                    out.push(',');
                    json_space(rng, out);
                }
                if open == '{' {
                    json_string(rng, out);
                    json_space(rng, out);
                    out.push(':');
                    json_space(rng, out);
                }
                json_value(rng, depth - 1, out);
            }
            json_space(rng, out);
            out.push(close);
        }
    }
}

/// `count` texts of JSON that follow the grammar, from a seed.
pub fn json_made(seed: u64, count: usize) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    let one = |_| {
        let mut out = String::new();
        json_space(&mut rng, &mut out);
        json_value(&mut rng, 3, &mut out);
        json_space(&mut rng, &mut out);
        out.into_bytes()
    };
    (0..count).map(one).collect()
}

/// What a text of YAML is written with.
struct Yaml<'r> {
    rng: &'r mut Rng,
    out: String,
    /// What ends a line.
    eol: &'static str,
}

impl Yaml<'_> {
    fn scalar(&mut self) {
        let scalar = self.rng.pick(&[
            "1",
            "0.25",
            "true",
            "word",
            "two words",
            "b#c",
            "it's",
            "a: b",
            "''",
            "'a: b'",
            "'it''s'",
            "\"\"",
            "\"say \\\"hi\\\"\"",
            "\"a # b\"",
        ]);
        self.out.push_str(scalar);
    }

    fn key(&mut self) {
        let key = self
            .rng
            .pick(&["a", "key", "two words", "k-1", "'q k'", "\"d: k\""]);
        self.out.push_str(key);
    }

    /// The end of a line: a comment at times, and blank lines after it.
    fn end(&mut self) {
        if self.rng.one_in(6) {
            self.out.push_str(self.rng.pick(&[" # why", "  #", " "]));
        }
        self.out.push_str(self.eol);
        if self.rng.one_in(8) {
            self.out
                .push_str(self.rng.pick(&["", "  ", "# note", "   # far"]));
            self.out.push_str(self.eol);
        }
    }

    fn indent(&mut self, by: usize) {
        self.out.extend(std::iter::repeat_n(' ', by));
    }

    /// A mapping or a sequence whose lines start with `by` spaces. The
    /// first line is already started when `started`.
    fn block(&mut self, by: usize, depth: usize, mut started: bool) {
        let mapping = self.rng.one_in(2);
        for _ in 0..1 + self.rng.below(3) {
            if !started {
                self.indent(by);
            }
            started = false;
            match mapping {
                true => self.entry(by, depth),
                false => self.item(by, depth),
            }
        }
    }

    fn entry(&mut self, by: usize, depth: usize) {
        self.key();
        self.out.push(':');
        match self.rng.below(if depth == 0 { 3 } else { 6 }) {
            0 | 1 => {
                self.out.push(' ');
                self.scalar();
                self.end();
            }
            2 => self.end(),
            3 => {
                self.end();
                // A sequence under a key may stay at its indentation.
                self.indent(by);
                self.out.push_str("- ");
                self.scalar();
                self.end();
            }
            _ => {
                self.end();
                let deeper = by + 1 + self.rng.below(3);
                self.block(deeper, depth - 1, false);
            }
        }
    }

    fn item(&mut self, by: usize, depth: usize) {
        self.out.push('-');
        match self.rng.below(if depth == 0 { 3 } else { 6 }) {
            0 | 1 => {
                self.out.push(' ');
                self.scalar();
                self.end();
            }
            2 => self.end(),
            3 => {
                self.end();
                let deeper = by + 1 + self.rng.below(3);
                self.block(deeper, depth - 1, false);
            }
            _ => {
                // What the item holds starts on its line.
                let spaces = 1 + self.rng.below(2);
                self.indent(spaces);
                self.block(by + 1 + spaces, depth - 1, true);
            }
        }
    }
}

/// `count` texts of YAML in the block style, from a seed. Most follow the
/// subset that the plans read.
pub fn yaml_made(seed: u64, count: usize) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    let mut one = |_| {
        let eol = if rng.one_in(5) { "\r\n" } else { "\n" };
        let mut yaml = Yaml {
            rng: &mut rng,
            out: String::new(),
            eol,
        };
        if yaml.rng.one_in(5) {
            yaml.out.push_str("# made");
            yaml.out.push_str(eol);
        }
        if yaml.rng.one_in(4) {
            yaml.out.push_str("---");
            yaml.out.push_str(eol);
        }
        yaml.block(0, 2, false);
        let mut out = yaml.out;
        // The last line may lack its end.
        if rng.one_in(4) {
            out.truncate(out.trim_end_matches(['\r', '\n']).len());
        }
        out.into_bytes()
    };
    (0..count).map(&mut one).collect()
}

/// `count` texts made of lines of printable ASCII, from a seed.
pub fn lines_made(seed: u64, count: usize) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    let one = |_| {
        let mut out = String::new();
        let lines = rng.below(5);
        for index in 0..lines {
            for _ in 0..rng.below(4) {
                out.push_str(rng.pick(&["a", "word", " ", "\t", "~", "{\"k\": 1}", "0"]));
            }
            if index + 1 < lines || !rng.one_in(3) {
                out.push_str(rng.pick(&["\n", "\n", "\r\n"]));
            }
        }
        out.into_bytes()
    };
    (0..count).map(one).collect()
}

/// A text, then the same cut and altered at every place: what starts it,
/// each byte taken out, and each byte replaced by each of `others`.
pub fn cut_and_altered(text: &[u8], others: &[u8], mut each: impl FnMut(&[u8])) {
    each(text);
    for at in 0..text.len() {
        each(&text[..at]);
        each(&[&text[..at], &text[at + 1..]].concat());
        for &other in others {
            if other != text[at] {
                let mut altered = text.to_vec();
                altered[at] = other;
                each(&altered);
            }
        }
    }
}
