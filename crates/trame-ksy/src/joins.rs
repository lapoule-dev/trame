//! The bytes of several elements read as one stream, said in a description
//! by the key `-join` of an instance: one that Kaitai's own tools pass over,
//! as all those that start with `-`.
//!
//! ```yaml
//! seq:
//!   - id: chunks
//!     type: chunk
//!     repeat: eos
//! instances:
//!   image:
//!     -join: {of: chunks, each: _.body, if: '_.type == "IDAT"'}
//!     -layers: [zlib]
//!     type: pixels
//! ```
//!
//! `of` is a repeated field, `each` the bytes that one of its elements holds,
//! and `if` says which elements hold some, where not all do: `_` is the
//! element in both. `-join: parts` is short for elements that are the bytes
//! themselves: `{of: parts, each: _}`.
//!
//! The instance is read as any other is, in the bytes that are put end to
//! end instead of those of a stream. So `pos` is a position among them, from
//! the first of them when nothing says, and there is no `io`. Where nothing
//! says how many bytes a string, bytes or a layer takes, it is all of them.

use trame_core::expr::Expr;
use trame_core::model::Joined;

use crate::import::{Res, expression, key_text, mapping, refuse};
use crate::yaml::Yaml;

/// The key of an instance that says it.
pub(crate) const KEY: &str = "-join";

/// What is read as one stream, as the value of the key says it. `at` is the
/// key.
pub(crate) fn joined(at: &Yaml, node: &Yaml) -> Res<Joined> {
    let it = || Expr::Name("_".into());
    if !matches!(node, Yaml::Map(_)) {
        return Ok(Joined {
            of: expression(node, "join/of")?,
            each: it(),
            cond: None,
        });
    }
    let (mut of, mut each, mut cond) = (None, it(), None);
    for (key, value) in mapping(node, "join/not a mapping")? {
        match key_text(key, "join")? {
            "of" => of = Some(expression(value, "join/of")?),
            "each" => each = expression(value, "join/each")?,
            "if" => cond = Some(expression(value, "join/if")?),
            name => return refuse(key, format!("unknown key/join: {name}"), "not known"),
        }
    }
    let Some(of) = of else {
        return refuse(at, "join/of", "the list is said, by `of`");
    };
    Ok(Joined { of, each, cond })
}
