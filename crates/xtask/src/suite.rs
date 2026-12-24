//! Every test of the workspace: built once, then as many test programs at a
//! time as there are cores. Cargo runs them one after the other.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{cargo, output, short};

/// How many failures are shown, and how many lines of each.
const SHOWN: usize = 8;
const LINES: usize = 12;

/// A test program, and where it runs: in its crate, as cargo runs it.
struct Program {
    name: String,
    path: PathBuf,
    at: PathBuf,
}

/// What a test program said.
struct Ran {
    name: String,
    took: Duration,
    ended_well: bool,
    said: String,
}

/// Builds and runs every test. Gives one line, or what failed.
pub fn run(root: &Path) -> Result<String, String> {
    let begun = Instant::now();
    let build = ["test", "--no-run", "--quiet", "--message-format=json"];
    let programs = programs(&output(cargo(root, &build)).map_err(|why| errors(&why))?);
    let built = begun.elapsed();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let ran = Mutex::new(Vec::new());
    let left = Mutex::new(programs.iter());
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let said = ended("documentation", cargo(root, &["test", "--quiet", "--doc"]));
            ran.lock().unwrap().push(said);
        });
        for _ in 0..cores {
            scope.spawn(|| {
                loop {
                    let Some(program) = left.lock().unwrap().next() else {
                        break;
                    };
                    let mut command = Command::new(&program.path);
                    command.current_dir(&program.at);
                    command.args(["--quiet", "--test-threads=2"]);
                    let said = ended(&program.name, command);
                    ran.lock().unwrap().push(said);
                }
            });
        }
    });
    let times = (built, begun.elapsed() - built);
    summary(ran.into_inner().unwrap(), times)
}

/// The test programs that cargo says it built.
fn programs(messages: &str) -> Vec<Program> {
    let messages = messages
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok());
    let program = |message: Value| {
        let test = message["profile"]["test"].as_bool()?;
        let manifest = Path::new(message["manifest_path"].as_str()?);
        test.then_some(Program {
            name: message["target"]["name"].as_str()?.into(),
            path: message["executable"].as_str()?.into(),
            at: manifest.parent()?.into(),
        })
    };
    messages.filter_map(program).collect()
}

/// The errors of a build that failed, without the messages around them.
fn errors(said: &str) -> String {
    let rendered = said.lines().filter_map(|line| {
        let message: Value = serde_json::from_str(line).ok()?;
        let error = message["message"]["level"] == "error";
        let text = message["message"]["rendered"].as_str()?;
        error.then(|| short(text, LINES))
    });
    let rendered: Vec<String> = rendered.take(SHOWN).collect();
    match rendered.is_empty() {
        true => short(said, LINES),
        false => format!("the tests do not build:\n{}", rendered.join("\n")),
    }
}

/// Runs a program to its end.
fn ended(name: &str, mut command: Command) -> Ran {
    let begun = Instant::now();
    let (ended_well, said) = match command.output() {
        Ok(out) => {
            let both = [out.stdout, out.stderr].concat();
            let said = String::from_utf8_lossy(&both).into_owned();
            (out.status.success(), said)
        }
        Err(error) => (false, error.to_string()),
    };
    Ran {
        name: name.into(),
        took: begun.elapsed(),
        ended_well,
        said,
    }
}

/// One line for all the tests, or what failed.
fn summary(mut ran: Vec<Ran>, (built, run): (Duration, Duration)) -> Result<String, String> {
    let count = |what: &str| -> usize { ran.iter().map(|one| counted(&one.said, what)).sum() };
    let (passed, failed, ignored) = (count("passed"), count("failed"), count("ignored"));
    let bad: Vec<&Ran> = ran.iter().filter(|one| !one.ended_well).collect();
    let mut told: Vec<String> = bad.iter().take(SHOWN).map(|one| failures(one)).collect();
    let programs = ran.len();
    let line = format!("{programs} test programs: {passed} passed, {failed} failed");
    if !bad.is_empty() {
        told.push(format!("{line}, in {} programs", bad.len()));
        return Err(told.join("\n"));
    }
    ran.sort_by_key(|one| std::cmp::Reverse(one.took));
    let slow = ran.iter().take(3);
    let slow: Vec<String> = slow
        .map(|one| format!("{} {} s", one.name, one.took.as_secs()))
        .collect();
    Ok(format!(
        "{line}, {ignored} ignored; built in {} s, run in {} s; the longest: {}",
        built.as_secs(),
        run.as_secs(),
        slow.join(", ")
    ))
}

