//! What a manifest may say, and what it says of a file.

use trame_cli::corpus::manifest::{Error, HEADER, parse};
use trame_core::hash::Hash;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// A good line, with one column replaced.
fn line(column: usize, value: &str) -> String {
    let hash = Hash::of(b"content").to_string();
    let mut fields = [
        "image/png.ksy",
        "https://example.org/repository",
        COMMIT,
        "tests/one.png",
        "MIT OR Apache-2.0",
        "7",
        &hash,
    ];
    fields[column] = value;
    fields.join("\t")
}

#[test]
fn good_lines_are_read_in_order() {
    let text = format!(
        "# a comment\n{HEADER}\n{}\n# another, \twith tabs\n{}\n",
        line(0, "image/png.ksy"),
        line(0, "text/c"),
    );
    let entries = parse(text.as_bytes()).unwrap();
    assert_eq!(entries.len(), 2);
    let first = &entries[0];
    assert_eq!(first.kind, "image/png.ksy");
    assert_eq!(first.source, "https://example.org/repository");
    assert_eq!(first.commit, COMMIT);
    assert_eq!(first.path, "tests/one.png");
    assert_eq!(first.licence, "MIT OR Apache-2.0");
    assert_eq!(first.size, 7);
    assert_eq!(first.hash, Hash::of(b"content"));
    assert_eq!(entries[1].kind, "text/c");
}

#[test]
fn a_bad_line_is_an_error_with_its_number() {
    let upper = Hash::of(b"content").to_string().to_uppercase();
    let multibyte = "é".repeat(32);
    let cases: &[(String, &str)] = &[
        (String::new(), "1 fields"),
        ("a\tb".into(), "2 fields"),
        (line(0, "text/c") + "\tmore", "8 fields"),
        (line(0, ""), "file type"),
        (line(0, "/etc"), "file type"),
        (line(0, "image/../.."), "file type"),
        (line(0, ".clones"), "file type"),
        (line(1, ""), "source repository"),
        (line(1, "--upload-pack=x"), "source repository"),
        (line(1, "ext::sh -c x"), "source repository"),
        (line(2, "0123abc"), "commit id"),
        (line(2, &"g".repeat(40)), "commit id"),
        (line(3, ""), "path in a repository"),
        (line(3, "../secret"), "path in a repository"),
        (line(4, " "), "licence"),
        (line(4, "see the README, maybe"), "licence"),
        (line(5, "+7"), "size"),
        (line(5, "seven"), "size"),
        (line(5, "99999999999999999999"), "size"),
        (line(6, "af13"), "BLAKE3"),
        (line(6, &upper), "BLAKE3"),
        (line(6, &multibyte), "BLAKE3"),
    ];
    for (bad, why) in cases {
        let text = format!("# comment\n{HEADER}\n{}\n{bad}\n", line(0, "text/c"));
        let error = parse(text.as_bytes()).expect_err(bad);
        assert_eq!(error.line, 4, "{bad:?}");
        assert!(error.why.contains(why), "{bad:?}: {}", error.why);
    }
}

#[test]
fn the_same_content_is_listed_once_for_a_type() {
    let one = line(0, "text/c");
    let text = format!("{HEADER}\n{one}\n{one}\n");
    assert_eq!(parse(text.as_bytes()).unwrap_err().line, 3);
}

#[test]
fn the_header_comes_first() {
    let error = |text: &[u8]| parse(text).unwrap_err();
    assert_eq!(error(format!("{}\n", line(0, "text/c")).as_bytes()).line, 1);
    assert_eq!(error(b"# only a comment\n").line, 2);
    assert_eq!(error(b"").line, 1);
    assert_eq!(parse(HEADER.as_bytes()), Ok(Vec::new()));
}

#[test]
fn bytes_that_are_not_text_are_an_error() {
    let mut text = format!("{HEADER}\n").into_bytes();
    text.extend([0xff, b'\n']);
    let error = Error {
        line: 2,
        why: "not UTF-8".into(),
    };
    assert_eq!(parse(&text), Err(error));
}
