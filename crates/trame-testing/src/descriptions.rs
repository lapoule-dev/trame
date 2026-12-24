//! Descriptions drawn at random, which mean something: each expression is
//! of the sort that is wanted where it stands, and names what is there.
//!
//! What a plan cannot say is drawn as well, and refused by name: a test
//! says how many it expects to be read.

use crate::drawn::Choices;

/// What the value of an expression is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Int,
    Flag,
    Float,
    Text,
    Bytes,
}

/// A description that is being drawn.
#[derive(Default)]
pub struct Drawing {
    /// What an expression may name where it stands, and what it is.
    named: Vec<(String, Sort)>,
    /// The arrays, and what an element of each is.
    arrays: Vec<(String, Sort)>,
    seq: Vec<String>,
    instances: Vec<String>,
    types: Vec<String>,
    /// How many names were given.
    names: usize,
}

/// How deep an expression goes.
const DEEP: usize = 3;

/// A description of a few fields, computed instances and types.
pub fn description(choices: &mut Choices) -> String {
    let mut drawing = Drawing::default();
    drawing.fields(choices);
    drawing.computed(choices);
    drawing.written()
}

impl Drawing {
    /// At most eight fields, one at least.
    pub fn fields(&mut self, choices: &mut Choices) {
        for _ in 0..=choices.below(8) {
            let field = self.field(choices);
            self.seq.push(field);
        }
    }

    /// At most four instances that are computed.
    pub fn computed(&mut self, choices: &mut Choices) {
        for _ in 0..choices.below(5) {
            let sort = self.sort(choices);
            let value = self.expr(choices, sort, DEEP);
            let id = self.name();
            self.instance(&id, &format!("value: '{value}'"));
            self.named.push((id, sort));
        }
    }

    /// A field after the others: its id, and its keys but that.
    pub fn then(&mut self, id: &str, keys: &str) {
        self.seq.push(format!("{{id: {id}, {keys}}}"));
    }

    /// An instance: its id, and its keys.
    pub fn instance(&mut self, id: &str, keys: &str) {
        self.instances.push(format!("{id}: {{{keys}}}"));
    }

    /// The description as it is written.
    pub fn written(&self) -> String {
        let lines = |of: &[String], start: &str| -> String {
            of.iter().map(|one| format!("  {start}{one}\n")).collect()
        };
        let mut text = "meta: {id: t, endian: le, bit-endian: be, encoding: ASCII}\n".to_string();
        text += &format!("seq:\n{}", lines(&self.seq, "- "));
        for (key, of) in [("types", &self.types), ("instances", &self.instances)] {
            if !of.is_empty() {
                text += &format!("{key}:\n{}", lines(of, ""));
            }
        }
        text
    }

    fn name(&mut self) -> String {
        self.names += 1;
        format!("v{}", self.names)
    }

    fn sort(&mut self, choices: &mut Choices) -> Sort {
        choices.pick(&[Sort::Int, Sort::Flag, Sort::Text, Sort::Bytes, Sort::Float])
    }

    /// A field, which what is drawn after it may name.
    fn field(&mut self, choices: &mut Choices) -> String {
        let id = self.name();
        let (mut keys, sort) = self.read(choices);
        let mut always = true;
        if choices.one_in(6) {
            let count = self.small(choices);
            let rest = match choices.below(4) {
                0 | 1 => format!("repeat: expr, repeat-expr: '{count}'"),
                2 => "repeat: eos".to_string(),
                _ => "repeat: until, repeat-until: '_io.eof'".to_string(),
            };
            keys += &format!(", {rest}");
            if let Some(sort) = sort {
                self.arrays.push((id.clone(), sort));
            }
            always = false;
        }
        if choices.one_in(6) {
            let cond = self.expr(choices, Sort::Flag, DEEP);
            keys += &format!(", if: '{cond}'");
            // What names one that is not there says so: seldom of use.
            always &= choices.one_in(4);
        }
        if let (Some(sort), true) = (sort, always) {
            self.named.push((id.clone(), sort));
        }
        format!("{{id: {id}, {keys}}}")
    }

    /// The keys of what is read, and of which sort its value is.
    fn read(&mut self, choices: &mut Choices) -> (String, Option<Sort>) {
        let sized = |drawing: &mut Drawing, choices: &mut Choices| match choices.below(6) {
            0..4 => format!("size: '{}'", drawing.small(choices)),
            4 => "terminator: 0".to_string(),
            _ => "size-eos: true".to_string(),
        };
        match choices.below(12) {
            0..4 => {
                let ty = choices.pick(&[
                    "u1", "s1", "u2", "s2be", "u4be", "s4", "u8", "s8be", "u2be", "s8",
                ]);
                (format!("type: {ty}"), Some(Sort::Int))
            }
            4 | 5 => {
                let bits = 1 + choices.below(20);
                let sort = if bits == 1 { Sort::Flag } else { Sort::Int };
                (format!("type: b{bits}"), Some(sort))
            }
            6 => {
                let ty = choices.pick(&["f4", "f8be"]);
                (format!("type: {ty}"), Some(Sort::Float))
            }
            7 | 8 => {
                let sized = sized(self, choices);
                (format!("type: str, {sized}"), Some(Sort::Text))
            }
            9 => (sized(self, choices), Some(Sort::Bytes)),
            10 => {
                let on = self.expr(choices, Sort::Int, 1);
                let cases = "cases: {0: u1, 1: u2be, _: s4}";
                let ty = format!("type: {{switch-on: '{on}', {cases}}}");
                (ty, Some(Sort::Int))
            }
            _ => (format!("type: {}", self.structure(choices)), None),
        }
    }

