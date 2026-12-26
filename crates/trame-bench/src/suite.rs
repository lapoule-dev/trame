//! The test suite of Kaitai Struct, read by trame and judged.
//!
//! Kaitai publishes a few hundred small descriptions, each with a file of
//! bytes and what a correct parser gives on it. Here they are data: a
//! definition, bytes, the values expected. The suite is a submodule, of
//! which nothing is copied into this repository; this command reads its
//! `formats`, `spec/ks` and `src`.
//!
//! For each specification ([`trame_ksy::kst`]) the description is lowered
//! and the bytes are read by the reference engine and by compiled code.
//! Then each assert is judged, twice when it can be:
//!
//! - **By the evaluator.** Both sides are evaluated by
//!   [`trame_core::expr`], over the data the parser writes as JSON
//!   ([`data`]), and compared.
//! - **By the engines**, when the value is a computed one, or one the
//!   evaluator cannot give. No engine finds a computed instance: it is in
//!   the data by the evaluator, and the lowering writes it out where it is
//!   used. So it is used: the description is read again with one more field
//!   after its first structure, of no byte when the two sides are equal and
//!   of a negative length, which is no match, when they are not
//!   ([`asked`]). The field
//!   stands in a description put around the one that is judged, which is
//!   left as it is. What cannot be lowered so is judged by the evaluator
//!   alone, and counted as such.
//!
//! A few descriptions decode bytes with functions that they name and do not
//! define: the parsers are given them ([`functions`]). A few name types that
//! they do not define (`ks-opaque-types`): each is read by the parser of the
//! description of the suite that has its name, by the same engine.
//!
//! A value that the data holds where the assert looks for it is also to be
//! written there as the evaluator gives it ([`data::Data::written`]).
//!
//! When an error is expected, trame passes when it says that the bytes do
//! not match: it has no other error for bytes that are wrong. Its reason is
//! reported beside the error expected, and not compared with it.
//!
//! The report holds no time, no date and no path of the machine.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use trame_cli::{Engine, Error, Failed, Functions, Parser};
use trame_core::expr::{self, EvalError, Expr};
use trame_core::lower::NEEDS_VALUES;
use trame_core::model::Library;
use trame_ksy::check::Refused;
use trame_ksy::kst::{self, Assert, Expected, Expects, Spec};
use trame_ksy::load::{LoadError, load_from};
use trame_ksy::yaml;

use trame_cli::corpus::read::not_given;

pub mod asked;
pub mod data;
pub mod functions;

use data::Data;

/// What a specification gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The two engines do not say the same.
    Disagree(String),
    /// An assert does not hold.
    Fails,
    /// The bytes have values expected, and are not what the description
    /// says: where and why.
    NoMatch(String),
    /// An error is expected, and the bytes are read.
    NoError,
    /// Both engines stopped before they could tell.
    GaveUp(String),
    /// The specification, or a file it names, cannot be read.
    Unreadable(String),
    /// The description is not lowered: what stands in the way, each once.
    Refused(Vec<String>),
    /// Every assert that could be judged holds, and some could not be.
    NotJudged,
    /// Every assert holds, or the error expected came: why the bytes do not
    /// match.
    Passes(Option<String>),
}

/// The outcomes in the order they are reported: the worst first.
const OUTCOMES: [&str; 9] = [
    "the engines disagree",
    "fails",
    "does not match",
    "error expected, none given",
    "the engines give up",
    "specification not read",
    "refused",
    "not judged",
    "passes",
];

impl Outcome {
    fn place(&self) -> usize {
        match self {
            Outcome::Disagree(_) => 0,
            Outcome::Fails => 1,
            Outcome::NoMatch(_) => 2,
            Outcome::NoError => 3,
            Outcome::GaveUp(_) => 4,
            Outcome::Unreadable(_) => 5,
            Outcome::Refused(_) => 6,
            Outcome::NotJudged => 7,
            Outcome::Passes(_) => 8,
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(OUTCOMES[self.place()])
    }
}

/// What judging an assert gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Holds,
    /// The value found.
    Fails(String),
    /// What cannot be evaluated.
    NotJudged(String),
}

