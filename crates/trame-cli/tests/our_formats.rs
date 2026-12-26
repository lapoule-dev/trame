//! The relations that the descriptions of `formats/` state, over files that
//! other programs made: GNU tar 1.35, and py7zr 1.1.5.

use std::path::Path;

use trame_cli::{Engine, Parser};
use trame_testing::tables::bytes;

/// The entry of an archive that holds a file of five bytes, of this name.
fn tar(name: &str, checksum: &str) -> Vec<u8> {
    let mut entry = vec![0; 1024];
    let fields = [
        (0, name),
        (100, "0000644"),
        (108, "0000000"),
        (116, "0000000"),
        (124, "00000000005"),
        (136, "00000000000"),
        (148, checksum),
        (156, "0"),
        (257, "ustar"),
        (263, "00"),
        (512, "hello"),
    ];
    for (at, field) in fields {
        entry[at..at + field.len()].copy_from_slice(field.as_bytes());
    }
    entry
}

/// The relations of a file of the format hold, and a value that changes gives
/// the file that the other program makes with it.
fn follows(format: &str, file: &[u8], (path, to): (&str, &str), after: &[u8]) {
    let formats = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formats");
    let description = formats.join(format!("{format}.ksy"));
    let parser = Parser::load(&description, &formats, Engine::Compiled).unwrap();
    for file in [file, after] {
        let found = parser.fields(file).unwrap().unwrap();
        let relations = parser.relations(file, &found).unwrap();
        assert!(
            relations.held > 0 && relations.unheld.is_empty(),
            "{format}: {relations:?}"
        );
    }
    assert_eq!(parser.write(file, &[(path, to)]).unwrap().bytes, after);
}

#[test]
fn the_checksum_of_a_tar_header_follows_a_change() {
    let [before, after] = [tar("a", "006103\0 "), tar("b", "006104\0 ")];
    follows("tar_ustar", &before, ("entries[0].name", "b"), &after);
}

#[test]
fn the_checksums_of_a_7z_header_follow_a_change() {
    let file = |start: &str, header: &str, name: &str| {
        bytes(&format!(
            "377abcaf271c0004{start}01000000000000004c00000000000000{header}000104060001090100070b0100\
             0221210118040303010301000c000000080a010000000000000501110d00{name}0000140a0100000005\
             6936c0d501150601002080a4810000"
        ))
    };
    let empty = file("e2b3c41a", "ab29317d", "65006d00700074007900");
    let other = file("1e75d523", "ab95cf31", "6f007400680065007200");
    let name = "header.files.properties[0].body.names[0].name";
    follows("seven_zip", &empty, (name, "other"), &other);
}