    /// A type of its own, which names nothing outside it.
    fn structure(&mut self, choices: &mut Choices) -> String {
        let mut inner = Drawing {
            names: self.names,
            ..Drawing::default()
        };
        for _ in 0..=choices.below(3) {
            let field = inner.field(choices);
            inner.seq.push(field);
        }
        if choices.one_in(3) {
            inner.computed(choices);
        }
        self.names = inner.names;
        let id = format!("t{}", self.name());
        let instances = match inner.instances.is_empty() {
            true => String::new(),
            false => format!(", instances: {{{}}}", inner.instances.join(", ")),
        };
        self.types.append(&mut inner.types);
        self.types.push(format!(
            "{id}: {{seq: [{}]{instances}}}",
            inner.seq.join(", ")
        ));
        id
    }

    /// A number that is small, most of the time: how many bytes or times.
    fn small(&mut self, choices: &mut Choices) -> String {
        match choices.below(4) {
            0 | 1 => choices.below(5).to_string(),
            2 => format!("({}) % 4", self.expr(choices, Sort::Int, 1)),
            _ => self.expr(choices, Sort::Int, 2),
        }
    }

    /// An expression whose value is of this sort. It is written between
    /// parentheses where another could follow it, and has no `'`.
    pub fn expr(&mut self, choices: &mut Choices, sort: Sort, deep: usize) -> String {
        if deep == 0 || choices.one_in(4) {
            return self.known(choices, sort);
        }
        // One of two, whatever they are.
        let either = |drawing: &mut Drawing, choices: &mut Choices| {
            let [when, one, other] =
                [Sort::Flag, sort, sort].map(|sort| drawing.expr(choices, sort, deep - 1));
            format!("({when} ? {one} : {other})")
        };
        match sort {
            Sort::Int => match choices.below(12) {
                0 => self.known(choices, sort),
                1..7 => {
                    let by = choices.pick(&["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"]);
                    let [a, b] = [(); 2].map(|()| self.expr(choices, sort, deep - 1));
                    format!("({a} {by} {b})")
                }
                7 => format!("(-{})", self.expr(choices, sort, deep - 1)),
                8 => format!("{}.length", self.expr(choices, Sort::Text, deep - 1)),
                9 => format!("{}.to_i", self.expr(choices, Sort::Flag, deep - 1)),
                10 => format!("{}.length", self.expr(choices, Sort::Bytes, deep - 1)),
                _ => either(self, choices),
            },
            Sort::Flag => match choices.below(8) {
                0 => self.known(choices, sort),
                1..5 => {
                    let of = self.sort(choices);
                    let by = match of {
                        Sort::Flag => choices.pick(&["==", "!="]),
                        _ => choices.pick(&["==", "!=", "<", "<=", ">", ">="]),
                    };
                    let [a, b] = [(); 2].map(|()| self.expr(choices, of, deep - 1));
                    format!("({a} {by} {b})")
                }
                5 => format!("(not {})", self.expr(choices, sort, deep - 1)),
                6 => {
                    let by = choices.pick(&["and", "or"]);
                    let [a, b] = [(); 2].map(|()| self.expr(choices, sort, deep - 1));
                    format!("({a} {by} {b})")
                }
                _ => either(self, choices),
            },
            Sort::Float => match choices.below(4) {
                0 => self.known(choices, sort),
                1 | 2 => {
                    let by = choices.pick(&["+", "-", "*", "/"]);
                    let [a, b] = [(); 2].map(|()| self.expr(choices, sort, deep - 1));
                    format!("({a} {by} {b})")
                }
                _ => either(self, choices),
            },
            Sort::Text => match choices.below(5) {
                0 => self.known(choices, sort),
                1 => {
                    let [a, b] = [(); 2].map(|()| self.expr(choices, sort, deep - 1));
                    format!("({a} + {b})")
                }
                2 => format!("{}.reverse", self.expr(choices, sort, deep - 1)),
                3 => format!("{}.to_s", self.expr(choices, Sort::Int, deep - 1)),
                _ => either(self, choices),
            },
            Sort::Bytes => match choices.below(3) {
                0 | 1 => self.known(choices, sort),
                _ => either(self, choices),
            },
        }
    }

    /// What needs no other expression: a constant, or what was read.
    fn known(&mut self, choices: &mut Choices, sort: Sort) -> String {
        let named: Vec<&String> = self
            .named
            .iter()
            .filter(|(_, of)| *of == sort)
            .map(|(id, _)| id)
            .collect();
        if !named.is_empty() && !choices.one_in(3) {
            // The last ones read come first.
            return named[named.len() - 1 - choices.below(named.len())].clone();
        }
        let arrays: Vec<&String> = self
            .arrays
            .iter()
            .filter(|(_, of)| *of == sort)
            .map(|(id, _)| id)
            .collect();
        if !arrays.is_empty() && choices.one_in(2) {
            let array = arrays[choices.below(arrays.len())];
            let at = choices.pick(&["[0]", ".first", ".last", "[1]"]);
            return format!("{array}{at}");
        }
        let known: &[&str] = match sort {
            Sort::Int => &[
                "0",
                "1",
                "2",
                "3",
                "7",
                "255",
                "256",
                "65536",
                "4294967296",
                "0x7fffffffffffffff",
            ],
            Sort::Flag => &["true", "false", "_io.eof"],
            Sort::Float => &["0.0", "1.5", "-2.25", "1e10"],
            Sort::Text => &["\"\"", "\"a\"", "\"ab\"", "\"1\""],
            Sort::Bytes => &["[0]", "[1, 2]", "[255, 0, 97]"],
        };
        choices.pick(known).to_string()
    }
}
