//! Every test of the workspace: `cargo nextest` runs each in a process of its
//! own, over all the cores, and cargo those of the documentation.

use std::path::Path;
use std::time::Instant;

use super::{cargo, output, short};

/// How many failures are shown, and how many lines of each.
const SHOWN: usize = 8;
const LINES: usize = 12;

/// How many of the longest tests are named.
const LONGEST: usize = 3;

const MISSING: &str = "cargo-nextest is needed (cargo install cargo-nextest --locked)";

/// Builds and runs every test. Gives one line, or what failed.
pub fn run(root: &Path) -> Result<String, String> {
    output(cargo(root, &["nextest", "--version"])).map_err(|_| MISSING)?;
    let begun = Instant::now();
    let every = ["nextest", "run", "--cargo-quiet", "--show-progress=none"];
    let said = all_said(cargo(root, &every)).map_err(|said| failures(&said))?;
    let documented = ["test", "--quiet", "--doc"];
    let documented = all_said(cargo(root, &documented)).map_err(|said| short(&said, 40))?;
    let took = std::fs::read_to_string(root.join("target/nextest/default/junit.xml"));
    let longest = longest(&took.unwrap_or_default());
    Ok(format!(
        "{}; {} in the documentation; {} s with the build; the longest: {}",
        summary(&said).unwrap_or("no summary"),
        passed(&documented),
        begun.elapsed().as_secs(),
        longest.join(", ")
    ))
}

/// What a command says on both its outputs, whether it ends well or not.
fn all_said(mut command: std::process::Command) -> Result<String, String> {
    let out = command.output().map_err(|error| error.to_string())?;
    let both = [out.stdout, out.stderr].concat();
    let said = String::from_utf8_lossy(&both).into_owned();
    match out.status.success() {
        true => Ok(said),
        false => Err(said),
    }
}

/// The line that sums up the run, without the time.
fn summary(said: &str) -> Option<&str> {
    let line = said.lines().find(|line| line.contains(" Summary ["))?;
    Some(line.split_once("] ")?.1)
}

/// How many tests passed, by the lines that sum up each test program.
fn passed(said: &str) -> usize {
    let sums = said
        .lines()
        .filter_map(|line| line.strip_prefix("test result: ok. "));
    let number = |line: &str| line.split(' ').next()?.parse::<usize>().ok();
    sums.filter_map(number).sum()
}

/// The names of the tests that took the most time, and how long.
fn longest(junit: &str) -> Vec<String> {
    let attribute = |case: &str, name: &str| {
        let after = case.split_once(&format!(" {name}=\""))?.1;
        Some(after.split_once('"')?.0.to_string())
    };
    let took = |case: &str| {
        let seconds: f64 = attribute(case, "time")?.parse().ok()?;
        Some((seconds, attribute(case, "name")?))
    };
    let mut all: Vec<_> = junit.split("<testcase").skip(1).filter_map(took).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let named = all.iter().take(LONGEST);
    named
        .map(|(took, name)| format!("{name} {took:.0} s"))
        .collect()
}

/// The tests that failed, each with the first lines of why, or what was said
/// when nothing ran.
fn failures(said: &str) -> String {
    let Some(summary) = summary(said) else {
        return short(said, 40);
    };
    // After the summary, each test that failed: a line that names it, then
    // what it wrote, further to the right.
    let after = said.lines().skip_while(|line| !line.contains(" Summary ["));
    let mut each: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in after.skip(1) {
        let names = line.contains(" [ ") && line.contains("s] ");
        match each.last_mut() {
            _ if names => each.push((line.trim_start(), Vec::new())),
            Some((_, lines)) if line.starts_with("    ") => lines.push(line.trim_end()),
            _ => {}
        }
    }
    let mut told: Vec<String> = (each.iter().take(SHOWN))
        .map(|(name, lines)| format!("{name}\n{}", short(&why(lines).join("\n"), LINES)))
        .collect();
    told.push(summary.into());
    told.join("\n")
}

/// What a test wrote, from where it stopped when it says so, and without what
/// the program around it adds.
fn why<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let stopped = lines
        .iter()
        .position(|line| line.trim_start().starts_with("thread '"));
    let added = [
        "running 1 test",
        "failures:",
        "test result: ",
        "note: run with `RUST_BACKTRACE",
    ];
    let own = |line: &&&str| !added.iter().any(|one| line.trim_start().starts_with(one));
    let lines = &lines[stopped.unwrap_or(0)..];
    lines.iter().filter(own).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAILED: &str = "
    Starting 12 tests across 1 binary
────────────
     Summary [   3.015s] 12 tests run: 9 passed, 2 failed, 1 timed out, 0 skipped
     TIMEOUT [   3.012s] xtask::bin/xtask broken::four
  stdout ───

    running 1 test

    (test timed out)

        FAIL [   0.035s] xtask::bin/xtask broken::one
  stdout ───

    running 1 test
    what it wrote
    test broken::one ... FAILED

    failures:

    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out

  stderr ───

    thread 'broken::one' (1863) panicked at crates/xtask/src/main.rs:174:51:
      left: 1
     right: 2
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

error: test run failed
";

    #[test]
    fn only_what_failed_is_shown_and_why() {
        let shown = "TIMEOUT [   3.012s] xtask::bin/xtask broken::four
    (test timed out)
FAIL [   0.035s] xtask::bin/xtask broken::one
    thread 'broken::one' (1863) panicked at crates/xtask/src/main.rs:174:51:
      left: 1
     right: 2
12 tests run: 9 passed, 2 failed, 1 timed out, 0 skipped";
        assert_eq!(failures(FAILED), shown);
        // Nothing ran: what was said is why.
        assert_eq!(failures("error: no such\nthing\n"), "error: no such\nthing");
    }

    #[test]
    fn what_ran_is_counted() {
        let documented = "running 2 tests\ntest result: ok. 2 passed; 0 failed\n";
        assert_eq!(passed(&documented.repeat(3)), 6);
        assert_eq!(passed("test result: FAILED. 2 passed; 1 failed\n"), 0);
    }

    #[test]
    fn the_longest_tests_are_named() {
        let case = |name: &str, time: &str| {
            format!(r#"<testcase name="{name}" classname="c" timestamp="t" time="{time}"/>"#)
        };
        let all = [
            case("a", "0.5"),
            case("b", "12.4"),
            case("c", "3"),
            case("d", "7"),
        ];
        assert_eq!(longest(&all.concat()), ["b 12 s", "d 7 s", "c 3 s"]);
        assert_eq!(longest("nothing"), [""; 0]);
    }
}
