//! The relations that the descriptions of `formats/` state, over files that
//! other programs made: GNU tar 1.35, py7zr 1.1.5, XZ Utils 5.4 and Git 2.43.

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

#[test]
fn the_index_of_xz_follows_a_change() {
    let file = |len: &str, data: &str, end: &str| {
        bytes(&format!(
            "fd377a585a000000ff12d9410200210116000000742fe5a301{len}{data}{end}\
             06729e7a010000000000595a"
        ))
    };
    // Its lengths take all the bits of a group of the index.
    let long: String = (0..100).map(|at| format!("{:02x}", 2 * at)).collect();
    let before = file("0004", "68656c6c6f", "0000000000011505b0a75967");
    let after = file("0063", &long, "000001746498ac0a21");
    let data = "stream.parts[0].block.chunks[0].data";
    follows("xz", &before, (data, &long), &after);
}

#[test]
fn the_index_of_git_follows_a_change() {
    let entry = |rest: &str| {
        let stat = "00".repeat(24);
        bytes(&format!(
            "444952430000000200000001{stat}000081a4{zeros}{rest}",
            zeros = "00".repeat(12)
        ))
    };
    let blob = "b6fc4c620b67d95f953a5c1c1230aaab5db5a1b0";
    let before = "00046e616d65000000000000b42c89349e96f53b4c7324af13064ec82234cc58";
    let after = "00066c6f6e67657200000000da920ccac09b82a4fb1cc1ae699508a5bb8b7c5d";
    let [before, after] = [before, after].map(|rest| entry(&format!("{blob}{rest}")));
    follows("git_index", &before, ("entries[0].name", "longer"), &after);
}
