//! The formats that are known, put in their graph, and what is written of it.
//!
//! An arrow goes from one to another only for one of these reasons:
//!
//! - it was proven on their forms, and the kernel took the proof again;
//! - the lower one is said to be the upper one with something more
//!   (`formats/inside.tsv`): it is then inside it whatever that is.
//!
//! A form may be more than the format it comes from. A format is above
//! another only when its form is known to be all of it: otherwise what is
//! above both is their form, and both are under it.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};

use trame_core::model::known;
use trame_ksy::load::load_from;
use trame_ksy::{gallery, yaml};

use super::form::{Big, Count, Form, Item, Len, More, Place, Width, every_byte};
use super::graph::graph;
use super::proof::{Holes, Proof, prove};
use super::{common, draw};

/// Where an entry comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Any file.
    Any,
    /// Computed: what formats have in common.
    Common,
    /// Kaitai's gallery.
    Gallery,
    /// A description of `formats/`.
    Added,
    /// A structure of the model, written by hand.
    Model,
    /// Another format with something more.
    Inside,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Any => "any",
            Kind::Common => "common",
            Kind::Gallery => "gallery",
            Kind::Added => "added",
            Kind::Model => "model",
            Kind::Inside => "inside",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    /// Empty for what was computed.
    pub name: String,
    pub title: String,
    /// What it is, where it was not described by a structure.
    pub note: String,
    /// Where it is described, when that is not in the gallery.
    pub link: String,
    pub form: Form,
    /// Whether the form is known to be all of it.
    pub whole: bool,
    /// What is right above, and the proof when it is not by definition.
    pub parents: Vec<(usize, Option<Proof>)>,
}

/// The entries, each after those above it.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub entries: Vec<Entry>,
    /// How many forms were computed to make it.
    pub computed: usize,
}

/// The title that a description gives itself, and what it refers to when
/// that is one address.
fn title(file: &Path) -> io::Result<(String, String)> {
    let text = std::fs::read_to_string(file)?;
    let read = yaml::load(&text).ok();
    let title = read
        .as_ref()
        .and_then(|doc| doc.get("meta")?.get("title")?.text());
    let link = read.as_ref().and_then(|doc| doc.get("doc-ref")?.text());
    let link = link.filter(|link| link.starts_with("https://") || link.starts_with("http://"));
    let link = link.filter(|link| !link.contains(char::is_whitespace));
    Ok((
        title.unwrap_or_default().into(),
        link.unwrap_or_default().into(),
    ))
}

/// Every format of a directory of descriptions.
pub fn described(dir: &Path, kind: Kind, before: &str) -> io::Result<Vec<Entry>> {
    let one = |file: &PathBuf| {
        let library = load_from(file, &[dir])
            .map_err(|error| io::Error::other(format!("{}: {error}", file.display())))?;
        let (form, whole) = draw::form(&library);
        let name = gallery::name(dir, file);
        let (title, link) = title(file)?;
        Ok(Entry {
            kind,
            name: format!("{before}{}", name.trim_end_matches(".ksy")),
            title,
            note: String::new(),
            link,
            form,
            whole,
            parents: Vec::new(),
        })
    };
    gallery::ksy_files(dir)?.iter().map(one).collect()
}

/// The syntaxes that the model knows.
pub fn of_the_model() -> Vec<Entry> {
    let all = [
        ("json", "JSON", known::json()),
        ("yaml", "YAML, one document in block style", known::yaml()),
        ("lines", "Lines of printable ASCII", known::lines()),
    ];
    all.into_iter()
        .map(|(name, title, library)| {
            let (form, whole) = draw::form(&library);
            Entry {
                kind: Kind::Model,
                name: name.into(),
                title: title.into(),
                note: String::new(),
                link: String::new(),
                form,
                whole,
                parents: Vec::new(),
            }
        })
        .collect()
}

