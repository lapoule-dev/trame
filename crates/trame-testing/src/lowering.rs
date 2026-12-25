//! A description written as `.ksy`: its plan, or what is refused of it.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Parsed, Plan};
use trame_ksy::import::import;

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
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => told(lowered, &parsed, input),
        None => "no match".into(),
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

/// Where the reference engine stops, and where each field is.
pub fn spans(plan: &Plan, input: &[u8]) -> String {
    let Some(parsed) = plan::run(plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    let spans: Vec<String> = spans.collect();
    format!("{}: {}", parsed.end, spans.join(", "))
}
