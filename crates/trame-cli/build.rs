//! Puts the pack of formats that `TRAME_FORMATS` names in the program: see
//! `src/formats.rs`. Without that name the program carries none.

use std::path::{Path, PathBuf};
use std::{env, fs};

const NAME: &str = "TRAME_FORMATS";

fn main() {
    println!("cargo:rerun-if-env-changed={NAME}");
    println!("cargo:rerun-if-changed=build.rs");
    let named = env::var_os(NAME).filter(|name| !name.is_empty());
    let carried = match named.map(PathBuf::from) {
        None => "None".to_string(),
        Some(pack) => {
            // Cargo runs this somewhere else than where it was called.
            assert!(
                pack.is_absolute() && pack.is_file(),
                "{NAME} is to be the absolute path of a file: {}",
                pack.display()
            );
            println!("cargo:rerun-if-changed={}", pack.display());
            format!("Some(include_bytes!({:?}))", pack.to_string_lossy())
        }
    };
    let out = env::var_os("OUT_DIR").expect("cargo sets it");
    fs::write(Path::new(&out).join("formats.rs"), carried).expect("cargo made the directory");
}
