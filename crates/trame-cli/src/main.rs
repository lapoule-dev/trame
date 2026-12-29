//! `trame`: what files hold, from the description of their format.
//!
//! ```sh
//! trame parse [--engine NAME] [-I DIR]... [--root DIR] [--param NAME=VALUE]...
//!             [--jobs COUNT] [--warnings] DESCRIPTION FILE...
//! trame check [--engine NAME] [-I DIR]... [--root DIR] [--param NAME=VALUE]...
//!             [--jobs COUNT] [--warnings] DESCRIPTION FILE...
//! trame parse|check --format NAME [--engine NAME] [--jobs COUNT] FILE...
//! trame write [the same options] --set PATH=VALUE... --set PATH:=JSON...
//!             --add PATH:=JSON... --remove PATH... DESCRIPTION FILE
//! trame parse --whole [the same options] DESCRIPTION FILE...
//! trame parse --each FIELD [the same options] DESCRIPTION FILE
//! trame write [the same options] --from VALUES [--adjust] DESCRIPTION
//! trame write --format parquet --set PATH=VALUE... --add [N]:=JSON...
//!             --remove [N]... FILE
//! trame write --format parquet --from VALUES FILE
//! trame formats
//! trame corpus COMMAND ARGUMENT...
//! ```
//!
//! `--format` takes the place of the description: it names a format that the
//! command knows, as `image/png`. It is then read by compiled code from the
//! first file on, which is in the command already, unless `--engine` says
//! another engine. `trame formats` prints one line for each that it knows: its
//! name, the licence of its description and where that is, with a tab between
//! them. The command knows those that it was built with
//! ([`trame_cli::formats`]), and none when it was built with none.
//!
//! The files are read side by side, as many at the same time as there are
//! cores, or as `--jobs` says. What is printed, on both outputs, is the same
//! whatever their number, in the order the files are given.
//!
//! An import that starts with `/` is looked for in the directories given
//! with `-I`, in the order they are given, then in the root. `-I` is the
//! option that the user guide of Kaitai Struct names for its compiler
//! (section 7.4); it is given once for each directory. No import leaves
//! these directories and the root.
//!
//! `--param` gives a value to a parameter of the first type, by its name;
//! it is given once for each parameter that the type has, and what comes
//! after the first `=` is the value, as it is. A number is written as in an
//! expression (`-5`, `0x1f`, `1.5`), a boolean `true` or `false`, a value
//! of an enum by its name or by its number, bytes in hexadecimal (`00ff`)
//! and a string as it is. The files are all read with these values. What
//! has no value, or one that does not fit, is told before any file is read.
//!
//! A file given as `-` is the standard input. It is given once.
//!
//! `parse` prints the data of each file as JSON, one line for each file in
//! the order they are given. A file that is not what the description says
//! is the line `null`, with the reason on standard error.
//!
//! `parse --each` prints a line for each element of the last field of a file,
//! as soon as the element is there, and forgets it: for a file that is long,
//! or that is still being written, as `tcpdump -U -w -` does. The field is
//! named, `packets` for a capture, and what is before it is not printed. A
//! format whose elements cannot be read without the whole file is refused,
//! with what needs it. A file that ends within an element, or that has bytes
//! that are none, is told once what is before was printed. Where the elements
//! end by a condition, as the chunks of an image do, the bytes that come
//! after the last one are told once the file ends: they are not read.
//!
//! `check` builds no data. It prints one line for each file: how many of
//! its bytes the description reads, or that it is not what the description
//! says. For a file read in part, the line says the last field read and
//! where it ends. For a file that is not what the description says,
//! standard error says where it stopped, in which field and why, one line
//! for each thing that could not go on at that place.
//!
//! A description may say that nothing explains some bytes (`-opaque`). They
//! are printed as any bytes are, and standard error says how many they are
//! and where the first are, of `parse` as of `check`.
//!
//! A description may say what a field has to be, a checksum among others
//! (`-relation`). `check` works each out, and standard error says those that
//! do not hold: where the field is, what it is and what it should be, or why
//! that cannot be worked out. The file is what the description says all the
//! same. A format of `--format` has those of the table
//! `formats/relations.tsv` too, which its description does not say. One that
//! is given by its path has only those that it states: nothing is said of
//! another checksum, and `write` leaves it as it was.
//!
//! ```text
//! trame: FILE: does not hold: chunks[2].crc is 0x00000000, and should be 0x2144df1c
//! ```
//!
//! `write` prints one file again, with other values: `--set` names a field by
//! its path in the data (`chunks[2].body.width`, and `[-1]` for the last), and
//! gives its value as `--param` does. The sizes, the numbers of elements, the
//! positions and the checksums that depend on it are changed too, as is what is
//! read from the same bytes again, and standard error names each. Where several
//! numbers would do, as for a size that is `len / 2`, the least is taken unless
//! the one that is there does, and standard error says which others would. A
//! value that is given to one of these is refused when it is not the one that
//! follows from the rest. A checksum that was wrong before is told: it is left
//! as it is while the bytes that it is of are the same, and worked out again
//! when they are not. The bytes are printed once they were read again and gave
//! the same fields with these values: nothing is printed otherwise, and
//! standard error says why.
//!
//! With a colon before the `=`, the value is JSON, as `parse` prints it, and a
//! list or a structure may be another one so. `--add` puts an element before
//! the one at a place of a list (`chunks[2]`), or after the last (`chunks[]`),
//! or a field that is not there, by its name; `--remove` takes one out. They
//! may be given in any mix: the places are those of the file that is read,
//! whatever else comes or goes, and several elements that come at one place
//! are in the order given. What says how many there are, how long they are,
//! where the others stand or that a field is there follows, and is told. What
//! is not given of what comes is worked out as with `--from`, and told with
//! it; what no value says of it, which `parse --whole` prints under `_rest`,
//! may be given with it. What cannot come or go alone is refused, with why:
//! what shares its bytes with others, or stands at a position.
//!
//! With `--from`, `write` prints a file that is made from its values: those
//! of a file of JSON or of YAML, or of the standard input for `-`, as `parse`
//! prints them. What is left out and follows from the rest is worked out:
//! sizes, numbers of elements, positions, and the fields that are always the
//! same. One that is there and is not so is an error, which says both values:
//! nothing is printed. With `--adjust` it is worked out again, and standard
//! error names it. What no value says is zero, and standard error says how
//! many bytes that is. The file is made by the engine that `--engine` names,
//! and is the same whichever it is: one that compiled code gives up on is
//! made by the reference engine, and standard error says why.
//!
//! A description may stop before the end of a file: `parse` prints what was
//! read, and standard error says where that is.
//!
//! `parse --whole` adds what the values of a file do not say, to each
//! structure under the name `_rest`: the bytes that are in no field, and
//! those that were compressed, as they were. `write --from` then gives the
//! same file, to the last byte. When values are changed, moved or taken out,
//! the rest of each structure goes with it. What has no room any more, or is
//! of a value that is another, is an error, or left out with `--adjust` and
//! named. So is the length of the file, its `size` there, when the file that
//! the values make is of another: it is the length that was asked for.
//!
//! Of a file of Parquet, the path is a row and the name of a column
//! (`[3].price`, and `[3].tags.list.element[0]` within a list), or that of the
//! value in the data (`row_groups[0].columns[2].values[3]`). With a colon
//! after it, the value is JSON, as `parse` prints it: `[3].price:=null`. What
//! the new file does not have of the one before, as the Bloom filter of a
//! column that changes, is told on standard error.
//!
//! An instance read at a position that cannot be read in a file, and
//! that nothing the file needs asks for, is left out of its data: the
//! file is what the description says all the same. Both commands say so
//! on standard error, one line for each: where the instance would be in
//! the data, its type and its name, and why.
//!
//! ```text
//! trame: FILE: left out: entries/2/body (archive::entry/body): its position is not in its stream
//! ```
//!
//! So is one that nests too deep, takes too many steps or decodes too much
//! for a run. An instance that would read the structure it is in is that
//! structure: the data has the way to it, `{"path":"entries/2"}`.
//!
//! `parse` prints what the description computes too, among the other
//! instances. One that cannot be worked out is not in the data, and
//! standard error says which, where it would be and why:
//!
//! ```text
//! trame: FILE: not computed: entries/2/ratio (archive::entry/ratio): it cannot be worked out: division by zero
//! ```
//!
//! One line for each when a value of the file is why. An instance that
//! trame does not know how to work out is told once, with how many others
//! of the same type are like it. `check` computes nothing.
//!
//! `check` runs a plan that keeps only the fields that say so, and one
//! with no field at all where the engine gives up on the first, which is
//! deeper: the file is checked as deep as it ever was, and the line is
//! then that what was left out is not told, and why.
//!
//! A description that means nothing somewhere gives no parser, and standard
//! error says all that is wrong in it, one line for each, with the way of
//! keys to it:
//!
//! ```text
//! trame: wrong in the description:
//!   /formats/png.ksy: line 12: /seq/0/if: a boolean is wanted, and this is a whole number
//! ```
//!
//! With `--warnings`, what is only unusual in it is told too, before any
//! file is read: a line for each, that says `warning:`. It stops nothing.
//!
//! A description may decode bytes with a function that it names and does
//! not define (`process: nested.custom_fx(7)`), or name types that it does
//! not define (`ks-opaque-types: true`). The command has no way to be given
//! what decodes those bytes or reads those types: it says which are missing,
//! and that the library takes them.
//!
//! They write to standard output and to no file: the shell sends that
//! where it is wanted. What failed, and why, goes to standard error.
//!
//! They end with 0 when every file is what the description says, with 1
//! when one is not or could not be read, and with 2 when nothing was run:
//! arguments that make no command, or a description that gives no parser,
//! for the values given to its parameters or without them.

