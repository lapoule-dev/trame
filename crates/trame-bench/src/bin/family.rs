//! `family`: the known formats in one graph, from any file down to each.
//!
//! ```sh
//! family report FORMATS GALLERY [where the gallery came from]
//! family page FORMATS GALLERY
//! family json FORMATS GALLERY
//! ```
//!
//! GALLERY is a directory of descriptions, `kaitai/formats`. FORMATS is
//! `formats`: the descriptions that the gallery does not have, and
//! `inside.tsv`, the formats that are another one with something more.
//! `report` writes a report in Markdown, `page` a page of HTML to go through
//! the graph with, and `json` the graph alone. No data file is read: what is
//! above what is proven ([`trame_bench::family`]).

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use trame_bench::family::tree::{Kind, Tree, described, of_the_model, page, render};
use trame_ksy::gallery;

const USAGE: &str = "usage: family report|page|json FORMATS GALLERY [where the gallery came from]";

fn made(formats: &Path, given: &Path) -> Result<Tree, String> {
    let told = |error: std::io::Error| error.to_string();
    let mut all = described(given, Kind::Gallery, "").map_err(told)?;
    all.extend(described(formats, Kind::Added, "formats/").map_err(told)?);
    all.extend(of_the_model());
    let inside = std::fs::read_to_string(formats.join("inside.tsv")).map_err(told)?;
    Tree::of(all, &inside)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (what, formats, given, origin) = match &args[..] {
        [what, formats, given] => (what, formats, given, None),
        [what, formats, given, origin] => (what, formats, given, Some(origin.clone())),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let (formats, given) = (Path::new(formats), Path::new(given));
    let written = made(formats, given).and_then(|tree| match what.as_str() {
        "report" => Ok(render(&tree, &gallery::source(given, origin))),
        "page" => {
            let revision = gallery::git_revision(given);
            Ok(page(&tree, revision.as_deref().unwrap_or("master")))
        }
        "json" => Ok(tree.json()),
        _ => Err(USAGE.to_string()),
    });
    match written {
        Ok(text) => {
            println!("{}", text.trim_end());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