/// What the engines say of an assert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Engines {
    /// The value is in the data: they gave it.
    NotAsked,
    Hold,
    Deny,
    /// Its values cannot be lowered: what stands in the way.
    Refuse(Vec<String>),
}

/// An assert, judged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    pub actual: String,
    pub expected: String,
    pub verdict: Verdict,
    pub engines: Engines,
}

/// One specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub outcome: Outcome,
    /// Empty when the bytes were not read.
    pub asserts: Vec<Judged>,
    /// The error the specification expects.
    pub error: Option<String>,
    /// Instances the parser leaves out, as `type/instance`.
    pub unread: Vec<String>,
}

impl Row {
    /// Whether nothing the suite says contradicts trame.
    pub fn stands(&self) -> bool {
        matches!(
            self.outcome,
            Outcome::Refused(_) | Outcome::NotJudged | Outcome::Passes(_)
        )
    }
}

/// Reads every specification of the suite, in the order of their names.
pub fn read(suite: &Path) -> io::Result<Vec<Row>> {
    read_from(suite, &[])
}

/// As [`read`], with directories where an import that starts with `/` is
/// looked for before those of the suite, in the order given: the gallery,
/// for the description of the suite that imports from it.
pub fn read_from(suite: &Path, dirs: &[PathBuf]) -> io::Result<Vec<Row>> {
    for dir in dirs {
        fs::read_dir(dir)?;
    }
    let mut specs = Vec::new();
    for entry in fs::read_dir(suite.join("spec/ks"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "kst") {
            specs.push(path);
        }
    }
    specs.sort();
    // An expression is walked by recursion, on more stack than a thread has.
    std::thread::scope(|scope| {
        let rows = || specs.iter().map(|file| row(suite, dirs, file)).collect();
        let thread = std::thread::Builder::new().stack_size(data::STACK);
        let rows = thread.spawn_scoped(scope, rows)?.join();
        Ok(rows.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    })
}

fn row(suite: &Path, dirs: &[PathBuf], file: &Path) -> Row {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let mut row = Row {
        name: name.into_owned(),
        outcome: Outcome::Passes(None),
        asserts: Vec::new(),
        error: None,
        unread: Vec::new(),
    };
    row.outcome = match kst::load(file) {
        Ok(spec) => outcome(suite, dirs, &spec, &mut row),
        // Without the place of the suite.
        Err(error) => Outcome::Unreadable(match error.key.is_empty() {
            true => format!("line {}: {}", error.line, error.msg),
            false => format!("line {}: `{}`: {}", error.line, error.key, error.msg),
        }),
    };
    row
}

/// Reads the bytes of a specification and judges what they give.
fn outcome(suite: &Path, dirs: &[PathBuf], spec: &Spec, row: &mut Row) -> Outcome {
    if let Expects::Error(error) = &spec.expects {
        row.error = Some(error.to_string());
    }
    let input = match fs::read(suite.join("src").join(&spec.data)) {
        Ok(input) => input,
        Err(error) => return Outcome::Unreadable(format!("{}: {error}", spec.data)),
    };
    let formats = suite.join("formats");
    let library = match description(&formats, dirs, &spec.id) {
        Ok(library) => library,
        Err(refused) => return refused,
    };
    let given = [Engine::Reference, Engine::Compiled].map(|engine| {
        let find = |name: &str| description(&formats, dirs, name).ok();
        functions::with_types(&library, engine, &find)
    });
    let engines = match Both::new(&library, &given) {
        Ok(engines) => engines,
        Err(refused) => return refused,
    };
    row.unread = engines.reference.unread().to_vec();
    let read = match engines.parse(&input) {
        Ok(read) => read,
        Err(outcome) => return outcome,
    };
    let why = || match engines.reference.explain(&input) {
        Ok(why) => why.map_or_else(|| "it matches".into(), |why| why.to_string()),
        Err(error) => format!("not told: {error}"),
    };
    let asserts = match (&spec.expects, read) {
        (Expects::Error(_), None) => return Outcome::Passes(Some(why())),
        (Expects::Error(_), Some(_)) => return Outcome::NoError,
        (Expects::Data(_), None) => return Outcome::NoMatch(why()),
        (Expects::Data(asserts), Some(read)) => (asserts, read),
    };
    let (asserts, read) = asserts;
    // JSON is YAML, and the crate has a reader of that.
    let read = match yaml::load(&read) {
        Ok(read) => read,
        Err(error) => return Outcome::Unreadable(format!("the data trame gives: {error}")),
    };
    let data = Data::new(&library, &read, &row.unread);
    for assert in asserts {
        match judge(&library, &given, &data, assert, &input) {
            Ok(judged) => row.asserts.push(judged),
            Err(outcome) => return outcome,
        }
    }
    let any = |is: fn(&Verdict) -> bool| row.asserts.iter().any(|one| is(&one.verdict));
    if any(|one| matches!(one, Verdict::Fails(_))) {
        Outcome::Fails
    } else if any(|one| matches!(one, Verdict::NotJudged(_))) {
        Outcome::NotJudged
    } else {
        Outcome::Passes(None)
    }
}

/// A description of the suite with what it imports. An import that starts
/// with `/` is looked for in the directories given, then in the directory
/// of the descriptions, then in the `ks_path` inside it, where the suite
/// keeps those that are looked up so.
fn description(formats: &Path, dirs: &[PathBuf], id: &str) -> Result<Library, Outcome> {
    let file = formats.join(format!("{id}.ksy"));
    let mut from = dirs.to_vec();
    from.push(formats.to_path_buf());
    let kept = formats.join("ks_path");
    if kept.is_dir() {
        from.push(kept);
    }
    let LoadError { file, error } = match load_from(&file, &from) {
        Ok(library) => return Ok(library),
        Err(error) => error,
    };
    if error.construct == "file/not readable" {
        let name = file.file_name().unwrap_or_default();
        return Err(Outcome::Unreadable(format!(
            "{}: {}",
            name.display(),
            error.msg
        )));
    }
    Err(Outcome::Refused(vec![error.construct]))
}

/// The two engines on one description.
struct Both {
    reference: Parser,
    compiled: Parser,
}

impl Both {
    /// `given` is what the parser of each is given.
    fn new(library: &Library, [reference, compiled]: &[Functions; 2]) -> Result<Both, Outcome> {
        let parser = |engine, given| {
            Parser::new_with(library, &[], engine, given).map_err(|error| match error {
                Error::Refused(constructs) => {
                    let names = constructs.into_iter().map(|one| one.construct);
                    let once: BTreeSet<String> = names.collect();
                    Outcome::Refused(once.into_iter().collect())
                }
                // A specification gives no value to the first type.
                Error::Params { .. } => Outcome::Refused(vec![NEEDS_VALUES.to_string()]),
                Error::NotGiven(missing) => Outcome::Refused(not_given(missing)),
                Error::Faults { faults, load } => {
                    let error = LoadError::from(Refused::Faults { faults, load });
                    Outcome::Refused(vec![error.error.construct])
                }
                error => Outcome::Disagree(format!("{} engine: {error}", engine.name())),
            })
        };
        Ok(Both {
            reference: parser(Engine::Reference, reference)?,
            compiled: parser(Engine::Compiled, compiled)?,
        })
    }

    /// The data of some bytes, when both engines give the same, or nothing
    /// when both say that the bytes do not match.
    fn parse(&self, input: &[u8]) -> Result<Option<String>, Outcome> {
        let (one, other) = (self.reference.parse(input), self.compiled.parse(input));
        same(one, other)
    }
}

/// What `parse` gave with one engine.
type Read = Result<Option<(usize, String)>, Failed>;

fn same(reference: Read, compiled: Read) -> Result<Option<String>, Outcome> {
    let shown = |read: &Read| match read {
        Ok(Some((end, data))) => format!("{end} bytes read, {data}"),
        Ok(None) => "no match".into(),
        Err(error) => error.to_string(),
    };
    if reference != compiled {
        let (one, other) = (shown(&reference), shown(&compiled));
        return Err(Outcome::Disagree(format!(
            "reference: {one}; compiled: {other}"
        )));
    }
    match reference {
        Ok(read) => Ok(read.map(|(_, data)| data)),
        Err(error) => Err(Outcome::GaveUp(error.to_string())),
    }
}

/// Judges one assert. An outcome instead: the engines do not agree on it.
fn judge(
    library: &Library,
    given: &[Functions; 2],
    data: &Data,
    assert: &Assert,
    input: &[u8],
) -> Result<Judged, Outcome> {
    let (expected, error) = match &assert.expected {
        Expected::Value(expected) => (expected.clone(), None),
        Expected::Error(error) => (format!("the error {error}"), Some(error)),
    };
    let mut judged = Judged {
        actual: assert.actual.clone(),
        expected,
        verdict: Verdict::Holds,
        engines: Engines::NotAsked,
    };
    let parsed = |text: &str| {
        expr::parse(text).map_err(|error| format!("expression that is not parsed: {error}"))
    };
    let actual = match parsed(&assert.actual) {
        Ok(actual) => actual,
        Err(form) => {
            judged.verdict = Verdict::NotJudged(form);
            return Ok(judged);
        }
    };
    let found = data.eval(&actual);
    let computed = data.computed();
    if error.is_some() {
        judged.verdict = match found {
            Ok(found) => Verdict::Fails(data.show(&found)),
            Err(error) if of_value(&error) => Verdict::Holds,
            Err(error) => Verdict::NotJudged(form(&error)),
        };
        return Ok(judged);
    }
    let expected = match parsed(&judged.expected) {
        Ok(expected) => expected,
        Err(form) => {
            judged.verdict = Verdict::NotJudged(form);
            return Ok(judged);
        }
    };
    let compared = found.map(|found| (found, data.eval(&expected)));
    judged.verdict = match compared {
        Ok((found, _)) if data.written(&actual, &found) == Some(false) => {
            let found = data.show(&found);
            Verdict::Fails(format!("{found}, which the data does not say"))
        }
        Ok((found, Ok(expected))) if data.agrees(&found, &expected) => Verdict::Holds,
        Ok((found, Ok(_))) => Verdict::Fails(data.show(&found)),
        Ok((_, Err(error))) => Verdict::NotJudged(form(&error)),
        Err(error) if of_value(&error) => Verdict::Fails(format!("an error: {error}")),
        Err(error) => Verdict::NotJudged(form(&error)),
    };
    let left = matches!(judged.verdict, Verdict::NotJudged(_));
    // No engine says that something was not read.
    if (computed || left) && expected != Expr::Name("null".into()) {
        judged.engines = by_engines(library, given, actual, expected, input)?;
        match (&judged.engines, &judged.verdict) {
            (Engines::Hold, Verdict::NotJudged(_)) => judged.verdict = Verdict::Holds,
            (Engines::Deny, Verdict::NotJudged(_)) => {
                judged.verdict = Verdict::Fails("another value".into());
            }
            (Engines::Deny, Verdict::Holds) => {
                let found = "the value expected by the evaluator, another by the engines";
                judged.verdict = Verdict::Fails(found.into());
            }
            _ => {}
        }
    }
    Ok(judged)
}

/// Whether an error is one of the values, that a parser would raise too,
/// and not of what the evaluator can say.
fn of_value(error: &EvalError) -> bool {
    matches!(
        error,
        EvalError::Overflow
            | EvalError::DivisionByZero
            | EvalError::IndexOutOfRange { .. }
            | EvalError::Invalid(_)
    )
}

/// What could not be evaluated, by its kind.
fn form(error: &EvalError) -> String {
    match error {
        EvalError::Unsupported(what) => what.clone(),
        error => format!("evaluator: {error}"),
    }
}

/// Whether the engines find the two sides equal once the bytes are read.
/// The question is asked from around the description ([`asked::asked`]);
/// when the lowering does not take it, what stood in the way is what is
/// said.
fn by_engines(
    library: &Library,
    given: &[Functions; 2],
    actual: Expr,
    expected: Expr,
    input: &[u8],
) -> Result<Engines, Outcome> {
    let engines = match Both::new(&asked::asked(library, actual, expected), given) {
        Ok(engines) => engines,
        Err(Outcome::Refused(constructs)) => return Ok(Engines::Refuse(constructs)),
        Err(outcome) => return Err(outcome),
    };
    Ok(match engines.parse(input)? {
        Some(_) => Engines::Hold,
        None => Engines::Deny,
    })
}

/// Text for a table cell.
fn plain(text: &str) -> String {
    text.replace('|', "\\|").replace(['\n', '\r'], " ")
}

/// Text for a table cell, as code.
fn code(text: &str) -> String {
    let text = plain(text);
    // A backtick inside needs a longer fence.
    match text.contains('`') {
        true => format!("`` {text} ``"),
        false => format!("`{text}`"),
    }
}

/// How many specifications something is in, how many places, and in how many
/// it is alone.
#[derive(Clone, Copy, Default)]
struct Count {
    specs: usize,
    places: usize,
    alone: usize,
}

/// Counts what each specification has: names, one for each place.
fn counts<'r>(each: impl Iterator<Item = Vec<&'r str>>) -> Vec<(&'r str, Count)> {
    let mut counts: BTreeMap<&str, Count> = BTreeMap::new();
    for names in each {
        let once: BTreeSet<&str> = names.iter().copied().collect();
        for name in names {
            counts.entry(name).or_default().places += 1;
        }
        for name in &once {
            let count = counts.get_mut(name).expect("counted above");
            count.specs += 1;
            count.alone += usize::from(once.len() == 1);
        }
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    // Those of the same count stay in the order of their names.
    counts.sort_by_key(|(_, count)| std::cmp::Reverse((count.specs, count.places)));
    counts
}

const HOW: &str = "\
`passes`: the two engines agree and every assert holds, or an error is
expected and trame says that the bytes do not match. `fails`: an assert does
not hold. `does not match`: values are expected and trame says that the
bytes are not what the description says. `refused`: the description is not
lowered. `not judged`: what could be judged holds, and an assert could not
be evaluated.

A value that no engine finds, a computed one, is worked out by the evaluator
of expressions, as in the data of trame, and by the engines when a comparison
of it can be lowered.
";

/// The report. `source` lines open it and say where the suite came from.
pub fn render(rows: &[Row], source: &[String]) -> String {
    let mut out = String::from("# The test suite of Kaitai Struct, read by trame\n\n");
    write_report(&mut out, rows, source).expect("a string takes all that is written");
    out
}

fn write_report(w: &mut String, rows: &[Row], source: &[String]) -> fmt::Result {
    let with = |place: usize| rows.iter().filter(move |row| row.outcome.place() == place);
    for line in source {
        writeln!(w, "- {line}")?;
    }
    writeln!(w, "- Specifications: {}", rows.len())?;
    let judged = || rows.iter().flat_map(|row| &row.asserts);
    let count = |is: fn(&Judged) -> bool| judged().filter(|one| is(one)).count();
    let holds = |one: &Judged| one.verdict == Verdict::Holds;
    writeln!(
        w,
        "- Asserts judged on bytes that were read: {}, of which {} hold",
        judged().count(),
        count(holds)
    )?;
    writeln!(
        w,
        "- Asserts that the data alone does not settle: {}, of which the engines confirm {}",
        count(|one| one.engines != Engines::NotAsked),
        count(|one| one.engines == Engines::Hold)
    )?;
    writeln!(w, "\n{HOW}\n| Outcome | Specifications |\n|---|---:|")?;
    for (place, title) in OUTCOMES.iter().enumerate() {
        writeln!(w, "| {title} | {} |", with(place).count())?;
    }

    writeln!(w, "\n## What stands in the way\n")?;
    writeln!(
        w,
        "\"Alone\" counts the specifications that nothing else stops.\n"
    )?;
    let refused = rows.iter().filter_map(|row| match &row.outcome {
        Outcome::Refused(names) => Some(names.iter().map(String::as_str).collect()),
        _ => None,
    });
    writeln!(w, "| Construct | Specifications | Alone |\n|---|---:|---:|")?;
    for (name, count) in counts(refused) {
        writeln!(w, "| {} | {} | {} |", code(name), count.specs, count.alone)?;
    }

    writeln!(w, "\n## The engines disagree\n")?;
    let mut none = true;
    for row in with(0) {
        if let Outcome::Disagree(how) = &row.outcome {
            writeln!(w, "- {}: {}", code(&row.name), plain(how))?;
            none = false;
        }
    }
    none_of(w, none)?;

    writeln!(w, "\n## Failures\n")?;
    let mut none = true;
    for row in rows {
        for one in &row.asserts {
            let Verdict::Fails(found) = &one.verdict else {
                continue;
            };
            if none {
                writeln!(w, "| Specification | Value | Found | Expected | Engines |")?;
                writeln!(w, "|---|---|---|---|---|")?;
            }
            none = false;
            let engines = match &one.engines {
                Engines::NotAsked => "-".into(),
                Engines::Hold => "the value expected".into(),
                Engines::Deny => "another value".into(),
                Engines::Refuse(names) => refuse(names),
            };
            let cells = [&row.name, &one.actual, found, &one.expected].map(|text| code(text));
            writeln!(w, "| {} | {engines} |", cells.join(" | "))?;
        }
    }
    none_of(w, none)?;

    writeln!(w, "\n## Values expected, and none read\n")?;
    let mut none = true;
    for row in rows {
        if let Outcome::NoMatch(why) | Outcome::GaveUp(why) | Outcome::Unreadable(why) =
            &row.outcome
        {
            let (name, outcome) = (code(&row.name), &row.outcome);
            writeln!(w, "- {name}: {outcome}: {}", plain(why))?;
            none = false;
        }
    }
    none_of(w, none)?;

    writeln!(w, "\n## Errors expected, none given\n")?;
    let mut none = true;
    for row in with(3) {
        let error = row.error.as_deref().unwrap_or_default();
        write!(w, "- {}: {}", code(&row.name), code(error))?;
        if !row.unread.is_empty() {
            write!(w, "; left unread: {}", codes(&row.unread))?;
        }
        writeln!(w)?;
        none = false;
    }
    none_of(w, none)?;

    writeln!(w, "\n## Errors expected and given\n")?;
    let mut none = true;
    for row in rows {
        if let Outcome::Passes(Some(why)) = &row.outcome {
            if none {
                writeln!(w, "| Specification | Error | Why there is no match |")?;
                writeln!(w, "|---|---|---|")?;
            }
            none = false;
            let error = row.error.as_deref().unwrap_or_default();
            let (name, error) = (code(&row.name), code(error));
            writeln!(w, "| {name} | {error} | {} |", plain(why))?;
        }
    }
    none_of(w, none)?;

    writeln!(w, "\n## Asserts that are not judged\n")?;
    let left = rows.iter().map(|row| {
        let forms = row.asserts.iter().filter_map(|one| match &one.verdict {
            Verdict::NotJudged(form) => Some(form.as_str()),
            _ => None,
        });
        forms.collect()
    });
    table(w, "What is not evaluated", &counts(left))?;

    writeln!(w, "\n## Computed values that no engine works out\n")?;
    let alone = rows.iter().map(|row| {
        let names = row.asserts.iter().flat_map(|one| match &one.engines {
            Engines::Refuse(names) => names.as_slice(),
            _ => &[],
        });
        names.map(String::as_str).collect()
    });
    table(w, "Construct", &counts(alone))?;

    writeln!(w, "\n## Specifications\n")?;
    writeln!(
        w,
        "\"By the evaluator alone\" counts the asserts that hold on a computed value\n\
         that the engines do not confirm, for the constructs named after.\n"
    )?;
    writeln!(
        w,
        "| Specification | Outcome | Asserts that hold | By the evaluator alone | Why |"
    )?;
    writeln!(w, "|---|---|---:|---:|---|")?;
    for row in rows {
        let held = row.asserts.iter().filter(|one| holds(one)).count();
        let held = match row.asserts.len() {
            0 => "-".into(),
            all => format!("{held} of {all}"),
        };
        let (mut alone, mut why) = (0, BTreeSet::new());
        for one in &row.asserts {
            match (&one.verdict, &one.engines) {
                (Verdict::NotJudged(form), _) => _ = why.insert(plain(form)),
                (Verdict::Holds, Engines::Refuse(names)) => {
                    alone += 1;
                    why.extend(names.iter().map(|name| code(name)));
                }
                _ => {}
            }
        }
        let why = match &row.outcome {
            Outcome::Refused(names) => codes(names),
            Outcome::NoError => code(row.error.as_deref().unwrap_or_default()),
            _ => why.into_iter().collect::<Vec<_>>().join(", "),
        };
        let (name, outcome) = (code(&row.name), &row.outcome);
        writeln!(w, "| {name} | {outcome} | {held} | {alone} | {why} |")?;
    }
    Ok(())
}

fn codes(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| code(name)).collect();
    names.join(", ")
}