impl Tree {
    /// The graph of these formats, with those that a table says are inside
    /// another. It fails on a table that names no format, and on a proof
    /// that the kernel does not take.
    pub fn of(formats: Vec<Entry>, inside: &str) -> Result<Tree, String> {
        let forms: Vec<Form> = formats.iter().map(|one| one.form.clone()).collect();
        let graph = graph(&forms).ok_or("the forms in common do not end")?;
        let mut tree = Tree {
            entries: Vec::new(),
            computed: graph.computed,
        };
        let mut place = BTreeMap::new();
        // Each node is after those above it.
        for (at, node) in graph.nodes.iter().enumerate() {
            let above: Vec<usize> = node.parents.iter().map(|p| place[p]).collect();
            let itself = node.exact.iter().find(|&&one| at > 0 && formats[one].whole);
            let alone = at > 0 && node.holds.len() == 1 && node.exact.len() == 1;
            let own = match itself {
                Some(one) => Some(*one),
                None if alone => Some(node.exact[0]),
                None => None,
            };
            let entry = match own {
                Some(one) => formats[one].clone(),
                None => Entry {
                    kind: if at == 0 { Kind::Any } else { Kind::Common },
                    name: String::new(),
                    title: String::new(),
                    note: String::new(),
                    link: String::new(),
                    form: node.form.clone(),
                    whole: true,
                    parents: Vec::new(),
                },
            };
            let id = tree.put(entry, &above)?;
            place.insert(at, id);
            for &one in node.exact.iter().filter(|&&one| Some(one) != own) {
                tree.put(formats[one].clone(), &[id])?;
            }
        }
        for line in inside.lines().filter(|line| !line.starts_with('#')) {
            let parts: Vec<&str> = line.split('\t').collect();
            let [name, title, parent, note, link] = parts[..] else {
                return Err(format!("not five columns: {line}"));
            };
            let parent = tree
                .find(parent)
                .ok_or_else(|| format!("{name}: no format is named {parent}"))?;
            tree.entries.push(Entry {
                kind: Kind::Inside,
                name: name.into(),
                title: title.into(),
                note: note.into(),
                link: link.into(),
                form: tree.entries[parent].form.clone(),
                whole: false,
                parents: vec![(parent, None)],
            });
        }
        Ok(tree)
    }

