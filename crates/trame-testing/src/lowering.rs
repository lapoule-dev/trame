//! A description written as `.ksy`: its plan, or what is refused of it.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

use trame_core::computed::{Known, Uncomputed};
use trame_core::contents::{self, Pass};
use trame_core::expr::EvalError;
use trame_core::json::{Unwritten, Written, json, with_computed};
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Functions, Op, Parsed, Plan, Rule, Span};
use trame_ksy::import::import;

use crate::tables::{bytes, table};

/// A description with the header that most tests want, in ASCII.
pub fn described(rest: &str) -> String {
    described_in("ASCII", rest)
}

/// The same with another encoding.
pub fn described_in(encoding: &str, rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: {encoding}\n{rest}")
}

/// A description that imports no other.
pub fn library(source: &str) -> Library {
    libraries(&[source], &[&[]])
}

/// Descriptions, and which of them each one imports.
pub fn libraries(sources: &[&str], imports: &[&[usize]]) -> Library {
    let root = |source: &&str| import(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    Library {
        roots: sources.iter().map(root).collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

/// The plan of a description, which nothing of it is refused for.
pub fn lowered(source: &str) -> Lowered {
    made(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

/// The plan of a library, or the constructs that are refused, by name.
pub fn made(library: &Library) -> Result<Lowered, Vec<String>> {
    lower(library).map_err(|refused| refused.iter().map(ToString::to_string).collect())
}

/// What is refused of a description, by name: `lowered` when nothing is.
pub fn refused(source: &str) -> Vec<String> {
    let made = made(&library(source));
    made.map_or_else(|refused| refused, |_| vec!["lowered".into()])
}

/// The data that the reference engine reads, `no match`, or why it gave up.
pub fn data_of(lowered: &Lowered, input: &[u8]) -> String {
    match plan::run(&lowered.plan, input) {
        Ok(Some(parsed)) => json(lowered, &parsed, input).unwrap(),
        Ok(None) => "no match".into(),
        Err(error) => error.to_string(),
    }
}

/// The same, and the instances that were left out.
pub fn found(lowered: &Lowered, input: &[u8]) -> String {
    match plan::run(&lowered.plan, input) {
        Ok(Some(parsed)) => told(lowered, &parsed, input),
        Ok(None) => "no match".into(),
        Err(error) => error.to_string(),
    }
}

/// The data of what an engine found, and the instances that were left out.
pub fn told(lowered: &Lowered, parsed: &Parsed, input: &[u8]) -> String {
    let mut out = json(lowered, parsed, input).unwrap();
    for left in lowered.left_out(parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// What the reference engine reads with a description that asks for no
/// instance in vain.
pub fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    found(&lowered, input)
}

/// The data of a file read with these functions, and what the description
/// computes from it: `None` when it is no match, and why the run gave up in
/// place of the data when it did. The numbers it computes are those that the
/// evaluator gives, name by name, and a pass over the fields tells the same
/// data ([`told_alike`]).
pub fn written(
    library: &Library,
    lowered: &Lowered,
    functions: &Functions,
    input: &[u8],
) -> Result<Option<Written>, Unwritten> {
    let most = plan::most_steps(input.len());
    let (parsed, ..) = plan::run_with(&lowered.plan, input, most, functions);
    let parsed = match parsed {
        Ok(Some(parsed)) => parsed,
        Ok(None) => return Ok(None),
        Err(error) => {
            let (json, uncomputed) = (error.to_string(), Vec::new());
            return Ok(Some(Written { json, uncomputed }));
        }
    };
    let known = Known::of(library, lowered);
    told_alike(library, lowered, known.clone(), &parsed, input);
    let Some(known) = known else {
        let (json, uncomputed) = (json(lowered, &parsed, input)?, Vec::new());
        return Ok(Some(Written { json, uncomputed }));
    };
    let [quickly, by_name] = [known.clone(), known.by_name_only()]
        .map(|known| with_computed((library, &Arc::new(known)), lowered, &parsed, input));
    // The evaluator gives up on what is past 128 bits, where a plan knows its
    // low bits: `(1 << 200) & 255`.
    let past = |one: &Uncomputed| one.why == EvalError::Overflow;
    if let (Ok(quickly), Ok(by_name)) = (&quickly, &by_name)
        && !by_name.uncomputed.iter().any(past)
    {
        assert_eq!(quickly, by_name);
    }
    quickly.map(Some)
}

/// Holds what a pass tells of a file to what is told of its values once they
/// are in memory: the first events, as many as it tells, or all of them.
fn told_alike(
    library: &Library,
    lowered: &Lowered,
    known: Option<Known>,
    parsed: &Parsed,
    input: &[u8],
) {
    let Some(pass) = Pass::of(lowered, known.as_ref()) else {
        return;
    };
    let mut events = Vec::new();
    let told = pass.tell(lowered, parsed, input, &mut |event| events.push(event));
    let made = match known {
        Some(known) => {
            let described = (library, &Arc::new(known));
            contents::with_computed(described, lowered, parsed, input).map(|filled| filled.contents)
        }
        None => contents::contents(lowered, parsed, input),
    };
    let Ok(made) = made else {
        assert!(told.is_err(), "told to the end, and there is no data");
        return;
    };
    let mut all = Vec::new();
    made.root().tell(|event| all.push(event));
    match told {
        Ok(()) => assert_eq!(events.len(), all.len()),
        Err(stopped) => assert_eq!(events.len(), stopped.told),
    }
    for (index, (told, made)) in events.iter().zip(&all).enumerate() {
        // Two that are no number are the same here.
        let same = told == made || format!("{told:?}") == format!("{made:?}");
        assert!(same, "event {index}: {told:?} told, {made:?} made");
    }
}

/// The same as text, for a description that asks for no instance in vain:
/// the data, and each value that could not be worked out after a `; `.
pub fn worked_out(source: &str, functions: &Functions, input: &[u8]) -> String {
    let library = library(source);
    let lowered = lowered(source);
    assert_eq!(lowered.unread, [""; 0], "{source}");
    match written(&library, &lowered, functions, input).expect("too much") {
        Some(written) => written
            .uncomputed
            .iter()
            .fold(written.json, |data, one| format!("{data}; {one}")),
        None => "no match".into(),
    }
}

/// Holds what is read with these functions and computed from it, said as
/// [`reads`] says what is read: see [`worked_out`].
#[track_caller]
pub fn computes(source: &str, functions: &Functions, lines: &str) {
    table(lines, |cells| match (source.contains('$'), cells) {
        (true, [part, input]) => worked_out(&source.replace('$', part), functions, &bytes(input)),
        (false, [input]) => worked_out(source, functions, &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

/// Where the reference engine stops, and where each field that was read is.
/// What the plan worked out itself is no such field: see [`recorded`].
pub fn spans(plan: &Plan, input: &[u8]) -> String {
    let Some(parsed) = plan::run(plan, input).unwrap() else {
        return "no match".into();
    };
    let worked_out = worked_out_by(plan);
    let read = |span: &&Span| !worked_out.contains(&span.field);
    let spans = parsed.spans.iter().filter(read).map(|span| {
        let name = &plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    let spans: Vec<String> = spans.collect();
    format!("{}: {}", parsed.end, spans.join(", "))
}

/// The fields of a plan that are numbers it works out itself.
fn worked_out_by(plan: &Plan) -> BTreeSet<u32> {
    let mut fields = BTreeSet::new();
    for rule in &plan.rules {
        rule.body.each(&mut |op| {
            if let Op::Worth { field, .. } = op {
                fields.insert(*field);
            }
        });
    }
    fields
}

/// The numbers that the plan worked out itself, in the order it did, each as
/// 64 bits with a sign: `t/x 5, t/y -1`.
pub fn recorded(lowered: &Lowered, input: &[u8]) -> String {
    let plan = &lowered.plan;
    let Some(parsed) = plan::run(plan, input).unwrap() else {
        return "no match".into();
    };
    let worked_out = worked_out_by(plan);
    let theirs = |span: &&Span| worked_out.contains(&span.field);
    let numbers = parsed.spans.iter().filter(theirs).map(|span| {
        let name = &plan.fields[span.field as usize];
        format!("{name} {}", span.start as i64)
    });
    numbers.collect::<Vec<_>>().join(", ")
}

/// The instances that a plan leaves unread, each with what was refused of
/// it: `t/x <- at: construct; at: construct`.
pub fn unread(lowered: &Lowered) -> Vec<String> {
    assert_eq!(lowered.unread.len(), lowered.why_unread.len());
    let both = lowered.unread.iter().zip(&lowered.why_unread);
    both.map(|(name, why)| {
        let why: Vec<String> = why.iter().map(ToString::to_string).collect();
        format!("{name} <- {}", why.join("; "))
    })
    .collect()
}

/// Holds what is read with a description, `bytes => data`, no instance being
/// left unread: see [`table`]. When the description has a `$`, each line says
/// first what stands there: `part => bytes => data`.
#[track_caller]
pub fn reads(source: &str, lines: &str) {
    held(source, lines, |lowered, input| {
        let unread: String = unread(lowered)
            .iter()
            .map(|one| format!("; unread {one}"))
            .collect();
        found(lowered, input) + &unread
    });
}

/// Holds which instances are left unread, each with what was refused of it:
/// `part => t/x <- at: construct`, or `all read`.
#[track_caller]
pub fn unreads(source: &str, lines: &str) {
    table(lines, |cells| {
        let unread = unread(&lowered(&source.replace('$', cells[0]))).join(", ");
        if unread.is_empty() {
            "all read".into()
        } else {
            unread
        }
    });
}

/// Where each field is, said as [`reads`] says what is read.
#[track_caller]
pub fn places(source: &str, lines: &str) {
    held(source, lines, |lowered, input| spans(&lowered.plan, input));
}

/// Holds whether a field named `same` is read, said as [`reads`] says what
/// is read: `true`, `false`, or `no match`.
#[track_caller]
pub fn holds(source: &str, lines: &str) {
    held(source, lines, same);
}

/// Holds what is said of each of these inputs, which are between `|`:
/// `part => 1 2 -`, `-` being no match.
#[track_caller]
pub fn each(source: &str, inputs: &str, lines: &str, said: impl Fn(&Lowered, &[u8]) -> String) {
    let inputs: Vec<Vec<u8>> = inputs.split('|').map(bytes).collect();
    table(lines, |cells| {
        match made(&library(&source.replace('$', cells[0]))) {
            Ok(lowered) => {
                let read = inputs.iter().map(|input| said(&lowered, input));
                read.collect::<Vec<_>>().join(" ").replace("no match", "-")
            }
            Err(refused) => format!("refused: {}", refused.join("; ")),
        }
    });
}

/// Holds how many bytes the field `x` takes of each of these inputs: see
/// [`each`] and [`shown`].
#[track_caller]
pub fn shows(source: &str, inputs: &str, lines: &str) {
    each(source, inputs, lines, shown);
}

/// Holds whether the field `same` is read of each of these inputs: see
/// [`each`] and [`same`].
#[track_caller]
pub fn whether(source: &str, inputs: &str, lines: &str) {
    each(source, inputs, lines, same);
}

/// Whether a field named `same` is read: `true`, `false`, or `no match`.
#[track_caller]
pub fn same(lowered: &Lowered, input: &[u8]) -> String {
    match data_of(lowered, input).as_str() {
        "no match" => "no match".into(),
        data => data.contains("\"same\":").to_string(),
    }
}

/// How many bytes each field `x` takes, which is how a description shows a
/// number: `5`, or `2,3` when there are several. Zeros follow the bytes
/// given, for it to be read.
#[track_caller]
pub fn shown(lowered: &Lowered, input: &[u8]) -> String {
    let plan = &lowered.plan;
    let Some(parsed) = plan::run(plan, &[input, &[0; 320]].concat()).unwrap() else {
        return "no match".into();
    };
    let of_x = |span: &&Span| plan.fields[span.field as usize].ends_with("/x");
    let sizes = parsed.spans.iter().filter(of_x);
    let sizes: Vec<String> = sizes
        .map(|span| (span.end - span.start).to_string())
        .collect();
    sizes.join(",")
}

/// This text for each number, which stands for `#` in it: the one after for
/// `#+`, and the one before for `#-`.
pub fn numbered(numbers: impl IntoIterator<Item = usize>, between: &str, text: &str) -> String {
    let one = |at: usize| {
        text.replace("#+", &(at + 1).to_string())
            .replace("#-", &at.wrapping_sub(1).to_string())
            .replace('#', &at.to_string())
    };
    let all: Vec<_> = numbers.into_iter().map(one).collect();
    all.join(between)
}

/// How many numbers the first rule of the plan of a description keeps.
pub fn slots(source: &str) -> usize {
    lowered(source).plan.rules[0].slots
}

/// The rule of a plan that has this name.
#[track_caller]
pub fn rule<'a>(lowered: &'a Lowered, name: &str) -> &'a Rule {
    let rule = lowered.plan.rules.iter().find(|rule| rule.name == name);
    rule.unwrap_or_else(|| panic!("no rule {name}"))
}

/// Holds what is said of the plan of a description and of some bytes. What
/// has no plan is `refused: ` and why.
#[track_caller]
pub fn held(source: &str, lines: &str, said: impl Fn(&Lowered, &[u8]) -> String) {
    // A plan is made once for the lines that follow one another.
    let last = RefCell::new((String::new(), None));
    table(lines, |cells| {
        let (part, input) = match (source.contains('$'), cells) {
            (true, [part, input]) => (*part, *input),
            (false, [input]) => ("", *input),
            _ => panic!("so many cells: {cells:?}"),
        };
        let mut last = last.borrow_mut();
        if last.1.is_none() || last.0 != part {
            let lowered = made(&library(&source.replace('$', part)));
            *last = (part.to_string(), Some(lowered));
        }
        match last.1.as_ref().unwrap() {
            Ok(lowered) => said(lowered, &bytes(input)),
            Err(refused) => format!("refused: {}", refused.join("; ")),
        }
    });
}

/// Holds what is refused of a description where each part stands for `$`:
/// `part => what is refused`, one after the other with `; ` between, or
/// `lowered`.
#[track_caller]
pub fn refuses(source: &str, lines: &str) {
    table(lines, |cells| {
        let [part] = cells else {
            panic!("so many cells: {cells:?}");
        };
        refused(&source.replace('$', part)).join("; ")
    });
}
