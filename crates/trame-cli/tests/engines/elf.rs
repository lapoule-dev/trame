//! Executables and packages read with the descriptions of the gallery, by
//! every engine: the data is the same whichever read it, and says what
//! `readelf` says of a program, of a shared library and of an object file
//! of this machine, and what the bytes of a package hold.
//!
//! What is not there is passed over: the gallery, a file, `readelf`, and
//! the store of the corpus.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Engine, Parser};
use trame_ksy::yaml::{self, Yaml};

/// The gallery of Kaitai Struct, when its submodule is there.
fn gallery() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/formats");
    if !root.join("common").is_dir() {
        eprintln!(
            "skipped: no gallery of Kaitai Struct (git submodule update --init kaitai/formats)"
        );
        return None;
    }
    Some(root)
}

/// The data that every engine gives of each input, read with a description
/// of the gallery.
fn agreed(description: &str, inputs: &[Vec<u8>]) -> Option<Vec<Yaml>> {
    let formats = gallery()?;
    let description = formats.join(description);
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    let read = |input: &Vec<u8>| {
        let [first, others @ ..] = parsers
            .each_ref()
            .map(|parser| parser.parse(input).unwrap());
        for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
            assert!(*other == first, "{engine:?} differs");
        }
        let (_, data) = first.expect("a file that matches");
        yaml::load(&data).unwrap()
    };
    Some(inputs.iter().map(read).collect())
}

/// What `readelf` prints of a file.
fn readelf(option: &str, file: &Path) -> Option<String> {
    let out = Command::new("readelf")
        .env("LC_ALL", "C")
        .args(["-W", option])
        .arg(file)
        .output();
    match out {
        Ok(out) if out.status.success() => Some(String::from_utf8(out.stdout).unwrap()),
        _ => {
            eprintln!("skipped: no readelf");
            None
        }
    }
}

/// The first of these files that is there, and its bytes.
fn first_of(files: &[&str]) -> Option<(PathBuf, Vec<u8>)> {
    let mut there = files.iter().filter_map(|file| {
        let bytes = std::fs::read(file).ok()?;
        Some((PathBuf::from(file), bytes))
    });
    let found = there.next();
    if found.is_none() {
        eprintln!("skipped: none of {files:?}");
    }
    found
}

/// An object file that the C compiler of this machine comes with.
fn object() -> Option<(PathBuf, Vec<u8>)> {
    let inside = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
    let machines = inside("/usr/lib/gcc".into());
    let versions = machines.flat_map(|machine| inside(machine.path()));
    let mut objects = versions.map(|version| version.path().join("crtbegin.o"));
    let found = objects.find_map(|object| Some((object.clone(), std::fs::read(object).ok()?)));
    if found.is_none() {
        eprintln!("skipped: no object file");
    }
    found
}

fn text<'a>(from: &'a Yaml, key: &str) -> Option<&'a str> {
    from.get(key).and_then(Yaml::text)
}

/// The name of a value of an enum.
fn named<'a>(from: &'a Yaml, key: &str) -> &'a str {
    from.get(key)
        .and_then(|value| text(value, "name"))
        .unwrap_or("")
}

/// The text of this name in the structures that begin at `key`, each
/// holding the one after it.
fn chained<'a>(from: &'a Yaml, key: &str, name: &str) -> Vec<(&'a Yaml, &'a str)> {
    let mut found = Vec::new();
    let mut at = from.get(key);
    while let Some(one) = at {
        found.push((one, text(one, name).expect("a name")));
        at = one.get("next");
    }
    found
}

/// The names that `readelf` gives the symbols of each table, by the name
/// of the table: nothing for the symbol of a section, which has none.
fn symbols(printed: &str) -> HashMap<String, Vec<String>> {
    let mut tables: HashMap<String, Vec<String>> = HashMap::new();
    let mut table = None;
    for line in printed.lines() {
        if let Some(named) = line.strip_prefix("Symbol table '") {
            let name = named.split('\'').next().unwrap();
            table = Some(tables.entry(name.to_string()).or_default());
            continue;
        }
        let mut words = line.split_whitespace();
        let number = words.next().and_then(|word| word.strip_suffix(':'));
        let (Some(Ok(_)), Some(table)) = (number.map(str::parse::<usize>), &mut table) else {
            continue;
        };
        // Its value, its size, its type, its binding, who sees it and where
        // it is, then its name and the version of it.
        let words: Vec<&str> = words.collect();
        let name = words.get(6).filter(|_| words[2] != "SECTION");
        let name = name.map_or("", |name| name.split('@').next().unwrap());
        table.push(name.to_string());
    }
    tables
}