    fn put(&mut self, mut entry: Entry, above: &[usize]) -> Result<usize, String> {
        for &parent in above {
            let outer = &self.entries[parent].form;
            let proof = prove(outer, &entry.form).filter(|p| p.check(outer, &entry.form));
            let proof = proof.ok_or_else(|| format!("{}: a proof does not hold", entry.name))?;
            entry.parents.push((parent, Some(proof)));
        }
        self.entries.push(entry);
        Ok(self.entries.len() - 1)
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.name == name)
    }

    /// All that is above an entry, the farthest first.
    pub fn above(&self, entry: usize) -> Vec<usize> {
        let mut found = vec![false; self.entries.len()];
        let mut todo = vec![entry];
        while let Some(at) = todo.pop() {
            for (parent, _) in &self.entries[at].parents {
                if !std::mem::replace(&mut found[*parent], true) {
                    todo.push(*parent);
                }
            }
        }
        (0..found.len()).filter(|&at| found[at]).collect()
    }

    /// The formats under each entry, itself not counted.
    pub fn under(&self) -> Vec<usize> {
        let mut under = vec![0; self.entries.len()];
        for at in 0..self.entries.len() {
            if self.entries[at].kind != Kind::Common && at > 0 {
                self.above(at)
                    .into_iter()
                    .for_each(|above| under[above] += 1);
            }
        }
        under
    }

    /// The graph as JSON, for the page that shows it.
    pub fn json(&self) -> String {
        let one = |entry: &Entry| {
            let parents = entry.parents.iter().map(|(at, proof)| match proof {
                None => format!("[{at}]"),
                Some(proof) => format!("[{at},{},{}]", proof.steps.len(), filled(&proof.holes)),
            });
            let also: Vec<String> = entry.form.also.iter().map(|one| items(one)).collect();
            format!(
                "{{\"kind\":{},\"name\":{},\"title\":{},\"note\":{},\"link\":{},\"whole\":{},\"text\":{},\"up\":[{}],\"form\":{},\"also\":[{}]}}",
                quoted(entry.kind.name()),
                quoted(&entry.name),
                quoted(&entry.title),
                quoted(&entry.note),
                quoted(&entry.link),
                entry.whole,
                entry.form.bytes != every_byte(),
                parents.collect::<Vec<_>>().join(","),
                items(&entry.form.items),
                also.join(","),
            )
        };
        let all: Vec<String> = self.entries.iter().map(one).collect();
        format!("[\n{}\n]", all.join(",\n"))
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            // The text also stands in a script of the page.
            '<' => out.push_str("\\u003c"),
            c if c.is_control() => write!(out, "\\u{:04x}", c as u32).expect("a string"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn filled(holes: &Holes) -> String {
    let one = |(hole, value): (&u32, &super::proof::Value)| {
        format!("[{hole},{},{:?}]", value.number, value.holes)
    };
    format!("[{}]", holes.iter().map(one).collect::<Vec<_>>().join(","))
}

fn wide(width: Width) -> String {
    match width {
        Width::Is(n) => n.to_string(),
        Width::Hole(hole) => format!("\"h{hole}\""),
        Width::Any => "null".into(),
    }
}

/// The items as arrays, each with its name first.
fn items(all: &[Item]) -> String {
    let one = |item: &Item| match item {
        Item::Gap(width) => format!("[\"gap\",{}]", wide(*width)),
        Item::Lit(bytes) => {
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("[\"lit\",\"{hex}\"]")
        }
        Item::Num { id, width, big } => {
            let big = match big {
                Big::Is(big) => u8::from(*big).to_string(),
                Big::Hole(hole) => format!("\"h{hole}\""),
                Big::Any => "null".into(),
            };
            format!("[\"num\",{id},{},{big}]", wide(*width))
        }
        Item::Sized { len, body } => {
            let len = match len {
                Len::Const(n) => format!("null,{n}"),
                Len::Field(id, More::Is(n)) => format!("{id},{n}"),
                Len::Field(id, More::Hole(hole)) => format!("{id},\"h{hole}\""),
            };
            format!("[\"sized\",{len},{}]", items(body))
        }
        Item::Term(byte) => format!("[\"term\",{byte}]"),
        Item::Rep { count, body } => {
            let count = match count {
                Count::Const(n) => format!("\"const\",{n}"),
                Count::Field(id) => format!("\"field\",{id}"),
                Count::End => "\"end\",0".into(),
                Count::Some => "\"some\",0".into(),
                Count::Any => "\"any\",0".into(),
            };
            format!("[\"rep\",{count},{}]", items(body))
        }
        Item::Opt(body) => format!("[\"opt\",{}]", items(body)),
        Item::Seek(Place::End(n)) => format!("[\"seek\",null,{n}]"),
        Item::Seek(Place::Field(id, More::Is(n))) => format!("[\"seek\",{id},{n}]"),
        Item::Seek(Place::Field(id, More::Hole(hole))) => format!("[\"seek\",{id},\"h{hole}\"]"),
        Item::Choice(all) => {
            let all: Vec<String> = all.iter().map(|one| items(one)).collect();
            format!("[\"choice\",[{}]]", all.join(","))
        }
    };
    format!("[{}]", all.iter().map(one).collect::<Vec<_>>().join(","))
}

/// A form in one line: `·` is bytes that may be anything, `·a` as many of
/// them as a hole says, `…` any number, `#0` the number that `[#0]` counts.
pub fn line(all: &[Item]) -> String {
    let hole = |hole: u32| match hole {
        0..26 => char::from(b'a' + hole as u8).to_string(),
        _ => format!("a{hole}"),
    };
    let one = |item: &Item| match item {
        Item::Gap(Width::Is(n)) => format!("·{n}"),
        Item::Gap(Width::Hole(id)) => format!("·{}", hole(*id)),
        Item::Gap(Width::Any) => "…".into(),
        Item::Lit(bytes) => format!("\"{}\"", bytes.escape_ascii()),
        Item::Num { id, width, big } => {
            let width = match width {
                Width::Is(n) => n.to_string(),
                Width::Hole(id) => hole(*id),
                Width::Any => "?".into(),
            };
            let big = match big {
                Big::Is(true) => " be".into(),
                Big::Is(false) => " le".into(),
                Big::Hole(id) => format!(" order {}", hole(*id)),
                Big::Any => String::new(),
            };
            format!("#{id}:u{width}{big}")
        }
        Item::Sized { len, body } => {
            let len = match len {
                Len::Const(n) => n.to_string(),
                Len::Field(id, More::Is(0)) => format!("#{id}"),
                Len::Field(id, More::Is(n)) => format!("#{id}{n:+}"),
                Len::Field(id, More::Hole(more)) => format!("#{id}+{}", hole(*more)),
            };
            format!("[{len}]{{{}}}", line(body))
        }
        Item::Term(byte) => format!("up to {byte:#04x}"),
        Item::Rep { count, body } => {
            let count = match count {
                Count::Const(n) => n.to_string(),
                Count::Field(id) => format!("#{id}"),
                Count::End => "to the end".into(),
                Count::Some => "one or more".into(),
                Count::Any => "any".into(),
            };
            format!("({}) × {count}", line(body))
        }
        Item::Opt(body) => format!("({})?", line(body)),
        Item::Seek(Place::End(n)) => format!("@end-{n}"),
        Item::Seek(Place::Field(id, More::Is(0))) => format!("@#{id}"),
        Item::Seek(Place::Field(id, More::Is(n))) => format!("@#{id}{n:+}"),
        Item::Seek(Place::Field(id, More::Hole(more))) => format!("@#{id}+{}", hole(*more)),
        Item::Choice(all) => {
            let all: Vec<String> = all.iter().map(|one| line(one)).collect();
            format!("({})", all.join(" | "))
        }
    };
    all.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// What the graph is, in Markdown.
pub fn render(tree: &Tree, source: &[String]) -> String {
    let mut out = String::from("# The graph of the known formats\n\n");
    source
        .iter()
        .for_each(|line| writeln!(out, "{line}").expect("a string"));
    let count = |kind| {
        tree.entries
            .iter()
            .filter(|entry| entry.kind == kind)
            .count()
    };
    let arrows: Vec<&Option<Proof>> = tree
        .entries
        .iter()
        .flat_map(|entry| entry.parents.iter().map(|(_, proof)| proof))
        .collect();
    let proven = arrows.iter().filter(|proof| proof.is_some()).count();
    let several = tree
        .entries
        .iter()
        .filter(|entry| entry.parents.len() > 1)
        .count();
    let formats = tree.entries.len() - 1 - count(Kind::Common);
    let silent = |entry: &&Entry| {
        entry.form.is_anything() && !matches!(entry.kind, Kind::Any | Kind::Common | Kind::Inside)
    };
    let rows = [
        ("Formats", formats),
        ("of Kaitai's gallery", count(Kind::Gallery)),
        ("described in `formats/`", count(Kind::Added)),
        ("of the model", count(Kind::Model)),
        ("another format with something more", count(Kind::Inside)),
        ("Ancestors in common, computed", count(Kind::Common)),
        ("Arrows", arrows.len()),
        ("proven, and the proof taken again by the kernel", proven),
        ("by definition", arrows.len() - proven),
        ("Entries with several parents", several),
        ("Forms computed", tree.computed),
        (
            "Formats whose form is known to be all of them",
            tree.entries
                .iter()
                .filter(|one| one.whole && !matches!(one.kind, Kind::Any | Kind::Common))
                .count(),
        ),
        (
            "Formats that refuse no file but one that is too short, or for a reason that is not followed",
            tree.entries.iter().filter(silent).count(),
        ),
        (
            "Fixed bytes, not zero, that two formats must share",
            common::LEAST,
        ),
    ];
    out.push_str("\n| | Count |\n|---|---:|\n");
    for (name, n) in rows {
        writeln!(out, "| {name} | {n} |").expect("a string");
    }
    out.push_str("\n## Ancestors in common\n\n");
    out.push_str("Most formats first. `·a` is a number of bytes that each format sets, `…` any number of them. `#0:u4 be` is a number of four bytes, the highest first, `#0:ub order c` one whose size and order each format sets, and `[#0]` as many bytes. `@#0` goes to the byte of that number, `@end-8` to eight before the end, and `&` starts again from the first byte.\n\n");
    out.push_str("| | Formats | Under | Structure |\n|---|---:|---|---|\n");
    let under = tree.under();
    for (at, entry) in tree.entries.iter().enumerate() {
        if entry.kind == Kind::Common {
            let up: Vec<String> = entry.parents.iter().map(|(p, _)| p.to_string()).collect();
            let form = match entry.form.items.is_empty() {
                true => format!("only {} of the 256 bytes", entry.form.bytes.len()),
                false => {
                    let all: Vec<String> = entry.form.sequences().map(|one| line(one)).collect();
                    format!("`{}`", all.join(" & ").replace('|', "\\|"))
                }
            };
            writeln!(out, "| {at} | {} | {} | {form} |", under[at], up.join(", "))
                .expect("a string");
        }
    }
    out.push_str("\n## Formats\n\n| Format | Right under |\n|---|---|\n");
    let mut names: Vec<(&str, String)> = tree
        .entries
        .iter()
        .filter(|entry| !entry.name.is_empty())
        .map(|entry| {
            let up = entry
                .parents
                .iter()
                .map(|(p, _)| match (p, &tree.entries[*p].name) {
                    (0, _) => "any file".to_string(),
                    (p, name) if name.is_empty() => p.to_string(),
                    (_, name) => format!("`{name}`"),
                });
            (entry.name.as_str(), up.collect::<Vec<_>>().join(", "))
        })
        .collect();
    names.sort_unstable();
    for (name, up) in names {
        writeln!(out, "| `{name}` | {up} |").expect("a string");
    }
    out
}

/// The page that shows the graph, whole in one file. `revision` is that of
/// the gallery, whose descriptions the page links to.
pub fn page(tree: &Tree, revision: &str) -> String {
    include_str!("page.html")
        .replacen("/*GRAPH*/[]", &tree.json(), 1)
        .replacen("REVISION", revision, 1)
}