use std::ffi::OsString;
use std::fmt::Display;
use std::fs;
use std::io::{self, Read, Write};
use std::num::NonZero;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use trame_cli::corpus;
use trame_cli::formats::{Format, Formats};
use trame_cli::parquet::{self, Selection};
use trame_cli::{
    Comes, Edit, Engine, Error, LeftOut, Making, Other, Parser, Rest, Unexplained, Unsaid, Value,
    batch, given,
};

const USAGE: &str = "\
usage: trame parse [--engine NAME] [-I DIR]... [--root DIR]
                   [--param NAME=VALUE]... [--jobs COUNT] [--warnings]
                   DESCRIPTION FILE...
       trame check [--engine NAME] [-I DIR]... [--root DIR]
                   [--param NAME=VALUE]... [--jobs COUNT] [--warnings]
                   DESCRIPTION FILE...
       trame parse|check --format NAME [--engine NAME] [--jobs COUNT]
                   FILE...
       trame parse|check --format parquet [--column NAME]
                   [--column-index N] [--row-group N] [--jobs COUNT]
                   FILE...
       trame parse --each FIELD [the options of parse] DESCRIPTION FILE
       trame write [the options of parse] [--set PATH=VALUE]...
                   [--set PATH:=JSON]... [--add PATH:=JSON]...
                   [--remove PATH]... DESCRIPTION FILE
       trame write [the options of parse] [--adjust] --from VALUES DESCRIPTION
       trame write --format parquet [--set PATH=VALUE]...
                   [--add [N]:=JSON]... [--remove [N]]... FILE
       trame write --format parquet --from VALUES FILE
       trame formats [--licences]
       trame corpus COMMAND ARGUMENT...

