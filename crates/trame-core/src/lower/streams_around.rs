//! Streams handed to a type that are those of the structures around it.
//!
//! ```text
//! seq: [{id: z, type: pa(_io)}]
//! types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 20}]}}
//! ```
//!
//! What a type asks of what it is handed is worked out before the type is
//! read, by whoever reads it (see `params`): where a stream stands that goes
//! on being read is another number by the time the type asks. But what hands
//! its own stream is the structure around the type, and the type has a name
//! for that stream: `p.pos` is `_parent._io.pos`, which is known where it is
//! asked for, or refused by name. So it is written, before anything is
//! lowered.
//!
//! It is so where all that reads the type hands it the same stream, that of
//! the structure that reads it or of one above that, by its name or by that
//! of a structure that is read in it. A stream that is handed on is that of
//! a structure further above. Anything else is left as it is.

use std::collections::HashMap;

use crate::expr::{Expr, MAX_DEPTH};
use crate::model::{InstanceBody, Type, What};

use super::awaited::{MAX_PARTS, take};
use super::given::each;
use super::paths::{chain, members};
use super::simpler::rewritten;
use super::text::read;
use super::{Lowerer, Rewritten, Source};

/// How the stream of a structure around a type is named from the type.
type Names = Vec<String>;

/// What was looked for, and how much more may be looked at.
struct Around {
    /// By the type and by what it names, from one of its parameters to a
    /// stream.
    known: HashMap<(usize, Names), Option<Names>>,
    left: usize,
}

/// The library with each such stream named from the type that asks where it
/// stands. Nothing when there is none.
pub(super) fn named_from_within(source: Source) -> Option<Rewritten> {
    let mut around = Around {
        known: HashMap::new(),
        left: MAX_PARTS,
    };
    rewritten(source, asks_a_place, |known, ty, one| {
        let mut any = false;
        each(one, &mut |expr| {
            if asks_a_place(expr) {
                any |= known.names_streams(ty, expr, MAX_DEPTH, &mut around);
            }
        });
        any
    })
}

/// The stream that a value asks where it stands, by names that do not start
/// from a structure above.
fn stream_asked(expr: &Expr) -> Option<Vec<&str>> {
    match expr {
        Expr::Member(of, name) if matches!(name.as_str(), "pos" | "eof") => {
            chain(of).filter(|names| !names[0].starts_with('_'))
        }
        _ => None,
    }
}

fn asks_a_place(expr: &Expr) -> bool {
    let mut left = vec![expr];
    while let Some(part) = left.pop() {
        if stream_asked(part).is_some() {
            return true;
        }
        left.extend(part.parts());
    }
    false
}

fn owned(names: &[&str]) -> Names {
    names.iter().map(|name| name.to_string()).collect()
}

impl Lowerer<'_> {
    /// Names such streams in an expression of a type, as far down as
    /// `depth`. Says whether there was one.
    fn names_streams(&self, ty: usize, expr: &mut Expr, depth: usize, around: &mut Around) -> bool {
        let Some(depth) = depth
            .checked_sub(1)
            .filter(|_| take(&mut around.left).is_some())
        else {
            return false;
        };
        if let Some(asked) = stream_asked(expr) {
            let Some(names) = self.stream_around(ty, &asked, depth, around) else {
                return false;
            };
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            *expr.parts_mut()[0] = members(&names);
            return true;
        }
        let mut any = false;
        for part in expr.parts_mut() {
            any |= self.names_streams(ty, part, depth, around);
        }
        any
    }

    /// The names that lead from a type to the stream that `asked` names
    /// there, from one of its parameters, when that is of a structure around
    /// it whatever reads the type.
    fn stream_around(
        &self,
        ty: usize,
        asked: &[&str],
        depth: usize,
        around: &mut Around,
    ) -> Option<Names> {
        let depth = depth.checked_sub(1)?;
        let params = &self.nodes[ty].ty.params;
        let place = params.iter().position(|one| one.id == asked[0])?;
        let key = (ty, owned(asked));
        if let Some(known) = around.known.get(&key) {
            return known.clone();
        }
        let found = self.agreed_around(ty, (place, &asked[1..]), depth, around);
        around.known.insert(key, found.clone());
        found
    }

    /// The same for the parameter at this place, and what is asked of it.
    fn agreed_around(
        &self,
        ty: usize,
        (place, asked): (usize, &[&str]),
        depth: usize,
        around: &mut Around,
    ) -> Option<Names> {
        let mut agreed = None;
        for (caller, node) in self.nodes.iter().enumerate() {
            for (what, _) in read(node.ty) {
                take(&mut around.left)?;
                if self.structure_of(caller, what) != Some(ty) {
                    continue;
                }
                let What::User { args, .. } = what else {
                    return None;
                };
                let handed = [chain(args.get(place)?)?, asked.to_vec()].concat();
                let names = self.as_read_by(caller, ty, &handed, depth, around)?;
                if says_a_parent(node.ty) || *agreed.get_or_insert_with(|| names.clone()) != names {
                    return None;
                }
            }
        }
        agreed
    }

    /// The same stream as the type that is read names it: `handed` names it
    /// from the type that reads it.
    fn as_read_by(
        &self,
        caller: usize,
        ty: usize,
        handed: &[&str],
        depth: usize,
        around: &mut Around,
    ) -> Option<Names> {
        // The first type of a description names nothing that reads it.
        self.nodes[ty].parent?;
        let (last, above) = handed.split_last()?;
        let names = match above {
            [] if *last != "_io" => self.stream_around(caller, handed, depth, around)?,
            _ if *last != "_io" => return None,
            _ if above
                .iter()
                .all(|name| matches!(*name, "_parent" | "_root")) =>
            {
                owned(handed)
            }
            _ if self.is_read_in_its_stream(caller, above) => owned(&["_io"]),
            // Whether the structure is there is asked with it.
            _ if self.is_choice(caller, above) => owned(handed),
            _ => self.stream_around(caller, handed, depth, around)?,
        };
        if names[0] == "_root" {
            return (self.top(caller) == self.top(ty)).then_some(names);
        }
        Some([owned(&["_parent"]), names].concat())
    }

    /// Whether these names are that of a field of a type that reads one of
    /// several structures.
    fn is_choice(&self, ty: usize, names: &[&str]) -> bool {
        let [name] = names else {
            return false;
        };
        let mut seq = self.nodes[ty].ty.seq.iter();
        let field = seq.find(|attr| attr.id.as_deref() == Some(*name));
        field.is_some_and(|attr| matches!(attr.what, What::Switch(_)))
    }

    /// Whether the structure that these names lead to, from one of a type, is
    /// always read in the stream of that type.
    fn is_read_in_its_stream(&self, mut ty: usize, names: &[&str]) -> bool {
        names.iter().all(|name| {
            let seq = &self.nodes[ty].ty.seq;
            let field = seq.iter().position(|attr| {
                let one = attr.cond.is_none() && attr.extent.is_none();
                one && attr.id.as_deref() == Some(*name) && matches!(attr.what, What::User { .. })
            });
            let inside = field.and_then(|field| self.read_by(ty, field));
            ty = inside.unwrap_or(ty);
            inside.is_some()
        })
    }
}

/// Whether a field of a type says which structure is `_parent` for what it
/// reads.
fn says_a_parent(ty: &Type) -> bool {
    let placed = ty.instances.iter().filter_map(|one| match &one.body {
        InstanceBody::Read { attr, .. } => Some(&**attr),
        InstanceBody::Value { .. } => None,
    });
    ty.seq
        .iter()
        .chain(placed)
        .any(|attr| attr.parent.is_some())
}