/// What stands between brackets, on each line that has some.
fn bracketed(printed: &str) -> Vec<&str> {
    let one = |line: &str| Some((line.find('[')?, line.rfind(']')?));
    printed
        .lines()
        .filter(|line| line.trim_start().starts_with("0x"))
        .filter_map(|line| one(line).map(|(from, to)| &line[from + 1..to]))
        .collect()
}

/// The word after each `key` in what is printed.
fn after<'a>(printed: &'a str, key: &str) -> Vec<&'a str> {
    let found = printed.split(key).skip(1);
    found
        .map(|found| found.split_whitespace().next().unwrap())
        .collect()
}

#[test]
fn an_executable_says_what_readelf_says() {
    let program = first_of(&["/bin/ls", "/usr/bin/ls"]);
    let library = first_of(&[
        "/lib/x86_64-linux-gnu/libz.so.1",
        "/lib/x86_64-linux-gnu/libm.so.6",
        "/lib/x86_64-linux-gnu/libc.so.6",
        "/lib/aarch64-linux-gnu/libc.so.6",
        "/lib64/libc.so.6",
    ]);
    let files: Vec<_> = [program, library, object()].into_iter().flatten().collect();
    let inputs: Vec<_> = files.iter().map(|(_, bytes)| bytes.clone()).collect();
    let Some(read) = agreed("executable/elf.ksy", &inputs) else {
        return;
    };
    for ((file, _), data) in files.iter().zip(&read) {
        let [Some(sections), Some(all), Some(dynamic), Some(versions)] =
            ["-S", "-s", "-d", "-V"].map(|option| readelf(option, file))
        else {
            return;
        };
        let headers = data.get("header").unwrap().get("section_headers").unwrap();
        let headers = headers.items();
        assert!(headers.len() > 5, "{file:?}");
        // `  [ 1] .text   PROGBITS ...`, and nothing for the name of the
        // first, which is none.
        let told: Vec<&str> = sections
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix('[')?.split_once("] "))
            .filter(|(number, _)| number.trim().parse::<usize>().is_ok())
            .map(|(_, rest)| match rest.starts_with(' ') {
                true => "",
                false => rest.split_whitespace().next().unwrap(),
            })
            .collect();
        let names: Vec<&str> = headers
            .iter()
            .map(|one| text(one, "name").unwrap())
            .collect();
        assert_eq!(names, told, "{file:?}");

        let tables = symbols(&all);
        let (mut symbols, mut strings) = (0, 0);
        for section in headers {
            let body = section.get("body");
            let entries = || body.and_then(|body| body.get("entries")).unwrap().items();
            match named(section, "type") {
                "dynsym" | "symtab" => {
                    let entries = entries().iter();
                    let read: Vec<&str> =
                        entries.map(|one| text(one, "name").unwrap_or("")).collect();
                    assert_eq!(read, tables[text(section, "name").unwrap()], "{file:?}");
                    symbols += read.iter().filter(|name| !name.is_empty()).count();
                }
                "dynamic" => {
                    let read = entries().iter().filter_map(|one| text(one, "value_str"));
                    let read: Vec<&str> = read.collect();
                    assert_eq!(read, bracketed(&dynamic), "{file:?}");
                    strings += read.len();
                }
                "gnu_verneed" => {
                    let printed = versions.split("Version needs").nth(1).unwrap();
                    let files_needed = chained(body.unwrap(), "first_entry", "file_name");
                    let read: Vec<&str> = files_needed.iter().map(|(_, name)| *name).collect();
                    assert_eq!(read, after(printed, "File: "), "{file:?}");
                    let of = |(one, _): &(&'_ Yaml, &str)| {
                        let names = chained(one, "first_aux", "name");
                        names
                            .iter()
                            .map(|(_, name)| name.to_string())
                            .collect::<Vec<_>>()
                    };
                    let read: Vec<String> = files_needed.iter().flat_map(of).collect();
                    assert_eq!(read, after(printed, "Name: "), "{file:?}");
                }
                "gnu_verdef" => {
                    let printed = versions.split("Version definition").nth(1).unwrap();
                    let printed = printed.split("Version needs").next().unwrap();
                    let mut read = Vec::new();
                    let mut at = body.unwrap().get("first_entry");
                    while let Some(one) = at {
                        let names = chained(one, "first_aux", "name");
                        read.extend(names.iter().map(|(_, name)| *name));
                        at = one.get("next");
                    }
                    // `Name: libz.so.1`, then `Parent 1: ZLIB_1.2.0`.
                    let told: Vec<&str> = printed
                        .lines()
                        .filter(|line| line.contains("Name: ") || line.contains("Parent "))
                        .filter_map(|line| line.rsplit(": ").next())
                        .map(str::trim)
                        .collect();
                    assert_eq!(read, told, "{file:?}");
                }
                _ => {}
            }
        }
        assert!(symbols > 3, "{file:?}: {symbols} symbols");
        // An object file has nothing dynamic.
        let linked = !file.ends_with("crtbegin.o");
        assert_eq!(strings > 0, linked, "{file:?}: {strings} strings");
    }
}

