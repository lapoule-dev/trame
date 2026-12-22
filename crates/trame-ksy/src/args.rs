//! What a command of this crate is given: the directory whose descriptions
//! it reads, where that came from, and the directories where imports that
//! start with `/` are looked for.
//!
//! ```sh
//! ksy-store [-I <directory>]... <directory> [where it came from]
//! ```
//!
//! `-I` is the option that the user guide of Kaitai Struct names for its
//! compiler (section 7.4, on importing types). The guide does not say how
//! several directories are given with it: here it is given once for each,
//! before, between or after the other arguments, and takes one directory,
//! whatever characters its name holds.
//!
//! The directories given with `-I` are looked in first, in the order they
//! are given, as the guide says of them: then the directory whose
//! descriptions are read. Without the option that directory is the only
//! one, and a command prints what it printed before the option was. A
//! directory that cannot be listed is an error of every command, given
//! with `-I` or not, for those too that read each description alone.
//!
//! The guide also names an environment variable, `KSPATH`. It is not read:
//! what a command prints depends on its arguments only.

use std::fs;
use std::path::PathBuf;

/// The arguments of a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    /// The directory whose descriptions are read.
    pub root: PathBuf,
    /// Where it came from, when that is said.
    pub origin: Option<String>,
    /// Where an import that starts with `/` is looked for, in this order:
    /// the directories given with `-I`, then `root`. No import may leave
    /// them.
    pub dirs: Vec<PathBuf>,
}

impl Given {
    /// Reads the arguments of a command, without its name. Nothing when no
    /// directory is given, or when `-I` is the last of them.
    pub fn read(args: impl IntoIterator<Item = String>) -> Option<Given> {
        let mut args = args.into_iter();
        let (mut dirs, mut others) = (Vec::new(), Vec::new());
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-I" => dirs.push(PathBuf::from(args.next()?)),
                _ => others.push(arg),
            }
        }
        let mut others = others.into_iter();
        let root = PathBuf::from(others.next()?);
        dirs.push(root.clone());
        Some(Given {
            root,
            origin: others.next(),
            dirs,
        })
    }

    /// The first of the directories that cannot be listed, as a command
    /// says it: its path, then why.
    pub fn not_listed(&self) -> Option<String> {
        self.dirs.iter().find_map(|dir| {
            let error = fs::read_dir(dir).err()?;
            Some(format!("{}: {error}", dir.display()))
        })
    }
}

/// What a command says when its arguments are not those it takes.
pub fn usage(command: &str) -> String {
    format!("usage: {command} [-I <directory>]... <directory> [where it came from]")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Option<Given> {
        Given::read(args.iter().map(|arg| arg.to_string()))
    }

    fn paths(dirs: &[&str]) -> Vec<PathBuf> {
        dirs.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn a_directory_alone_is_the_only_one_imports_are_looked_for_in() {
        let given = read(&["formats"]).unwrap();
        assert_eq!(given.root, PathBuf::from("formats"));
        assert_eq!(given.origin, None);
        assert_eq!(given.dirs, paths(&["formats"]));
        let given = read(&["formats", "somewhere"]).unwrap();
        assert_eq!(given.origin.as_deref(), Some("somewhere"));
        assert_eq!(given.dirs, paths(&["formats"]));
        // What follows is not looked at, as before the option was.
        assert_eq!(read(&["formats", "somewhere", "more"]), Some(given));
    }

    #[test]
    fn the_directories_of_the_option_come_first_in_the_order_given() {
        let expected = Given {
            root: "formats".into(),
            origin: Some("somewhere".into()),
            dirs: paths(&["one", "two", "formats"]),
        };
        for args in [
            ["-I", "one", "-I", "two", "formats", "somewhere"],
            ["formats", "-I", "one", "somewhere", "-I", "two"],
            ["-I", "one", "formats", "-I", "two", "somewhere"],
            ["formats", "somewhere", "-I", "one", "-I", "two"],
        ] {
            assert_eq!(read(&args), Some(expected.clone()), "{args:?}");
        }
        let other = read(&["-I", "two", "formats", "-I", "one"]).unwrap();
        assert_eq!(other.dirs, paths(&["two", "one", "formats"]));
        // What follows the option is a directory, whatever it looks like.
        let odd = read(&["-I", "-I", "formats", "-I", "a:b"]).unwrap();
        assert_eq!(odd.dirs, paths(&["-I", "a:b", "formats"]));
        // Another spelling is an argument like another.
        let attached = read(&["-Ione", "formats"]).unwrap();
        assert_eq!(attached.root, PathBuf::from("-Ione"));
        assert_eq!(attached.origin.as_deref(), Some("formats"));
    }

    #[test]
    fn no_directory_is_no_arguments() {
        assert_eq!(read(&[]), None);
        assert_eq!(read(&["-I", "one"]), None);
        assert_eq!(read(&["formats", "-I"]), None);
        assert_eq!(read(&["-I"]), None);
    }

    #[test]
    fn the_first_directory_that_cannot_be_listed_is_said_with_why() {
        let dir = std::env::temp_dir().join(format!("trame-args-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("formats")).unwrap();
        fs::write(dir.join("file"), "").unwrap();
        let at = |name: &str| dir.join(name).to_str().unwrap().to_string();
        let said = |args: &[String]| Given::read(args.to_vec()).unwrap().not_listed();
        let option = || "-I".to_string();
        assert_eq!(said(&[at("formats")]), None);
        assert_eq!(said(&[option(), at("formats"), at("formats")]), None);
        for not_listed in ["absent", "file"] {
            let start = format!("{}: ", at(not_listed));
            for args in [
                vec![at(not_listed)],
                vec![option(), at(not_listed), at("formats")],
                vec![
                    at("formats"),
                    option(),
                    at("formats"),
                    option(),
                    at(not_listed),
                ],
                // The first of two, in the order they are looked in.
                vec![option(), at(not_listed), at("nowhere")],
                vec![
                    option(),
                    at(not_listed),
                    option(),
                    at("nowhere"),
                    at("formats"),
                ],
            ] {
                let said = said(&args).unwrap_or_else(|| panic!("{args:?}"));
                assert!(said.starts_with(&start), "{args:?}: {said}");
                assert!(said.len() > start.len(), "{said}");
            }
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_usage_names_the_command_and_the_option() {
        assert_eq!(
            usage("ksy-store"),
            "usage: ksy-store [-I <directory>]... <directory> [where it came from]"
        );
    }
}
