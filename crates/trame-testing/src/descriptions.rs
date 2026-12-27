//! Descriptions drawn at random, which mean something: each expression is
//! of the sort that is wanted where it stands, and names what is there.
//!
//! What is written is chosen among [`patterns`], the simplest first. What a
//! plan cannot say is drawn as well, and refused by name: a test says how
//! many it expects to be read.
//!
//! With the feature `ksy`, `layered` draws a file and its description
//! together: they begin now and then with fields under layers, and the
//! bytes that these read. `composed` has a description use its structures
//! as composites.

#[cfg(feature = "ksy")]
mod composites;
#[cfg(feature = "ksy")]
mod layers;
mod patterns;

use crate::drawn::Choices;
use patterns::{BYTES, CHOSEN, ENCODINGS, READ, SIZED, TAKEN, checks};

#[cfg(feature = "ksy")]
pub use composites::composed;
#[cfg(feature = "ksy")]
pub use layers::{Layered, layered};
pub use patterns::Sort;

/// A description that is being drawn.
#[derive(Clone, Default)]
pub struct Drawing {
    /// What an expression may name where it stands, and what it is.
    named: Vec<(String, Sort)>,
    /// The structures that have a stream of their own.
    streams: Vec<String>,
    /// Whether the first bit of a byte is its last.
    little: bool,
    /// The arrays, what is asked of each element, and what that is.
    arrays: Vec<(String, String, Sort)>,
    seq: Vec<String>,
    instances: Vec<String>,
    types: Vec<String>,
    /// How many names were given.
    names: usize,
    /// How many types this one is inside.
    inside: usize,
}

/// How deep an expression goes.
const DEEP: usize = 3;

/// A description of a few fields, instances and types.
pub fn description(choices: &mut Choices) -> String {
    let mut drawing = Drawing::new(choices);
    drawing.computed(choices);
    drawing.written()
}

/// At most so many bytes, for a description that is drawn after them: it may
/// take all the choices.
pub fn file(choices: &mut Choices, most: usize) -> Vec<u8> {
    let mut file: Vec<u8> = Vec::new();
    for _ in 0..choices.below(most + 1) {
        // What was read before is read again now and then: two values are
        // seldom the same otherwise.
        let before = choices.pick(&[0, 0, 0, 0, 1, 2, 4, 8]);
        let again = file.len().checked_sub(before).and_then(|at| file.get(at));
        file.push(match (again, choices.below(3 * BYTES.len())) {
            (Some(again), _) => *again,
            (None, at) if at < BYTES.len() => BYTES[at],
            (None, at) => (at * 97 + choices.below(97)) as u8,
        });
    }
    file
}

impl Drawing {
    /// A description of at most eight fields, one at least.
    pub fn new(choices: &mut Choices) -> Drawing {
        let mut drawing = Drawing::default();
        for _ in 0..=choices.below(8) {
            let field = drawing.field(choices);
            drawing.seq.push(field);
        }
        drawing.little = choices.one_in(4);
        drawing
    }