/// A number of a package, whose numbers have their first byte first.
fn number(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |all, byte| all << 8 | usize::from(*byte))
}

/// Where a header of a package ends, and the first number that its record
/// of each tag has.
fn header(package: &[u8], at: usize) -> (usize, HashMap<usize, usize>) {
    assert_eq!(package[at..at + 4], [0x8e, 0xad, 0xe8, 1]);
    let word = |at: usize| number(&package[at..at + 4]);
    let (records, size) = (word(at + 8), word(at + 12));
    let store = at + 16 + 16 * records;
    let tags = (0..records).filter_map(|record| {
        let record = at + 16 + 16 * record;
        // A tag, a type, an offset and a count: numbers of 32 bits are of
        // type 4, those of 64 of type 5.
        let bytes = match word(record + 4) {
            4 => 4,
            5 => 8,
            _ => return None,
        };
        let from = store + word(record + 8);
        Some((word(record), number(&package[from..from + bytes])))
    });
    (store + size, tags.collect())
}

/// Where the payload of a package is, read by hand: after a lead of 96
/// bytes, the signature, the zeros that bring what follows it to a multiple
/// of 8, and the header.
fn payload(package: &[u8]) -> (usize, usize) {
    let (end, signature) = header(package, 96);
    let from = end.next_multiple_of(8);
    let (at, header) = header(package, from);
    let len = match (header.get(&5112), signature.get(&270), signature.get(&1000)) {
        (Some(size), ..) => *size,
        (None, Some(size), _) | (None, None, Some(size)) => size - (at - from),
        _ => panic!("no size"),
    };
    (at, len)
}

#[test]
fn the_payload_of_a_package_is_where_its_headers_say() {
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return;
    };
    let packages = [
        "68deae90c33c4164e1b2c34d222c6bf572bfc2ebcdfebb9c57f310f5dd3b6ed4",
        "d2b70ab8487f0cacd99ebd303e46006ca3d763b90ada85b7e765d968e259d3d6",
        "891bf568426d008190282841c2d378278940bff8e80cb0cdff78e70904f8d042",
    ];
    let of = |hash: &str| std::fs::read(store.join("archive/rpm.ksy").join(hash)).unwrap();
    let inputs = packages.map(of);
    let Some(read) = agreed("archive/rpm.ksy", &inputs) else {
        return;
    };
    let mut sizes = Vec::new();
    for (package, data) in inputs.iter().zip(&read) {
        let (at, len) = payload(package);
        // It is all that is left of the file.
        assert_eq!(at + len, package.len());
        let bytes: String = package[at..]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert!(text(data, "payload") == Some(&bytes));
        sizes.push(len);
    }
    assert_eq!(sizes, [1052, 276, 2672]);
}
