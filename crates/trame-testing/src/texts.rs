//! Texts for the plans of JSON, of YAML and of lines: files, short texts
//! whose tests know whether they follow the syntax, and texts drawn at
//! random, which do.

use crate::drawn::Choices;

const MENU: &[u8] = include_bytes!("../../trame-core/tests/data/text/menu.json");
const EDGE: &[u8] = include_bytes!("../../trame-core/tests/data/text/edge.json");
const COMPACT_JSON: &[u8] = include_bytes!("../../trame-core/tests/data/compact.json");
const JSON_FILE: &[u8] = include_bytes!("../../trame-core/tests/data/sample.json");
const BUILD: &[u8] = include_bytes!("../../trame-core/tests/data/text/build.yaml");
const NOTES: &[u8] = include_bytes!("../../trame-core/tests/data/text/notes.yaml");
const YAML_FILE: &[u8] = include_bytes!("../../trame-core/tests/data/sample.yaml");
const POEM: &[u8] = include_bytes!("../../trame-core/tests/data/text/poem.txt");
const DOS: &[u8] = include_bytes!("../../trame-core/tests/data/text/dos.txt");
const LICENCE: &[u8] = include_bytes!("../../../LICENSE");

/// A syntax of text, with what its plans are given.
pub struct Syntax {
    known: fn() -> Vec<Vec<u8>>,
    made: fn(&mut Choices) -> String,
    /// Bytes that mean something to it, to be put in place of others.
    telling: &'static [u8],
}

pub const JSON: Syntax = Syntax {
    known: json_known,
    made: json,
    telling: b"\"\\,}]0 e\xff",
};
pub const YAML: Syntax = Syntax {
    known: yaml_known,
    made: yaml,
    telling: b" -:\n#'\"\t",
};
pub const LINES: Syntax = Syntax {
    known: lines_known,
    made: lines,
    telling: b"\n\r\x7f a",
};

impl Syntax {
    /// The files of the syntax, and short texts that follow it or break it.
    pub fn known(&self) -> Vec<Vec<u8>> {
        (self.known)()
    }

    /// A text that follows the syntax: two of three times one that is made,
    /// or one of those known.
    pub fn text(&self, c: &mut Choices) -> Vec<u8> {
        match c.one_in(3) {
            false => (self.made)(c).into_bytes(),
            true => {
                let known = self.known();
                known[c.below(known.len())].clone()
            }
        }
    }

    /// A text as [`Syntax::text`], which was cut or altered in a place or
    /// two, at times: a byte taken out, or another put in its place.
    pub fn near(&self, c: &mut Choices) -> Vec<u8> {
        let mut text = self.text(c);
        for _ in 0..c.below(3) {
            if text.is_empty() {
                break;
            }
            let at = c.below(text.len());
            match c.below(8) {
                0 => text.truncate(at),
                1 => drop(text.remove(at)),
                2 => text.insert(at, c.pick(self.telling)),
                _ => text[at] = c.pick(self.telling),
            }
        }
        text
    }
}

fn bytes(texts: &[&str]) -> Vec<Vec<u8>> {
    texts.iter().map(|text| text.as_bytes().to_vec()).collect()
}

/// The files of JSON, what follows its grammar, and what breaks it.
fn json_known() -> Vec<Vec<u8>> {
    let files = [JSON_FILE, COMPACT_JSON, MENU, EDGE];
    let mut all = files.map(<[u8]>::to_vec).to_vec();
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
fn yaml_known() -> Vec<Vec<u8>> {
    let mut all = [YAML_FILE, BUILD, NOTES].map(<[u8]>::to_vec).to_vec();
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
        "key value\n",
        "a:1\n",
        "# c\n\n'a: b' # c\n",
        "---\n12",
        "[]\n",
        "a: {}\nb: [ ] # c\n",
        "- []\n- - { }\n- a: []\n",
        "- null\n- -1.5e3\n- 0x1F\n- .inf\n- a b:c#d\n- \"\\u00e9\\\\\" : ~\n  True: +7\n- - -\n",
    ]));
    all.extend(bytes(&[
        "",
        "a:\n\tb: 1\n",
        "a: 1\n  b: 2\n",
        "key value\nb\n",
        "- a\nb: 1\n",
        "a: 1\n b: 2\n",
        "  a: 1\nb: 2\n",
        "a: 'open\n",
        "'open\n",
        "a: []b\n",
        "a: [\n",
        "[]\n{}\n",
        "a: 1\n- b\n",
        "a:\n  b: 1\n c: 2\n",
        "-\na: 1\n",
        "a: 'it's'\n",
        "a: \"say \"hi\"\"\n",
    ]));
    all
}