/// The number before a word in the lines that sum up a test program.
fn counted(said: &str, what: &str) -> usize {
    let sums = said
        .lines()
        .filter(|line| line.starts_with("test result: "));
    let number = |line: &str| {
        let part = line.split("; ").find(|part| part.ends_with(what))?;
        part.split(' ').rev().nth(1)?.parse::<usize>().ok()
    };
    sums.filter_map(number).sum()
}

/// The tests that failed in a program, each with the first lines of what it
/// said, or the end of what the program said when it names none.
fn failures(ran: &Ran) -> String {
    let each = ran.said.split("\n---- ").skip(1).map(|one| {
        let one = one.split("\n\nfailures:\n").next().unwrap_or(one);
        format!("---- {}", short(one, LINES))
    });
    let each: Vec<String> = each.take(SHOWN).collect();
    let said = match each.is_empty() {
        true => {
            let lines: Vec<&str> = ran.said.lines().collect();
            lines[lines.len().saturating_sub(LINES)..].join("\n")
        }
        false => each.join("\n"),
    };
    format!("FAILED in {}\n{said}", ran.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAILED: &str = "
running 3 tests
..F
failures:

---- a_test stdout ----
thread 'a_test' panicked at x.rs:1:
left: 1

---- other stdout ----
thread 'other' panicked at y.rs:2:


failures:
    a_test
    other

test result: FAILED. 1 passed; 2 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.1s
";

    fn ran(name: &str, seconds: u64, ended_well: bool, said: &str) -> Ran {
        Ran {
            name: name.into(),
            took: Duration::from_secs(seconds),
            ended_well,
            said: said.into(),
        }
    }

    const TIMES: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(7));

    #[test]
    fn all_well_is_one_line() {
        let ok = "test result: ok. 12 passed; 0 failed; 3 ignored; 0 measured\n";
        let twice = ok.repeat(2);
        let all = vec![ran("short", 1, true, ok), ran("long", 9, true, &twice)];
        let line = "2 test programs: 36 passed, 0 failed, 9 ignored; built in 5 s, \
                    run in 7 s; the longest: long 9 s, short 1 s";
        assert_eq!(summary(all, TIMES).as_deref(), Ok(line));
    }

    #[test]
    fn only_what_failed_is_shown() {
        let ok = "test result: ok. 12 passed; 0 failed; 3 ignored; 0 measured\n";
        let all = vec![ran("good", 1, true, ok), ran("bad", 1, false, FAILED)];
        let shown = "FAILED in bad
---- a_test stdout ----
thread 'a_test' panicked at x.rs:1:
left: 1
---- other stdout ----
thread 'other' panicked at y.rs:2:
2 test programs: 13 passed, 2 failed, in 1 programs";
        assert_eq!(summary(all, TIMES).unwrap_err(), shown);
    }

    #[test]
    fn a_program_that_stops_short_fails_with_the_end_of_what_it_said() {
        let said: String = (0..30).map(|line| format!("line {line}\n")).collect();
        let why = summary(vec![ran("stopped", 1, false, &said)], TIMES).unwrap_err();
        assert!(why.starts_with("FAILED in stopped\nline 18\n"), "{why}");
        assert!(why.contains("line 29\n1 test programs: 0 passed"), "{why}");
    }

    #[test]
    fn a_test_program_is_one_that_cargo_built_for_tests() {
        let of = |test: bool, path: &str| {
            format!(
                r#"{{"profile":{{"test":{test}}},"manifest_path":"/w/a/Cargo.toml","target":{{"name":"n"}},"executable":{path}}}"#
            )
        };
        let messages = [
            of(true, r#""/t/one""#),
            of(false, r#""/t/two""#),
            of(true, "null"),
            r#"{"reason":"build-finished"}"#.into(),
            "not JSON".into(),
        ];
        let found = programs(&messages.join("\n"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, Path::new("/t/one"));
        assert_eq!(found[0].at, Path::new("/w/a"));
    }

    #[test]
    fn a_build_that_fails_shows_its_errors() {
        let said = r#"{"message":{"level":"warning","rendered":"w"}}
{"message":{"level":"error","rendered":"error: one\n --> x.rs:1\n"}}"#;
        assert_eq!(
            errors(said),
            "the tests do not build:\nerror: one\n --> x.rs:1"
        );
        assert_eq!(errors("no JSON at all"), "no JSON at all");
    }
}