parse   prints what each file holds as JSON, one line for each file
check   says whether each file is what the description says, and which of its
        checksums and other relations do not hold
write   prints a file again with other values, or a file made from its values,
        with the sizes, counts, positions and checksums that follow from them
        A FILE is the standard input when it is -
formats lists the formats that need no description: the name, the licence
        and the source of each. With --licences: the text of each licence,
        and what the descriptions say of a copyright
corpus  fetches the files of a corpus, reads them, writes them and times
        that, and reports in Markdown: trame corpus says how

--format NAME   a format of that list, in place of DESCRIPTION
--set PATH=VALUE
                of write: the new value of a field, once for each, as
                chunks[2].body.width=640; written as for --param.
                After a colon it is JSON, as parse prints it, and a list or
                a structure may be another one: chunks[2]:={...}
                Of Parquet, that of a column in a row, as [3].price=12.5,
                or JSON after a colon, as [3].price:=null
--add PATH:=JSON
                of write: an element that comes before the one at this place,
                as chunks[2], or after the last, chunks[]; or a field that is
                not there. What follows from the rest may be left out of it.
                Of Parquet, a row: [3]:={\"price\":12.5,\"name\":null}
--remove PATH   of write: an element of a list that goes, or a field that is
                there at times. Of Parquet, a row: [3]
                The places of --set, --add and --remove are those of the file
                that is read, whatever comes and goes
--from VALUES   of write: the values that the file is made from, in a file of
                JSON or YAML as parse prints them (- for standard input); a
                size, a count, a position or a checksum may be left out, and
                one that is not what follows from the rest is refused.
                Of Parquet, the rows that it has, with the columns of FILE
--adjust        of write --from: work out again what is given and is not what
                follows from the rest, and tell it
--whole         of parse: print what no value says of the file too, under
                _rest, for write --from to give every byte of it back
--each FIELD    of parse: print a line for each element of FIELD, the last
                field of the file, as soon as it is there: for a file that is
                still being written, or that is long
--column NAME   of Parquet, whose every row and column is printed by default:
                only the column of this name, a.b.c for one that is nested,
                or those of the group of this name
--column-index N
                of Parquet: only the column of this number, from 0
--row-group N   of Parquet: only the row group of this number, from 0
--engine NAME   tiered (the default), compiled (the default with --format)
                or reference
--param NAME=VALUE
                the value of a parameter of the first type, once for each:
                a number, true or false, the name of a value of an enum,
                bytes in hexadecimal, or a string as it is
--jobs COUNT    how many files are read at the same time (default: as many
                as there are cores)
--warnings      say what is unusual in DESCRIPTION and is no fault
-I DIR          where imports that start with / are looked for before the
                root, in the order given; an import may be there too
--root DIR      where imports that start with / are read from, and what
                no import may leave (default: where DESCRIPTION is)
";

/// What says how the files are read.
#[derive(Debug, PartialEq)]
enum By {
    Description(PathBuf),
    /// The name of a format.
    Format(String),
    /// What to read of files of Parquet.
    Parquet(Selection),
}

/// What is done to a file that is printed again: the path, and the value.
#[derive(Clone, Debug, PartialEq)]
enum Change {
    Set(String, String),
    Add(String, String),
    Remove(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Parse,
    Check,
    Write,
}

struct Args {
    command: Command,
    /// What changes in the file, in the order given.
    changes: Vec<Change>,
    /// The file of the values that a file is made from.
    from: Option<PathBuf>,
    /// Whether what is given and is not so is worked out again.
    adjust: bool,
    /// Whether what no value says is printed.
    whole: bool,
    /// The field whose elements are printed while the file comes.
    each: Option<String>,
    /// Nothing when none was said.
    engine: Option<Engine>,
    /// How many files are read at the same time.
    jobs: NonZero<usize>,
    warnings: bool,
    /// The directories given with `-I`, in the order given.
    dirs: Vec<PathBuf>,
    root: Option<PathBuf>,
    /// The values given with `--param`, in the order given.
    params: Vec<(String, Value)>,
    by: By,
    files: Vec<PathBuf>,
}

impl Args {
    fn check(&self) -> bool {
        self.command == Command::Check
    }
}

/// The number that is given to an option.
fn number(option: &str, given: Option<OsString>) -> Result<usize, String> {
    let given = given.ok_or(format!("{option}: no number"))?;
    let known = given.to_str().and_then(|text| text.parse().ok());
    known.ok_or(format!(
        "{option}: not a number from 0: {}",
        given.display()
    ))
}

/// The name and the value that are given to an option.
fn named(option: &str, given: Option<OsString>) -> Result<(String, String), String> {
    let given = given.ok_or(format!("{option}: no name"))?;
    let shown = given.display();
    let text = given
        .to_str()
        .ok_or(format!("{option}: not UTF-8: {shown}"))?;
    let (name, value) = text
        .split_once('=')
        .ok_or(format!("{option}: no value: {shown}"))?;
    Ok((name.to_string(), value.to_string()))
}

fn args(mut given: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let command = given.next().ok_or("no command")?;
    let command = match command.to_str() {
        Some("parse") => Command::Parse,
        Some("check") => Command::Check,
        Some("write") => Command::Write,
        Some("formats") => return Err("formats: it takes --licences and nothing else".into()),
        _ => return Err(format!("unknown command: {}", command.display())),
    };
    let (mut engine, mut root, mut paths) = (None, None, Vec::new());
    let (mut dirs, mut params, mut warnings) = (Vec::new(), Vec::new(), false);
    let (mut changes, mut from) = (Vec::new(), None);
    let (mut adjust, mut whole) = (false, false);
    let mut each = None;
    let (mut jobs, mut format, mut selection) = (None, None, Selection::default());
    while let Some(arg) = given.next() {
        match arg.to_str() {
            Some("--engine") => {
                let name = given.next().ok_or("--engine: no name")?;
                let known = name.to_str().and_then(Engine::from_name);
                let unknown = || format!("--engine: unknown engine: {}", name.display());
                engine = Some(known.ok_or_else(unknown)?);
            }
            Some("--format") => {
                let name = given.next().ok_or("--format: no name")?;
                format = Some(name.to_string_lossy().into_owned());
            }
            Some("--column") => {
                let name = given.next().ok_or("--column: no name")?;
                selection.column = Some(name.to_string_lossy().into_owned());
            }
            Some("--column-index") => {
                selection.index = Some(number("--column-index", given.next())?);
            }
            Some("--row-group") => {
                selection.row_group = Some(number("--row-group", given.next())?);
            }
            Some("--root") => root = Some(given.next().ok_or("--root: no directory")?.into()),
            Some("-I") => dirs.push(given.next().ok_or("-I: no directory")?.into()),
            Some("--warnings") => warnings = true,
            Some("--jobs") => {
                let count = given.next().ok_or("--jobs: no count")?;
                let known = count.to_str().and_then(|count| count.parse().ok());
                let wrong = || format!("--jobs: not a count above zero: {}", count.display());
                jobs = Some(known.ok_or_else(wrong)?);
            }
            Some("--param") => {
                let (name, value) = named("--param", given.next())?;
                params.push((name, Value::from(&value[..])));
            }
            Some("--from") => from = Some(given.next().ok_or("--from: no file")?.into()),
            Some("--adjust") => adjust = true,
            Some("--whole") => whole = true,
            Some("--each") => {
                let field = given.next().ok_or("--each: no field")?;
                each = Some(field.to_str().ok_or("--each: not a field")?.to_owned());
            }
            Some("--set") => {
                let (path, to) = named("--set", given.next())?;
                changes.push(Change::Set(path, to));
            }
            Some("--add") => {
                let (path, to) = named("--add", given.next())?;
                let path = path.strip_suffix(':');
                let path = path.ok_or("--add: it takes JSON, as PATH:=JSON")?;
                changes.push(Change::Add(path.into(), to));
            }
            Some("--remove") => {
                let path = given.next().ok_or("--remove: no path")?;
                let path = path.to_str().ok_or("--remove: not a path")?;
                changes.push(Change::Remove(path.into()));
            }
            // A file whose name starts with a dash is given as `./-name`.
            Some(option) if option.starts_with('-') && option != STDIN => {
                return Err(format!("unknown option: {option}"));
            }
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let mut paths = paths.into_iter();
    let by = match format {
        Some(name) => {
            if !dirs.is_empty() || root.is_some() || !params.is_empty() || warnings {
                let why = "-I, --root, --param and --warnings are for a description";
                return Err(format!("--format: {why}"));
            }
            match &name[..] {
                parquet::NAME if engine.is_some() => {
                    return Err("--format parquet: it takes no --engine".into());
                }
                parquet::NAME => By::Parquet(std::mem::take(&mut selection)),
                _ => By::Format(name),
            }
        }
        None => By::Description(paths.next().ok_or("no description")?),
    };
    if selection != Selection::default() {
        let options = "--column, --column-index and --row-group";
        return Err(format!("{options} are for --format parquet"));
    }
    let files: Vec<PathBuf> = paths.collect();
    if from.is_some() {
        if command != Command::Write {
            return Err("--from is for write".into());
        }
        if !changes.is_empty() {
            return Err("--from: it takes no --set, --add nor --remove".into());
        }
        match (&by, files.len()) {
            (By::Parquet(_), 1) => {}
            (By::Parquet(_), _) => {
                return Err("--from: a file of Parquet gives its columns".into());
            }
            (_, 0) => {}
            _ => return Err("--from: it takes no file".into()),
        }
    } else if files.is_empty() {
        return Err("no file".into());
    }
    let given = files.iter().filter(|file| is_stdin(file)).count();
    if given > 1 {
        return Err("-: the standard input is one file".into());
    }
    if given > 0 && matches!(by, By::Parquet(_)) {
        return Err("--format parquet: - is not taken, a file is read by parts".into());
    }
    if adjust && (from.is_none() || matches!(by, By::Parquet(_))) {
        return Err("--adjust is for write --from, and not for --format parquet".into());
    }
    if whole && (command != Command::Parse || matches!(by, By::Parquet(_))) {
        return Err("--whole is for parse, and not for --format parquet".into());
    }
    if each.is_some() {
        if command != Command::Parse || matches!(by, By::Parquet(_)) || whole {
            return Err("--each is for parse, without --whole nor --format parquet".into());
        }
        if files.len() > 1 {
            return Err("--each: one file at a time".into());
        }
    }
    match (command, changes.is_empty()) {
        (Command::Write, true) if from.is_none() => {
            return Err("write: nothing to change, --set, --add or --remove says what".into());
        }
        (Command::Write, false) if files.len() > 1 => {
            return Err("write: one file at a time".into());
        }
        (Command::Write, _) if matches!(&by, By::Parquet(of) if *of != Selection::default()) => {
            let options = "--column, --column-index and --row-group";
            return Err(format!("write: {options} are for parse and check"));
        }
        (Command::Parse | Command::Check, false) => {
            return Err("--set, --add and --remove are for write".into());
        }
        _ => {}
    }
    Ok(Args {
        command,
        changes,
        from,
        adjust,
        whole,
        each,
        engine,
        jobs: jobs.unwrap_or_else(batch::cores),
        warnings,
        dirs,
        root,
        params,
        by,
        files,
    })
}

const NOT: &str = "not what the description says";

/// What the standard input is given as.
const STDIN: &str = "-";

fn is_stdin(file: &Path) -> bool {
    file == Path::new(STDIN)
}

/// The bytes of a file, or of the standard input.
fn read(file: &Path) -> io::Result<Vec<u8>> {
    if !is_stdin(file) {
        return fs::read(file);
    }
    let mut bytes = Vec::new();
    io::stdin().lock().read_to_end(&mut bytes).map(|_| bytes)
}

/// Said after the functions that are missing.
const TAKES_NONE: &str = "this command takes no function: the library `trame-cli` takes them, \
                          written in Rust";

/// The line of a file and what is said of the instances that are not in
/// it, or why it has none: one reason or more.
type Line = Result<(String, Vec<String>), Vec<String>>;

/// The line of a file of Parquet, of which only what is selected is read.
fn selected(selection: &Selection, check: bool, file: &Path) -> Line {
    let read = || {
        let open = fs::File::open(file).map_err(|error| error.to_string())?;
        parquet::extract(&open, selection).map_err(|error| error.to_string())
    };
    let groups = read().map_err(|why| vec![why])?;
    let line = match check {
        true => format!("{}: ok, {} row groups", file.display(), groups.len()),
        false => parquet::to_json(&groups),
    };
    Ok((line, Vec::new()))
}

fn line(args: &Args, parser: &Parser, file: &Path) -> Line {
    let one = |why: String| vec![why];
    let left = |left_out: Vec<LeftOut>| {
        let told = left_out.iter().map(|left| format!("left out: {left}"));
        told.collect::<Vec<_>>()
    };
    let input = read(file).map_err(|error| one(error.to_string()))?;
    if !args.check() {
        let data = parser
            .data(&input)
            .map_err(|error| one(error.to_string()))?;
        let data = data.ok_or_else(|| one(NOT.into()))?;
        let mut told = left(data.left_out);
        let uncomputed = data.uncomputed.iter();
        told.extend(uncomputed.map(|one| format!("not computed: {one}")));
        told.extend(unexplained(&data.unexplained));
        let mut json = data.json;
        if args.whole {
            let rest = whole(parser, &input)
                .map_err(|why| one(format!("what no value says is not told: {why}")))?;
            json = given::whole(&json, &rest).ok_or_else(|| {
                let why = format!(
                    "--whole: its values have no name to be told beside, or have {}",
                    given::REST
                );
                one(why)
            })?;
        } else if data.furthest < input.len() {
            told.push(format!(
                "nothing is read past byte {}, of {}: --whole prints the rest",
                data.furthest,
                input.len()
            ));
        }
        return Ok((json, told));
    }
    let checked = parser
        .check_told(&input)
        .map_err(|error| one(error.to_string()))?;
    let Some(checked) = checked else {
        return Err(not(parser, &input));
    };
    let read = checked.end;
    let mut line = format!("{}: ok, {read} of {} bytes", file.display(), input.len());
    if read < input.len() {
        line.push_str(&last(parser, &input));
    }
    // Checked by the plan that keeps no field, which goes deeper.
    let not_told = |error| one(format!("what was left out is not told: {error}"));
    let mut told = checked.left_out.map_or_else(not_told, left);
    if parser.lowered().leaves_unexplained() {
        told.extend(match parser.fields(&input) {
            Ok(Some(parsed)) => unexplained(&parser.unexplained(&parsed)),
            Ok(None) => Some(format!("what nothing explains is not told: {NOT}")),
            // Recording every field can be too much where checking is not.
            Err(error) => Some(format!("what nothing explains is not told: {error}")),
        });
    }
    told.extend(unheld(parser, &input));
    Ok((line, told))
}

/// What is said, on one line, of the bytes of a file that its description
/// says nothing explains.
fn unexplained(all: &[Unexplained]) -> Option<String> {
    let bytes: u64 = all.iter().map(|one| one.bytes).sum();
    Some(match all {
        [] => return None,
        [one] => format!("nothing explains {one}"),
        [first, ..] => {
            let count = all.len();
            format!("nothing explains {bytes} bytes, in {count} fields, the first {first}")
        }
    })
}

/// What is said of the relations of the description that do not hold in a
/// file, or why they are not looked at.
fn unheld(parser: &Parser, input: &[u8]) -> Vec<String> {
    let not = |why: String| vec![format!("the relations are not looked at: {why}")];
    match parser.states_relations() {
        Ok(true) => {}
        Ok(false) => return Vec::new(),
        Err(damaged) => return not(damaged.to_string()),
    }
    let parsed = match parser.fields(input) {
        Ok(Some(parsed)) => parsed,
        Ok(None) => return not(NOT.into()),
        // Recording every field can be too much where checking is not.
        Err(error) => return not(error.to_string()),
    };
    match parser.unheld(input, &parsed) {
        Ok(all) => (all.iter().map(|one| format!("does not hold: {one}"))).collect(),
        Err(damaged) => not(damaged.to_string()),
    }
}

/// How many bytes are read at once, and how many are read ahead: what is
/// there is read together when it comes faster than it is printed.
const PIECE: usize = 1 << 16;
const AHEAD: usize = 16;

/// Prints the elements of a file while it comes.
fn elements(field: &str, parser: &Parser, file: &Path) -> ExitCode {
    let fail = |why: &dyn std::fmt::Display| {
        eprintln!("trame: {}: {why}", file.display());
        ExitCode::FAILURE
    };
    let mut each = match parser.each(Some(field)) {
        Ok(each) => each,
        Err(why) => return fail(&format!("--each {field}: {why}")),
    };
    let mut from: Box<dyn Read + Send> = match is_stdin(file) {
        true => Box::new(io::stdin()),
        false => match fs::File::open(file) {
            Ok(open) => Box::new(open),
            Err(why) => return fail(&why),
        },
    };
    let (to, pieces) = std::sync::mpsc::sync_channel(AHEAD);
    // It is not waited for: it may be reading what never comes.
    std::thread::spawn(move || {
        loop {
            let mut piece = vec![0; PIECE];
            let read = match from.read(&mut piece) {
                Err(why) if why.kind() == io::ErrorKind::Interrupted => continue,
                read => read,
            };
            let is_last = !matches!(read, Ok(1..));
            let piece = read.map(|long| {
                piece.truncate(long);
                piece
            });
            if to.send(piece).is_err() || is_last {
                return;
            }
        }
    });
    let mut out = io::BufWriter::new(io::stdout().lock());
    while let Ok(piece) = pieces.recv() {
        let mut bytes = Vec::new();
        let mut failed = None;
        for piece in std::iter::once(piece).chain(pieces.try_iter().take(AHEAD)) {
            match piece {
                Ok(piece) => bytes.extend(piece),
                Err(why) => failed = Some(why),
            }
        }
        let read = each.more(&bytes);
        let mut lines = read.elements.iter();
        let written = lines.try_for_each(|element| writeln!(out, "{}", element.json));
        // Nobody reads any more: there is nothing more to do.
        if written.and_then(|()| out.flush()).is_err() {
            return ExitCode::FAILURE;
        }
        for line in &read.told {
            eprintln!("trame: {}: {line}", file.display());
        }
        if let Some(why) = read.stopped {
            return fail(&why);
        }
        if let Some(why) = failed {
            return fail(&why);
        }
    }
    let after = each.after();
    if !after.is_empty() {
        let (count, at) = (after.len(), after.start);
        let file = file.display();
        eprintln!(
            "trame: {file}: {count} bytes after the last element, at byte {at}, are not read"
        );
    }
    match each.end() {
        Ok(_) => ExitCode::SUCCESS,
        Err(why) => fail(&why),
    }
}

/// What no value says of a file.
fn whole(parser: &Parser, input: &[u8]) -> Result<Rest, String> {
    let parsed = parser.fields(input).map_err(|error| error.to_string())?;
    let parsed = parsed.ok_or(NOT)?;
    parser
        .rest(input, &parsed)
        .map_err(|error| error.to_string())
}

/// That a file is not what the description says, then where and why.
fn not(parser: &Parser, input: &[u8]) -> Vec<String> {
    let mut lines = vec![NOT.to_string()];
    match parser.explain(input) {
        Ok(why) => lines.extend(why.iter().flat_map(|why| why.lines())),
        Err(error) => lines.push(format!("where is not told: {error}")),
    }
    lines
}

/// What a line says of a file read in part: the last field read.
fn last(parser: &Parser, input: &[u8]) -> String {
    match parser.fields(input) {
        Ok(parsed) => match parsed.and_then(|parsed| parser.last_read(&parsed)) {
            Some((field, end)) => {
                format!(", the last field read is {field}, which ends at byte {end}")
            }
            None => ", no field is read".into(),
        },
        // Recording fields can be too much where checking is not.
        Err(error) => format!(", the last field read is not told: {error}"),
    }
}

/// The parser of a description.
fn described(args: &Args, description: &Path) -> Result<Parser, Error> {
    let beside = || match description.parent() {
        Some(parent) if parent != Path::new("") => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    // The directories of the option, then the root.
    let mut dirs = args.dirs.clone();
    dirs.push(args.root.clone().unwrap_or_else(beside));
    let engine = args.engine.unwrap_or(Engine::Tiered);
    Parser::load_with_params(description, &dirs, &args.params, engine)
}

/// Prints the formats that need no description, or the licences they are
/// under.
fn formats(licences: bool) -> ExitCode {
    let carried = Formats::carried().and_then(|formats| match licences {
        true => Ok((formats.list(), formats.licences()?.to_string())),
        false => Ok((formats.list(), listed(formats.list()))),
    });
    let (formats, text) = match carried {
        Ok(carried) => carried,
        Err(error) => {
            eprintln!("trame: {error}");
            return ExitCode::from(2);
        }
    };
    // It fails where nobody reads any more.
    if io::stdout().lock().write_all(text.as_bytes()).is_err() {
        return ExitCode::FAILURE;
    }
    if formats.is_empty() {
        eprintln!("trame: this program was built with no other format");
    }
    ExitCode::SUCCESS
}

/// One line for each format, in the order of their names: those of the pack,
/// and Parquet.
fn listed(formats: &[Format]) -> String {
    let line = |name: &str, licence: &str, source: &str| format!("{name}\t{licence}\t{source}\n");
    let of_pack = formats
        .iter()
        .map(|one| line(&one.name, &one.licence, &one.source));
    let (licence, source) = (env!("CARGO_PKG_LICENSE"), env!("CARGO_PKG_REPOSITORY"));
    let mut lines: Vec<String> = of_pack.collect();
    lines.push(line(parquet::NAME, licence, source));
    lines.sort();
    lines.concat()
}

fn main() -> ExitCode {
    let given: Vec<OsString> = std::env::args_os().skip(1).collect();
    if given.first().is_some_and(|name| name == "corpus") {
        return corpus::command(&given[1..]);
    }
    if given == ["formats"] || given == ["formats", "--licences"] {
        return formats(given.len() == 2);
    }
    let args = match args(given.into_iter()) {
        Ok(args) => args,
        Err(message) => {
            eprint!("trame: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let parser = match &args.by {
        By::Description(description) => described(&args, description),
        By::Format(name) => Parser::known_with(name, args.engine.unwrap_or(Engine::Compiled)),
        By::Parquet(_) if args.command == Command::Write => {
            return written(&args, |input| match &args.from {
                Some(from) => with_rows(input, from),
                None => rewritten(input, &args.changes),
            });
        }
        By::Parquet(selection) => {
            return print(&args, |file| selected(selection, args.check(), file));
        }
    };
    let parser = match parser {
        Ok(parser) => parser,
        Err(error) => {
            eprintln!("trame: {error}");
            match error {
                Error::Params { .. } => eprintln!("each is given with --param NAME=VALUE"),
                Error::NotGiven(_) => eprintln!("trame: {TAKES_NONE}"),
                _ => {}
            }
            return ExitCode::from(2);
        }
    };
    told_first(&args, &parser);
    match (args.command, &args.each, &args.from) {
        (Command::Write, _, Some(from)) => made(from, args.adjust, &parser),
        (Command::Write, ..) => written(&args, |input| followed(&parser, input, &args.changes)),
        (_, Some(field), _) => elements(field, &parser, &args.files[0]),
        _ => print(&args, |file| line(&args, &parser, file)),
    }
}

/// What is said of a description before any file is read.
fn told_first(args: &Args, parser: &Parser) {
    if args.warnings {
        for warning in parser.warnings() {
            eprintln!("trame: {warning}");
        }
    }
    if args.command == Command::Parse && !parser.unread().is_empty() {
        let unread = parser.unread().join(", ");
        eprintln!("trame: instances read at a position are not printed: {unread}");
    }
    let size = |file: &PathBuf| fs::metadata(file).map_or(0, |file| file.len());
    parser.expect(args.files.iter().map(size).sum());
}

/// A file with other values, and what is said of it on standard error.
type Written = Result<(Vec<u8>, Vec<String>), String>;

/// A file with other values, and what is told of it: what does not hold in
/// it, or did not before, and the fields that changed too.
fn followed(parser: &Parser, input: &[u8], changes: &[Change]) -> Written {
    let json = |path: &str, text: &str| given::comes(text).map_err(|why| format!("{path}: {why}"));
    let comes = changes.iter().map(|one| match one {
        Change::Set(path, to) => path.strip_suffix(':').map(|path| json(path, to)),
        Change::Add(path, to) => Some(json(path, to)),
        Change::Remove(_) => None,
    });
    let comes: Vec<Option<Comes>> = comes
        .map(Option::transpose)
        .collect::<Result<_, String>>()?;
    let edits = changes.iter().zip(&comes).map(|one| match one {
        (Change::Add(path, _), Some(comes)) => Edit::Add(path, comes),
        (Change::Set(path, _), Some(comes)) => Edit::Put(&path[..path.len() - 1], comes),
        (Change::Set(path, to) | Change::Add(path, to), None) => Edit::Set(path, to),
        (Change::Remove(path), _) => Edit::Remove(path),
    });
    let written = parser.edit(input, &edits.collect::<Vec<_>>());
    let written = written.map_err(|error| error.to_string())?;
    let mut told = Vec::new();
    let mut tell = |what: &str, one: &dyn Display| told.push(format!("{what}: {one}"));
    for one in &written.unheld {
        tell("does not hold, as before", one);
    }
    for one in &written.not_so {
        tell("does not hold", one);
    }
    for one in &written.repaired {
        tell("did not hold before", one);
    }
    for field in &written.followed {
        tell("changed too", &parser.path_of(&written.fields, *field));
    }
    for one in &written.chosen {
        tell("chosen", one);
    }
    for one in &written.recoded {
        tell("not encoded as it was", one);
    }
    told.extend(written.unsaid.iter().map(zeros));
    Ok((written.bytes, told))
}

/// What is told of bytes that no value says, and that were not given.
fn zeros(Unsaid { count, path, at }: &Unsaid) -> String {
    let are = match count {
        1 => "1 byte is",
        count => &format!("{count} bytes are"),
    };
    let of = match path.is_empty() {
        true => String::new(),
        false => format!(" of {path}"),
    };
    format!("{are} said by no value, and zero: from byte {at}{of} on")
}

/// The same for a file of Parquet, and what it lost.
fn rewritten(input: &[u8], changes: &[Change]) -> Written {
    let made = || {
        let mut edits = parquet::Edits::new(input)?;
        for change in changes {
            match change {
                Change::Set(path, to) => edits.set(path, to)?,
                Change::Add(path, row) => edits.add_at(path, row)?,
                Change::Remove(path) => edits.remove_at(path)?,
            }
        }
        edits.write()
    };
    let made = made().map_err(|error| error.to_string())?;
    Ok((made.bytes, made.told))
}

/// A file of Parquet with the rows of a text, and the columns of another.
fn with_rows(input: &[u8], from: &Path) -> Written {
    let said = |why: String| format!("{}: {why}", from.display());
    let text = read(from).map_err(|error| said(error.to_string()))?;
    let text = String::from_utf8(text).map_err(|_| said("it is not text in UTF-8".into()))?;
    let made = parquet::from_lines(input, &text).map_err(|error| said(error.to_string()))?;
    Ok((made.bytes, made.told))
}

/// Prints the one file again, with the values that are given.
fn written(args: &Args, write: impl Fn(&[u8]) -> Written) -> ExitCode {
    let file = &args.files[0];
    let read = read(file).map_err(|error| error.to_string());
    let (bytes, told) = match read.and_then(|input| write(&input)) {
        Ok(written) => written,
        Err(why) => {
            eprintln!("trame: {}: {why}", file.display());
            return ExitCode::FAILURE;
        }
    };
    for line in told {
        eprintln!("trame: {}: {line}", file.display());
    }
    // It fails where nobody reads any more.
    match io::stdout().lock().write_all(&bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Prints a file that is made from its values.
fn made(from: &Path, adjust: bool, parser: &Parser) -> ExitCode {
    let read = read(from).map_err(|error| error.to_string());
    let made = read.and_then(|text| {
        let text = String::from_utf8(text).map_err(|_| "it is not text in UTF-8")?;
        let given = given::values(&text)?;
        let rest = given.rest.as_ref();
        let made = parser.make_with(&given.values, &Making { rest, adjust });
        made.map_err(|error| error.to_string())
    });
    let made = match made {
        Ok(made) => made,
        Err(why) => {
            eprintln!("trame: {}: {why}", from.display());
            return ExitCode::FAILURE;
        }
    };
    for Other { path, given, is } in made.others {
        eprintln!(
            "trame: {}: worked out again: {path}: {given} is given, and it is {is}",
            from.display()
        );
    }
    for one in &made.dropped {
        eprintln!(
            "trame: {}: left out: {}",
            from.display(),
            one.told(given::REST)
        );
    }
    let unheld = made.unheld.iter().map(ToString::to_string);
    let not_so = made.not_so.iter().map(ToString::to_string);
    for one in unheld.chain(not_so) {
        eprintln!("trame: {}: does not hold: {one}", from.display());
    }
    for one in made.chosen {
        eprintln!("trame: {}: chosen: {one}", from.display());
    }
    if let Some(unsaid) = &made.unsaid {
        eprintln!("trame: {}: {}", from.display(), zeros(unsaid));
    }
    // The file is right, and compiled code is not: that is worth telling.
    for why in parser.wrote().gave_up.keys() {
        eprintln!(
            "trame: {}: made by the reference engine, as compiled code gave up: {why}",
            from.display()
        );
    }
    match io::stdout().lock().write_all(&made.bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Prints the line of each file, in the order they are given.
fn print(args: &Args, line: impl Fn(&Path) -> Line + Sync) -> ExitCode {
    let mut out = io::stdout().lock();
    let (mut all, mut heard) = (true, true);
    let read = |at: usize| line(&args.files[at]);
    batch::in_order(args.files.len(), args.jobs, read, |at, read| {
        let file = &args.files[at];
        let printed = match read {
            Ok((line, left_out)) => {
                // The file is what the description says all the same.
                for left in left_out {
                    eprintln!("trame: {}: {left}", file.display());
                }
                writeln!(out, "{line}")
            }
            Err(reasons) => {
                all = false;
                for why in reasons {
                    eprintln!("trame: {}: {why}", file.display());
                }
                match args.check() {
                    true => writeln!(out, "{}: no", file.display()),
                    false => writeln!(out, "null"),
                }
            }
        };
        // Nobody reads any more: nothing is left to say.
        heard = printed.is_ok();
        match heard {
            true => ControlFlow::Continue(()),
            false => ControlFlow::Break(()),
        }
    });
    match all && heard {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
