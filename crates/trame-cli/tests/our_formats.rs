//! The relations that the descriptions of `formats/` state, over files that
//! other programs made: GNU tar 1.35, and py7zr 1.1.5.

use std::ops::Range;
use std::path::Path;

use trame_cli::{Engine, Parser};
use trame_testing::tables::bytes;

/// The header of an archive that holds a file of five bytes, of this name.
fn tar(name: &str, checksum: &str) -> Vec<u8> {
    let mut header = vec![0; 512];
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
    ];
    for (at, field) in fields {
        header[at..at + field.len()].copy_from_slice(field.as_bytes());
    }
    header
}

/// A checksum holds in a file of the format, and follows a change.
fn follows(format: &str, file: &[u8], (path, to): (&str, &str), at: Range<usize>) -> Vec<u8> {
    let formats = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formats");
    let description = formats.join(format!("{format}.ksy"));
    let parser = Parser::load(&description, &formats, Engine::Compiled).unwrap();
    let relations = |file: &[u8]| {
        let found = parser.fields(file).unwrap().unwrap();
        let relations = parser.relations(file, &found).unwrap();
        (relations.held, relations.unheld)
    };
    assert_eq!(relations(file), (1, Vec::new()));
    let written = parser.write(file, &[(path, to)]).unwrap();
    assert_eq!(relations(&written.bytes), (1, Vec::new()));
    let followed = written.followed.iter();
    let followed: Vec<String> = followed
        .map(|one| parser.path_of(&written.fields, *one))
        .collect();
    assert_eq!(followed.len(), 1, "{followed:?}");
    written.bytes[at].to_vec()
}

#[test]
fn the_checksum_of_a_tar_header_follows_a_change() {
    let mut name = "62".to_string();
    name.extend(["00"; 99]);
    let found = follows("tar_ustar", &tar("a", "006103\0 "), ("name", &name), 0..512);
    // What tar gives for a file of that name.
    assert_eq!(found, tar("b", "006104\0 "));
}

#[test]
fn the_checksum_of_a_7z_header_follows_a_change() {
    let file = bytes("377abcaf271c00040720cd67f2010000000000001600000000000000dc7031b4");
    let found = follows("seven_zip", &file, ("next_header_size", "23"), 8..12);
    // By zlib.
    assert_eq!(found, 0xfc68_6c68_u32.to_le_bytes());
}
