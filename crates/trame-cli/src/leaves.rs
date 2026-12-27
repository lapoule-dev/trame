//! Which field reads each byte of a file: the leaves of a description,
//! without the values and without anything that judges them.

use trame_core::lower::Reading;
use trame_core::plan::{Op, Parsed, Span};
use trame_core::prim::Order;

use crate::Parser;

/// What a [`Leaf`] of bytes that no field reads is.
pub const GAP: &str = "gap";

/// What a [`Leaf`] of bytes that the description fixes is.
pub const CONSTANT: &str = "constant";

/// Bytes of a file that one field reads and that no field inside it does,
/// or a run of bytes that no field reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    /// Where its bytes start in the file, and where they end.
    pub start: u64,
    pub end: u64,
    /// The type that holds the field and its name, `first::nested/name`, as
    /// the plan names it: empty for bytes that no field reads.
    pub path: String,
    /// What the field is, in a word: the name of a number (`u2le`), its
    /// width for bits (`b5`), `array of u2le` for numbers found as one
    /// field, `text`, `bytes`, [`CONSTANT`] for the bytes of a `contents`,
    /// or [`GAP`]. What is only checked once it is read, by a `valid`, is
    /// what it is read as.
    pub what: String,
}

/// Which bits of the byte at `place` of its bytes a field of bits reads,
/// `width` of them after the `taken` first.
fn mask(place: usize, taken: u8, width: u8, order: Order) -> u8 {
    let (first, end) = (usize::from(taken), usize::from(taken) + usize::from(width));
    let read = |bit: &usize| (first..end).contains(&(8 * place + bit));
    let bits = (0..8).filter(read).map(|bit| match order {
        Order::Big => 0x80 >> bit,
        Order::Little => 1 << bit,
    });
    bits.fold(0, |mask, bit: u8| mask | bit)
}

impl Parser {
    /// The leaves of a file, by a run that gave these fields
    /// ([`Parser::fields`]): those that fields read, in the order of the
    /// walk, then each run of bytes that none reads, in the order of the
    /// file.
    ///
    /// A structure, an array, a value that is worked out and what is read
    /// in bytes that were decoded or made are no leaves. Neither is a field
    /// that reads again what another before it has, be it one bit of it, as
    /// bytes read at a position and once more in sequence: the bytes that it
    /// alone reads are with those that none reads.
    ///
    /// ```
    /// use trame_cli::{Engine, Parser};
    /// # use trame_core::model::Library;
    /// # let source = "{meta: {id: t}, seq: [{id: size, type: u1}, {id: name, size: size}]}";
    /// # let library = Library::alone(trame_ksy::import::import(source).unwrap());
    /// // seq: [{id: size, type: u1}, {id: name, size: size}]
    /// let parser = Parser::new(&library, Engine::Reference).unwrap();
    /// let input = b"\x02ab!";
    /// let leaves = parser.leaves(input, &parser.fields(input).unwrap().unwrap());
    /// let told = leaves.iter().map(|one| (one.start, one.end, &one.path[..], &one.what[..]));
    /// let expected = [(0, 1, "t/size", "u1"), (1, 3, "t/name", "bytes"), (3, 4, "", "gap")];
    /// assert_eq!(told.collect::<Vec<_>>(), expected);
    /// ```
    pub fn leaves(&self, input: &[u8], parsed: &Parsed) -> Vec<Leaf> {
        let fixed = self.fixed();
        // The bits of each byte that a leaf has.
        let mut had = vec![0u8; input.len()];
        let mut leaves = Vec::new();
        for span in &parsed.spans {
            let field = span.field as usize;
            let Some(what) = self.what(span, &fixed) else {
                continue;
            };
            let bytes = usize::try_from(span.start)
                .ok()
                .zip(span.end.try_into().ok());
            let Some(had) = bytes.and_then(|(start, end): (usize, usize)| had.get_mut(start..end))
            else {
                continue;
            };
            let mask = |place: usize| match self.lowered.fields[field].reading {
                Reading::Bits {
                    taken,
                    width,
                    order,
                } => mask(place, taken, width, order),
                _ => 0xff,
            };
            if (had.iter().enumerate()).any(|(place, had)| had & mask(place) != 0) {
                continue;
            }
            for (place, had) in had.iter_mut().enumerate() {
                *had |= mask(place);
            }
            leaves.push(Leaf {
                start: span.start,
                end: span.end,
                path: self.lowered.plan.fields[field].clone(),
                what,
            });
        }
        let mut at = 0;
        for run in had.chunk_by(|one, next| (*one == 0) == (*next == 0)) {
            let start = at;
            at += run.len();
            if run[0] == 0 {
                leaves.push(Leaf {
                    start: start as u64,
                    end: at as u64,
                    path: String::new(),
                    what: GAP.into(),
                });
            }
        }
        leaves
    }

    /// What a field that was found is when it is a leaf, in a word.
    fn what(&self, span: &Span, fixed: &[bool]) -> Option<String> {
        let field = span.field as usize;
        Some(match &self.lowered.fields.get(field)?.reading {
            Reading::Structure | Reading::Array | Reading::Opaque => return None,
            Reading::Worth(_) | Reading::LeftOut(_) => return None,
            // It is a leaf when no piece of it is a field.
            Reading::Means(_) if span.inside != 0 => return None,
            Reading::Number(prim) => prim.name().into(),
            Reading::Bits { width, .. } => format!("b{width}"),
            Reading::Column { of, .. } => format!("array of {}", of.name()),
            Reading::Text { .. } | Reading::Means(_) => "text".into(),
            Reading::Bytes(_) if fixed[field] => CONSTANT.into(),
            Reading::Bytes(_) | Reading::Found | Reading::Same => "bytes".into(),
        })
    }

    /// For each field of the plan, whether it reads the same bytes in every
    /// file: wherever the plan reads it, it reads a constant.
    fn fixed(&self) -> Vec<bool> {
        let plan = &self.lowered.plan;
        let (mut read, mut varies) = (
            vec![false; plan.fields.len()],
            vec![false; plan.fields.len()],
        );
        for rule in &plan.rules {
            rule.body.each(&mut |op| {
                if let Op::Field { field, body } = op {
                    let to = match **body {
                        Op::Lit(_) => &mut read,
                        _ => &mut varies,
                    };
                    to[*field as usize] = true;
                }
            });
        }
        let only = |(read, varies): (bool, bool)| read && !varies;
        read.into_iter().zip(varies).map(only).collect()
    }
}