fn refuse(names: &[String]) -> String {
    format!("cannot say: {}", codes(names))
}

fn none_of(w: &mut String, none: bool) -> fmt::Result {
    match none {
        true => writeln!(w, "None."),
        false => Ok(()),
    }
}

fn table(w: &mut String, title: &str, counts: &[(&str, Count)]) -> fmt::Result {
    if counts.is_empty() {
        return writeln!(w, "None.");
    }
    writeln!(w, "| {title} | Specifications | Asserts |\n|---|---:|---:|")?;
    for (name, count) in counts {
        writeln!(w, "| {} | {} | {} |", code(name), count.specs, count.places)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_engines_that_do_not_say_the_same_disagree() {
        let read = |end, data: &str| Ok(Some((end, data.to_string())));
        let gave_up = || Err(Failed::Run(trame_core::plan::Error::TooDeep));
        assert_eq!(same(read(1, "{}"), read(1, "{}")), Ok(Some("{}".into())));
        assert_eq!(same(Ok(None), Ok(None)), Ok(None));
        assert!(matches!(
            same(gave_up(), gave_up()),
            Err(Outcome::GaveUp(_))
        ));
        let told = "reference: 1 bytes read, {}; compiled: no match";
        let disagree = |how: &str| Err(Outcome::Disagree(how.into()));
        assert_eq!(same(read(1, "{}"), Ok(None)), disagree(told));
        for (one, other) in [
            (read(1, "{}"), read(2, "{}")),
            (read(1, "{}"), read(1, "[]")),
            (gave_up(), Ok(None)),
        ] {
            assert!(matches!(same(one, other), Err(Outcome::Disagree(_))));
        }

        let row = Row {
            name: "a".into(),
            outcome: Outcome::Disagree("one | other".into()),
            asserts: Vec::new(),
            error: None,
            unread: Vec::new(),
        };
        assert!(!row.stands());
        let report = render(&[row], &[]);
        assert!(report.contains("\n- `a`: one \\| other\n"), "{report}");
        assert!(
            report.contains("\n| the engines disagree | 1 |\n"),
            "{report}"
        );
    }

    #[test]
    fn a_value_that_the_data_says_otherwise_fails() {
        let description = "meta: {id: t}\nseq: [{id: a, type: u1}]\n\
                           instances: {b: {value: a + 1}}\n";
        let library = Library::alone(trame_ksy::import::import(description).unwrap());
        let assert = Assert {
            actual: "b".into(),
            expected: Expected::Value("3".into()),
        };
        let judged = |json: &str| {
            let read = yaml::load(json).unwrap();
            let data = Data::new(&library, &read, &[]);
            let judged = judge(&library, &Default::default(), &data, &assert, &[2]);
            judged.unwrap().verdict
        };
        assert_eq!(judged(r#"{"a":2,"b":3}"#), Verdict::Holds);
        assert_eq!(judged(r#"{"a":2}"#), Verdict::Holds);
        let fails = Verdict::Fails("3, which the data does not say".into());
        assert_eq!(judged(r#"{"a":2,"b":4}"#), fails);
    }

    #[test]
    fn what_stands_in_the_way_is_counted_the_most_common_first() {
        let each = [vec!["b", "b", "b"], vec!["a", "c"], vec!["a"], vec![]];
        let counts = counts(each.into_iter());
        let counts: Vec<_> = counts
            .iter()
            .map(|(name, count)| (*name, count.specs, count.places, count.alone))
            .collect();
        assert_eq!(counts, [("a", 2, 2, 1), ("b", 1, 3, 1), ("c", 1, 1, 0)]);
    }

    #[test]
    fn cells_cannot_break_the_table() {
        assert_eq!(code("a|b"), "`a\\|b`");
        assert_eq!(code("a`b"), "`` a`b ``");
        assert_eq!(code("two\nlines"), "`two lines`");
    }
}
