//! The commands of the repository.
//!
//! - `cargo xtask check`: what a commit must pass: formatting, lints and
//!   every test, over all the cores (`cargo nextest`).
//! - `cargo xtask each BASE`: formatting and lints of each commit after
//!   `BASE`, in a worktree of its own that is built in a place of its own.
//!
//! A step that passes is one line. Of one that fails, only what failed is
//! shown, and cut short: this is read by whoever has to put it right.
#![forbid(unsafe_code)]

mod suite;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: cargo xtask check | cargo xtask each BASE";

/// What went wrong, as it is shown.
type Outcome = Result<(), String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let outcome = match args[..] {
        ["check"] => check(&root),
        ["each", base] => each(&root, base),
        _ => Err(USAGE.into()),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn check(root: &Path) -> Outcome {
    lint(root, clippy(root))?;
    println!("formatting and lints: ok");
    for given in ["kaitai/formats", "kaitai/tests"] {
        if is_empty(&root.join(given)) {
            println!(
                "{given} is not there: its tests pass without looking (git submodule update --init)"
            );
        }
    }
    println!("{}", suite::run(root)?);
    Ok(())
}

/// Whether a directory has nothing in it, as a submodule before it is
/// fetched.
fn is_empty(directory: &Path) -> bool {
    std::fs::read_dir(directory).map_or(true, |mut entries| entries.next().is_none())
}

/// Formatting, then lints: the second takes a build.
fn lint(at: &Path, clippy: Command) -> Outcome {
    let formatted = ["fmt", "--all", "--check", "--", "--files-with-diff"];
    done("not formatted", cargo(at, &formatted))?;
    done("lints", clippy)
}

fn clippy(at: &Path) -> Command {
    let lints = [
        "clippy",
        "--quiet",
        "--all-targets",
        "--message-format=short",
        "--",
        "--deny=warnings",
    ];
    cargo(at, &lints)
}

/// The same, built inside the worktree. Two worktrees never share a build:
/// cargo looks at the dates of the files, and takes what it built of one as
/// the build of the other.
fn clippy_apart(at: &Path) -> Command {
    let mut clippy = clippy(at);
    clippy.env("CARGO_TARGET_DIR", at.join("target"));
    clippy
}

/// Each commit builds and is clean by itself, not only the last.
fn each(root: &Path, base: &str) -> Outcome {
    let range = format!("{base}..HEAD");
    let commits = output(git(root, &["rev-list", "--reverse", &range]))?;
    let place = target(root).join("xtask/each");
    if !place.is_dir() {
        let to = place.to_string_lossy().into_owned();
        let add = ["worktree", "add", "--quiet", "--detach", &to, "HEAD"];
        done("no worktree", git(root, &add))?;
    }
    let mut failed = 0;
    for commit in commits.lines() {
        done("checkout", git(&place, &["checkout", "--quiet", commit]))?;
        let title = output(git(&place, &["log", "-1", "--format=%h %s"]))?;
        match lint(&place, clippy_apart(&place)) {
            Ok(()) => println!("ok      {}", title.trim_end()),
            Err(why) => {
                failed += 1;
                println!("FAILED  {}\n{why}", title.trim_end());
            }
        }
    }
    match failed {
        0 => Ok(()),
        _ => Err(format!("{failed} of {} commits", commits.lines().count())),
    }
}

/// Where cargo builds.
fn target(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from)
}

fn cargo(at: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
    command.current_dir(at).args(args);
    command
}

fn git(at: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.current_dir(at).args(args);
    command
}

/// Runs a command to its end, and shows of it only what failed.
fn done(step: &str, command: Command) -> Outcome {
    output(command)
        .map(drop)
        .map_err(|why| format!("{step}:\n{}", short(&why, 40)))
}

/// What a command writes, or all that it says when it fails.
fn output(mut command: Command) -> Result<String, String> {
    let out = command
        .output()
        .map_err(|error| format!("{command:?}: {error}"))?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match out.status.success() {
        true => Ok(text(&out.stdout)),
        false => Err(text(&out.stdout) + &text(&out.stderr)),
    }
}

/// The first lines of a text, and how many more there were.
fn short(text: &str, most: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let mut kept = lines[..lines.len().min(most)].join("\n");
    if lines.len() > most {
        kept.push_str(&format!("\n... {} lines more", lines.len() - most));
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_and_says_so() {
        assert_eq!(short("a\n\nb\nc\nd\n", 2), "a\nb\n... 2 lines more");
        assert_eq!(short("a\nb\n", 2), "a\nb");
    }

    #[test]
    fn a_worktree_is_built_in_a_place_of_its_own() {
        let at = Path::new("one/worktree");
        let clippy = clippy_apart(at);
        let place = Some(at.join("target").into_os_string());
        let set: Vec<_> = clippy.get_envs().collect();
        assert_eq!(set, [("CARGO_TARGET_DIR".as_ref(), place.as_deref())]);
        assert_eq!(clippy.get_current_dir(), Some(at));
    }

    #[test]
    fn a_directory_that_is_not_there_has_nothing_in_it() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(!is_empty(here) && is_empty(&here.join("nowhere")));
    }

    #[test]
    fn what_a_command_that_fails_says_is_shown() {
        let failing = || git(Path::new("."), &["no-such-command"]);
        let why = done("step", failing()).unwrap_err();
        assert!(why.starts_with("step:\n") && why.contains("no-such-command"));
        assert_eq!(done("step", git(Path::new("."), &["--version"])), Ok(()));
    }
}