/// The same for lines.
fn lines_known() -> Vec<Vec<u8>> {
    let files = [LICENCE, COMPACT_JSON, POEM, DOS];
    let mut all = files.map(<[u8]>::to_vec).to_vec();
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

fn json_space(c: &mut Choices, out: &mut String) {
    for _ in 0..[0, 0, 0, 1, 1, 2][c.below(6)] {
        out.push_str(c.pick(&[" ", " ", "\n", "\t", "\r\n"]));
    }
}

fn json_string(c: &mut Choices, out: &mut String) {
    out.push('"');
    for _ in 0..c.below(4) {
        out.push_str(c.pick(&[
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

fn json_number(c: &mut Choices, out: &mut String) {
    if c.one_in(3) {
        out.push('-');
    }
    out.push_str(c.pick(&["0", "1", "7", "10", "42", "9007199254740993"]));
    if c.one_in(3) {
        out.push_str(c.pick(&[".0", ".5", ".125", ".000"]));
    }
    if c.one_in(4) {
        out.push_str(c.pick(&["e0", "E3", "e+10", "E-2", "e-07"]));
    }
}

fn json_value(c: &mut Choices, depth: usize, out: &mut String) {
    let kinds = if depth == 0 { 4 } else { 7 };
    match c.below(kinds) {
        0 => out.push_str(c.pick(&["true", "false", "null"])),
        1 => json_number(c, out),
        2 | 3 => json_string(c, out),
        kind => {
            let (open, close) = if kind == 4 { ('[', ']') } else { ('{', '}') };
            out.push(open);
            json_space(c, out);
            for index in 0..c.below(4) {
                if index > 0 {
                    json_space(c, out);
                    out.push(',');
                    json_space(c, out);
                }
                if open == '{' {
                    json_string(c, out);
                    json_space(c, out);
                    out.push(':');
                    json_space(c, out);
                }
                json_value(c, depth - 1, out);
            }
            json_space(c, out);
            out.push(close);
        }
    }
}

/// A text of JSON that follows the grammar.
fn json(c: &mut Choices) -> String {
    let mut out = String::new();
    json_space(c, &mut out);
    json_value(c, 3, &mut out);
    json_space(c, &mut out);
    out
}

/// What a text of YAML is written with.
struct Yaml<'r> {
    c: &'r mut Choices,
    out: String,
    /// What ends a line.
    eol: &'static str,
}

impl Yaml<'_> {
    /// A value on one line.
    fn value(&mut self) {
        match self.c.below(8) {
            0 => self.out.push_str(self.c.pick(&["[]", "[ ]", "[  ]"])),
            1 => self.out.push_str(self.c.pick(&["{}", "{ }"])),
            _ => self.scalar(),
        }
    }

    fn scalar(&mut self) {
        let scalar = self.c.pick(&[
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
            .c
            .pick(&["a", "key", "two words", "k-1", "'q k'", "\"d: k\""]);
        self.out.push_str(key);
    }

    /// The end of a line: a comment at times, and blank lines after it.
    fn end(&mut self) {
        if self.c.one_in(6) {
            self.out.push_str(self.c.pick(&[" # why", "  #", " "]));
        }
        self.out.push_str(self.eol);
        if self.c.one_in(8) {
            self.out
                .push_str(self.c.pick(&["", "  ", "# note", "   # far"]));
            self.out.push_str(self.eol);
        }
    }

    fn indent(&mut self, by: usize) {
        self.out.extend(std::iter::repeat_n(' ', by));
    }

    /// A mapping or a sequence whose lines start with `by` spaces. The
    /// first line is already started when `started`.
    fn block(&mut self, by: usize, depth: usize, mut started: bool) {
        let mapping = self.c.one_in(2);
        for _ in 0..1 + self.c.below(3) {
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
        match self.c.below(if depth == 0 { 3 } else { 6 }) {
            0 | 1 => {
                self.out.push(' ');
                self.value();
                self.end();
            }
            2 => self.end(),
            3 => {
                self.end();
                // A sequence under a key may stay at its indentation.
                self.indent(by);
                self.out.push_str("- ");
                self.value();
                self.end();
            }
            _ => {
                self.end();
                let deeper = by + 1 + self.c.below(3);
                self.block(deeper, depth - 1, false);
            }
        }
    }

    fn item(&mut self, by: usize, depth: usize) {
        self.out.push('-');
        match self.c.below(if depth == 0 { 3 } else { 6 }) {
            0 | 1 => {
                self.out.push(' ');
                self.value();
                self.end();
            }
            2 => self.end(),
            3 => {
                self.end();
                let deeper = by + 1 + self.c.below(3);
                self.block(deeper, depth - 1, false);
            }
            _ => {
                // What the item holds starts on its line.
                let spaces = 1 + self.c.below(2);
                self.indent(spaces);
                self.block(by + 1 + spaces, depth - 1, true);
            }
        }
    }
}

/// A text of YAML in the block style. Most follow the subset that the plans
/// read.
fn yaml(c: &mut Choices) -> String {
    let eol = if c.one_in(5) { "\r\n" } else { "\n" };
    let mut yaml = Yaml {
        c,
        out: String::new(),
        eol,
    };
    for (times, line) in [(5, "# made"), (4, "---")] {
        if yaml.c.one_in(times) {
            yaml.out.push_str(line);
            yaml.out.push_str(eol);
        }
    }
    match yaml.c.one_in(8) {
        true => {
            yaml.value();
            yaml.end();
        }
        false => yaml.block(0, 2, false),
    }
    let mut out = yaml.out;
    // The last line may lack its end.
    if c.one_in(4) {
        out.truncate(out.trim_end_matches(['\r', '\n']).len());
    }
    out
}

/// Lines of printable ASCII.
fn lines(c: &mut Choices) -> String {
    let mut out = String::new();
    let lines = c.below(5);
    for index in 0..lines {
        for _ in 0..c.below(4) {
            out.push_str(c.pick(&["a", "word", " ", "\t", "~", "{\"k\": 1}", "0"]));
        }
        if index + 1 < lines || !c.one_in(3) {
            out.push_str(c.pick(&["\n", "\n", "\r\n"]));
        }
    }
    out
}
