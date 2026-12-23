//! A value as JSON, with the rules of [`crate::json`].

use std::fmt;

use super::{Event, Found, Item, Kind};
use crate::json::{finite_or_not, hex, named, string};

/// Writes a value after what `out` holds. `from` is the way to it from the
/// structure that a way in it is then said from.
pub(crate) fn print(out: &mut String, item: Item, from: &str) {
    // Whether a value came before in what is open.
    let mut after = false;
    // What closes each list and structure that is open.
    let mut open = Vec::new();
    for event in item.events() {
        if after && event != Event::Close {
            out.push(',');
        }
        after = true;
        match event {
            Event::Key(name) => {
                string(out, name);
                out.push(':');
                after = false;
            }
            Event::Close => out.extend(open.pop()),
            Event::Value(kind) => match kind {
                Kind::Null => out.push_str("null"),
                Kind::Bool(value) => out.push_str(if value { "true" } else { "false" }),
                Kind::Int(value) => named(out, &value, None),
                Kind::Float(value) => finite_or_not(out, value, &value.to_string()),
                Kind::Single(value) => finite_or_not(out, value.into(), &value.to_string()),
                Kind::Text(value) => string(out, value),
                Kind::Bytes(value) => hex(out, value),
                Kind::Named { name, value } => named(out, &value, Some(name)),
                Kind::Undecoded { encoding, bytes } => {
                    out.push_str("{\"encoding\":");
                    match encoding {
                        Some(name) => string(out, name),
                        None => out.push_str("null"),
                    }
                    out.push_str(",\"bytes\":");
                    hex(out, bytes);
                    out.push('}');
                }
                Kind::Path(path) => {
                    out.push_str("{\"path\":");
                    let names = [from, path].into_iter().filter(|names| !names.is_empty());
                    string(out, &names.collect::<Vec<_>>().join("/"));
                    out.push('}');
                }
                Kind::List(_) => {
                    out.push('[');
                    open.push(']');
                    after = false;
                }
                Kind::Structure(_) => {
                    out.push('{');
                    open.push('}');
                    after = false;
                }
            },
        }
    }
}

/// As JSON, on one line.
impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        print(&mut out, self.root(), "");
        f.write_str(&out)
    }
}