    /// At most four instances: most are computed, and others read
    /// somewhere.
    pub fn computed(&mut self, choices: &mut Choices) {
        for _ in 0..choices.below(5) {
            let id = self.next_name();
            let (mut keys, sort) = match choices.below(4) {
                0..3 => {
                    let sort = choices.pick(&Sort::ALL);
                    let value = self.expr(choices, sort, DEEP);
                    (format!("value: '{value}'"), sort)
                }
                _ => {
                    let mut within = vec![String::new(), "io: _root._io, ".into()];
                    let own = self.streams.iter().rev();
                    within.extend(own.map(|of| format!("io: {of}._io, ")));
                    let io = within.swap_remove(choices.below(within.len()));
                    let pos = self.small(choices);
                    let (read, sort) = self.read(choices);
                    (format!("{io}pos: '{pos}', {read}"), sort)
                }
            };
            if choices.one_in(6) {
                let cond = self.expr(choices, Sort::Flag, 2);
                keys += &format!(", if: '{cond}'");
            }
            self.instance(&id, &keys);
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

    /// A type: its name, and its keys.
    pub fn ty(&mut self, name: &str, keys: &str) {
        self.types.push(format!("{name}: {{{keys}}}"));
    }

    /// Says that an expression may name this, and what it is.
    pub fn name(&mut self, name: &str, sort: Sort) {
        self.named.push((name.into(), sort));
    }

    /// Puts the types the other way round.
    pub fn turned(&mut self) {
        self.types.reverse();
    }

    /// Has its instances no longer say where the stream is: when nothing asks
    /// for one, that is known of the first type alone.
    pub fn settled(&mut self) {
        for one in &mut self.instances {
            *one = one.replace("_io.eof", "false").replace("_io.pos", "0");
        }
    }

    /// The description whose only field is this one, of a type that has all
    /// that this description has. `keys` are the others of the field.
    pub fn inside(&self, id: &str, keys: &str) -> String {
        let within = |one: &String| {
            let one = one.replace("_root.", &format!("_root.{id}."));
            one.replace(&format!("_root.{id}._io"), "_root._io")
        };
        let all = |of: &[String]| of.iter().map(within).collect::<Vec<_>>();
        let [seq, instances] = [&self.seq, &self.instances].map(|of| all(of).join(", "));
        let mut types = all(&self.types);
        types.push(format!(
            "whole: {{seq: [{seq}], instances: {{{instances}}}}}"
        ));
        let outer = Drawing {
            little: self.little,
            seq: vec![format!("{{id: {id}, type: whole{keys}}}")],
            types,
            ..Drawing::default()
        };
        outer.written()
    }

    /// The description as it is written.
    pub fn written(&self) -> String {
        let lines = |of: &[String], start: &str| -> String {
            of.iter().map(|one| format!("  {start}{one}\n")).collect()
        };
        let bits = if self.little { "le" } else { "be" };
        let mut text =
            format!("meta: {{id: t, endian: le, bit-endian: {bits}, encoding: ASCII}}\n");
        text += "enums: {kinds: {0: none, 1: some, 255: last}}\n";
        text += &format!("seq:\n{}", lines(&self.seq, "- "));
        for (key, of) in [("types", &self.types), ("instances", &self.instances)] {
            if !of.is_empty() {
                text += &format!("{key}:\n{}", lines(of, ""));
            }
        }
        text
    }

    fn next_name(&mut self) -> String {
        self.names += 1;
        format!("v{}", self.names)
    }

    /// A pattern, with what each of its marks stands for.
    fn fill(&mut self, choices: &mut Choices, pattern: &str, deep: usize) -> String {
        let mut parts = pattern.split('@');
        let mut text = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let (mark, rest) = part.split_at(1);
            text += &match mark {
                "i" => self.expr(choices, Sort::Int, deep),
                "f" => self.expr(choices, Sort::Flag, deep),
                "r" => self.expr(choices, Sort::Float, deep),
                "t" => self.expr(choices, Sort::Text, deep),
                "b" => self.expr(choices, Sort::Bytes, deep),
                "e" => self.expr(choices, Sort::Enum, deep),
                "n" => self.small(choices),
                "s" => {
                    let sized = choices.pick(SIZED);
                    self.fill(choices, sized, deep)
                }
                "w" => (2 + choices.below(20)).to_string(),
                "c" => choices.pick(ENCODINGS).into(),
                "k" => {
                    let kinds = ["u1", "s1", "u2", "s2be", "u4be", "s4", "u8", "s8be"];
                    choices.pick(&kinds).into()
                }
                _ => unreachable!("@{mark} in {pattern}"),
            };
            text += rest;
        }
        text
    }

    /// The keys of what is read that is no structure, and what its value is.
    pub fn plain(&mut self, choices: &mut Choices) -> (String, Sort) {
        let (pattern, sort) = choices.pick(READ);
        (self.fill(choices, pattern, 1), sort)
    }

    /// The same, with what is checked of it now and then.
    fn read(&mut self, choices: &mut Choices) -> (String, Sort) {
        let (mut keys, sort) = self.plain(choices);
        // What must be there is checked by itself.
        if choices.one_in(12) && !keys.starts_with("contents") {
            let check = choices.pick(checks(sort));
            keys += &format!(", valid: {}", self.fill(choices, check, 1));
        }
        (keys, sort)
    }

    /// A field, which what is drawn after it may name.
    fn field(&mut self, choices: &mut Choices) -> String {
        let id = self.next_name();
        // What names one that may not be there says so: seldom of use.
        let (mut always, mut cond) = (true, String::new());
        if choices.one_in(6) {
            cond = format!(", if: '{}'", self.expr(choices, Sort::Flag, DEEP));
            always = choices.one_in(4);
        }
        let repeats = choices.one_in(6);
        let known = self.named.len();
        if repeats {
            self.named.push(("_index".into(), Sort::Int));
        }
        let (mut keys, asked) = match self.inside < 3 && choices.one_in(4) {
            true => self.structure(choices, &id),
            false => {
                let (keys, sort) = self.read(choices);
                (keys, vec![(String::new(), sort)])
            }
        };
        self.named.truncate(known);
        if repeats {
            keys += &self.repeated(choices, &asked);
            let each = asked.iter();
            let each = each.map(|(of, sort)| (id.clone(), of.clone(), *sort));
            self.arrays.extend(each);
            always = false;
        }
        if !always {
            self.streams.retain(|of| *of != id);
        }
        if always {
            let each = asked.into_iter();
            (self.named).extend(each.map(|(of, sort)| (format!("{id}{of}"), sort)));
        }
        format!("{{id: {id}, {keys}{cond}}}")
    }

    /// How often a field is read, of which these may be asked.
    fn repeated(&mut self, choices: &mut Choices, asked: &[(String, Sort)]) -> String {
        match choices.below(5) {
            0 | 1 => format!(", repeat: expr, repeat-expr: '{}'", self.small(choices)),
            2 => ", repeat: eos".to_string(),
            3 => ", repeat: until, repeat-until: '_io.eof'".to_string(),
            _ => {
                let known = self.named.len();
                self.named.push(("_index".into(), Sort::Int));
                let of_last = asked.iter().map(|(of, sort)| (format!("_{of}"), *sort));
                self.named.extend(of_last);
                let until = self.expr(choices, Sort::Flag, 2);
                self.named.truncate(known);
                format!(", repeat: until, repeat-until: '{until} or _io.eof'")
            }
        }
    }

    /// The keys of a structure of a type of its own, which has this name, and
    /// what may be asked of it: each with what follows the name.
    fn structure(&mut self, choices: &mut Choices, name: &str) -> (String, Vec<(String, Sort)>) {
        // What the first type has is named from it as well.
        let whose = match self.inside == 0 && choices.one_in(3) {
            true => "_root",
            false => "_parent",
        };
        let above = |name: &String| match name.starts_with("_root.") {
            true => name.clone(),
            false => format!("{whose}.{name}"),
        };
        let mut inner = Drawing {
            // What is asked of an element is asked where it is repeated.
            named: (self.named.iter())
                .filter(|(name, _)| name != "_index" && !name.starts_with("_."))
                .map(|(name, sort)| (above(name), *sort))
                .collect(),
            names: self.names,
            inside: self.inside + 1,
            ..Drawing::default()
        };
        let (mut params, mut args) = (Vec::new(), Vec::new());
        if choices.one_in(3) {
            for _ in 0..=choices.below(2) {
                let sort = choices.pick(&Sort::ALL[..5]);
                let (id, (declared, seen)) = (inner.next_name(), choices.pick(sort.handed()));
                args.push(self.expr(choices, sort, 2));
                params.push(format!("{{id: {id}, {declared}}}"));
                inner.named.push((id + seen, sort));
            }
        }
        let own = inner.named.len();
        for _ in 0..=choices.below(3) {
            let field = inner.field(choices);
            inner.seq.push(field);
        }
        if choices.one_in(3) {
            inner.computed(choices);
        }
        self.names = inner.names;
        let id = format!("t{}", self.next_name());
        let mut ty = format!("{id}: {{");
        if !params.is_empty() {
            ty += &format!("params: [{}], ", params.join(", "));
        }
        ty += &format!("seq: [{}]", inner.seq.join(", "));
        if !inner.instances.is_empty() {
            ty += &format!(", instances: {{{}}}", inner.instances.join(", "));
        }
        self.types.append(&mut inner.types);
        self.types.push(ty + "}");
        let called = match args.is_empty() {
            true => id.clone(),
            false => format!("'{id}({})'", args.join(", ")),
        };
        // Chosen among others, one time in four: it is said which it is.
        let (mut keys, mut path) = (format!("type: {called}"), ".".to_string());
        if choices.one_in(4) {
            let chosen = choices.pick(CHOSEN);
            keys = format!("type: {}", self.fill(choices, chosen, 1));
            keys = keys.replace('#', &called);
            path = format!(".as<{id}>.");
        }
        // In a stream of its own, one time in two.
        let sized = choices.pick(&["", "", ", size: '@n'", ", size-eos: true"]);
        keys += &self.fill(choices, sized, 1);
        let asked = inner.named.split_off(own).into_iter();
        let mut asked: Vec<_> = asked
            .map(|(name, sort)| (format!("{path}{name}"), sort))
            .collect();
        if !sized.is_empty() && path == "." {
            asked.push(("._io.size".into(), Sort::Int));
            self.streams.push(name.into());
        }
        (keys, asked)
    }

    /// A number that is small, most of the time: how many bytes or times.
    fn small(&mut self, choices: &mut Choices) -> String {
        match choices.below(8) {
            0..6 => choices.below(4).to_string(),
            6 => format!("({}) % 4", self.expr(choices, Sort::Int, 1)),
            _ => self.expr(choices, Sort::Int, 2),
        }
    }

    /// An expression whose value is of this sort, `deep` others inside one
    /// another at most. It is written between parentheses where another
    /// could follow it, and has no `'`.
    pub fn expr(&mut self, choices: &mut Choices, sort: Sort, deep: usize) -> String {
        if deep == 0 || choices.one_in(4) {
            return self.known(choices, sort);
        }
        let pattern = choices.pick(sort.made());
        self.fill(choices, pattern, deep - 1)
    }

    /// What needs no other expression: a constant, or what was read.
    fn known(&mut self, choices: &mut Choices, sort: Sort) -> String {
        let named = self.named.iter().filter(|(_, of)| *of == sort);
        let named: Vec<&String> = named.map(|(name, _)| name).collect();
        if !named.is_empty() && !choices.one_in(3) {
            // The last ones read come first.
            return named[named.len() - 1 - choices.below(named.len())].clone();
        }
        if !self.arrays.is_empty() && choices.one_in(3) {
            let (array, of, is) = self.arrays[choices.below(self.arrays.len())].clone();
            let extreme = [".min", ".max"];
            let compared = of.is_empty() && !matches!(is, Sort::Flag | Sort::Enum);
            if is == sort {
                let at = match compared && choices.one_in(3) {
                    true => choices.pick(&extreme),
                    false => choices.pick(TAKEN),
                };
                return format!("{array}{}{of}", self.fill(choices, at, 0));
            } else if sort == Sort::Int {
                return format!("{array}.size");
            }
        }
        choices.pick(sort.constants()).to_string()
    }
}
