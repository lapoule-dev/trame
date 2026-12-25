use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The code of a module of this crate and of those inside it, without what
/// is said about it and without its tests.
fn code(at: &Path) -> String {
    if !at.is_dir() {
        let text = fs::read_to_string(at).unwrap_or_default();
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        let lines = code
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"));
        return lines.collect::<Vec<_>>().join("\n");
    }
    let inside = fs::read_dir(at).unwrap().map(|entry| entry.unwrap().path());
    let inside = inside.filter(|path| !path.ends_with("tests.rs") && !path.ends_with("tests"));
    inside.map(|path| code(&path) + "\n").collect()
}

/// The modules of this crate that one uses, and those that they use.
fn used(name: &str) -> BTreeSet<String> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = BTreeSet::new();
    let mut left = vec![name.to_string()];
    while let Some(name) = left.pop() {
        if !all.insert(name.clone()) {
            continue;
        }
        let code = code(&src.join(&name)) + &code(&src.join(format!("{name}.rs")));
        for after in code.split("crate::").skip(1) {
            // One name, or several between braces.
            let names = match after.strip_prefix('{') {
                Some(several) => several.split('}').next().unwrap_or_default(),
                None => after.split([';', ',']).next().unwrap_or_default(),
            };
            left.extend(names.split(',').filter_map(|name| {
                let is_part = |one: char| one.is_alphanumeric() || one == '_';
                let name = name.trim().split(|one| !is_part(one)).next()?;
                Some(name.to_string()).filter(|name| !name.is_empty())
            }));
        }
    }
    all
}

/// The core of writing takes fields and values: a text is for whoever asks.
#[test]
fn writing_knows_nothing_of_json() {
    let used = used("write");
    for name in ["computed", "contents", "lower"] {
        assert!(used.contains(name), "{used:?}");
    }
    assert!(!used.contains("json"), "{used:?}");
}
