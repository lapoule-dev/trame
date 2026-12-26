//! The relations that `formats/relations.tsv` says of formats: each fits its
//! description, and one that does not is an error.

use trame_ksy::check::check_from;
use trame_ksy::relations::table;
use trame_testing::directory::Directory;
use trame_testing::files::gallery;
use trame_testing::tables;

#[test]
fn every_line_fits_the_description_that_it_is_about() {
    let known = table::known().unwrap();
    let Some(gallery) = gallery() else { return };
    let dirs = [&gallery];
    let mut formats: Vec<&str> = known.iter().map(|one| &one.format[..]).collect();
    formats.dedup();
    let mut given = 0;
    for format in formats {
        let file = gallery.join(format!("{format}.ksy"));
        let mut checked = check_from(&file, &dirs).unwrap();
        let mut names = table::formats(&checked.files, &dirs);
        assert_eq!(names[0].as_deref(), Some(format));
        // What it imports has its own.
        names.truncate(1);
        given += table::give(&mut checked.library, &names, &known).unwrap();
    }
    assert_eq!(given, known.len());
}

/// What a table does to the descriptions of a directory, `main` first: how
/// many relations it gives, or why it does not.
fn gives(files: &str, lines: &str) -> String {
    let dir = Directory::of(files);
    let mut checked = check_from(&dir.join("main.ksy"), &[&dir]).unwrap();
    let names = table::formats(&checked.files, &[&dir]);
    let line = |line: &str| {
        let cells: Vec<&str> = line.split(';').map(str::trim).collect();
        cells.join("\t")
    };
    let lines: Vec<String> = lines.split('|').map(line).collect();
    let lines = lines.join("\n");
    let given =
        table::parse(&lines).and_then(|known| table::give(&mut checked.library, &names, &known));
    match given {
        Ok(given) => {
            let has = checked.library.has_relations();
            assert_eq!(has, given > 0, "{lines}");
            given.to_string()
        }
        Err(why) => {
            let why = why.to_string();
            let start = "formats/relations.tsv: ";
            why.strip_prefix(start).expect(start).into()
        }
    }
}

#[test]
fn a_line_that_does_not_fit_is_an_error() {
    let files = "\
== main.ksy
meta: {id: main, imports: [side/one]}
seq: [{id: n, type: u1}, {id: a, type: a}, {id: b, type: one}]
instances: {c: {pos: 0, type: u1}, d: {value: n + 1}}
types: {a: {seq: [{id: n, type: u1}, {id: t, size-eos: true}], types: {b: {seq: [{id: n, type: u1}, {id: t, size: 1}]}}}}
== side/one.ksy
meta: {id: one}
seq: [{id: n, type: u1, -relation: {value: 1}}, {id: m, type: u1}]";
    let alone = files.replace(", -relation: {value: 1}", "");
    tables::table(
        "
        ## Of the first type, of one inside, of an instance, of what is imported.
        main ; ; n ; {len: a} ; => 1
        main ; a ; n ; {len: t} ; | main ; a::b ; n ; {len: t} ; https://example.org => 2
        main ; ; c ; {offset: a} ; | side/one ; ; n ; {len: m} ; => 2
        ## Those of other formats, and what says nothing.
        one ; ; n ; {len: m} ; | # Anything. | | main/a ; ; n ; {len: t} ; => 0
        ## What is not there, or not read.
        main ; b ; n ; {len: t} ; => line 1: relation/table: main: b.n: the description has no such field
        main ; ; n ; {len: a} ; | main ; a ; m ; {len: t} ; => line 2: relation/table: main: a.m: the description has no such field
        main ; ; d ; {len: a} ; => line 1: relation/table: main: d: the description has no such field
        ## What means nothing there, or anywhere.
        main ; ; n ; {len: b.x} ; => line 0: relation/table: main: /seq/0/-relation: `x` is no field here
        main ; ; n ; {size: a} ; => line 1: relation/table: line 1: unknown key/relation: size: not known
        main ; ; n ; {len: a} => line 1: relation/table: 4 cells, and not 5
        ",
        |cells| gives(&alone, cells[0]),
    );
    let twice = gives(files, "side/one ; ; n ; {len: m} ; ");
    let why = "line 1: relation/table: side/one: n: the description says its relation";
    assert_eq!(twice, why);
}
