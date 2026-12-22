//! What the model says that Kaitai's grammar cannot (brief, section 5.2).
//!
//! Nothing here is read or written yet: the lowering refuses each of these
//! by name.

use crate::expr::{BinOp, Expr};

/// The value of a field, stated as following from the structure, so that a
/// writer works it out again and a reader can check it.
///
/// It is stated on the field, apart from the expressions that use the
/// field: `size: len` on `data` says how to read `data`; the relation on
/// `len` says that `len` is the length of `data`.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    /// What is measured in the structure.
    pub of: Vec<Quantity>,
    /// The value of the field, from what is measured: `_[0]` is the first
    /// of `of`, `_[1]` the second. It may name other fields.
    pub value: Expr,
}

impl Relation {
    /// The field is this quantity, and nothing is done to it.
    pub fn is(quantity: Quantity) -> Relation {
        Relation {
            of: vec![quantity],
            value: measured(0),
        }
    }

    /// Whether the value takes a checksum.
    pub fn is_checksum(&self) -> bool {
        let sum = |of: &Quantity| matches!(of, Quantity::Checksum { .. });
        self.of.iter().any(sum)
    }
}

/// `_[index]`: a quantity in the value of a [`Relation`].
pub fn measured(index: usize) -> Expr {
    let it = Box::new(Expr::Name("_".into()));
    Expr::Index(it, Box::new(Expr::Int(index as i128)))
}

/// `x` rounded up to a multiple of `n`, in the expression language:
/// `(x + (n - 1)) / n * n`.
pub fn align(x: Expr, n: u32) -> Expr {
    let binary = |op, a, b| Expr::Binary(op, Box::new(a), Box::new(b));
    let n = i128::from(n);
    let past = binary(BinOp::Add, x, Expr::Int(n - 1));
    binary(
        BinOp::Mul,
        binary(BinOp::Div, past, Expr::Int(n)),
        Expr::Int(n),
    )
}

/// Something measured in a structure, once it is laid out.
///
/// A field is named as an expression of the type names it: `data`,
/// `_parent.data`, `entries[_index]`.
#[derive(Clone, Debug, PartialEq)]
pub enum Quantity {
    /// `len_of`: how many bytes a region takes.
    Len(Region),
    /// `count_of`: how many elements a repeated field has.
    Count(Expr),
    /// `offset_of`: where a field starts, in bytes from the start of the
    /// stream it stands in, as the position of an instance is counted.
    Offset(Expr),
    /// The checksum of the bytes of a region, as they stand in the file.
    Checksum {
        algorithm: Algorithm,
        region: Region,
    },
}

/// The bytes from the start of one field to the end of another, both
/// included. It holds no position, so it moves with its fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub first: Expr,
    pub last: Expr,
}

impl Region {
    /// The bytes of one field.
    pub fn field(name: &str) -> Region {
        Region::span(name, name)
    }

    /// The bytes from one field to another.
    pub fn span(first: &str, last: &str) -> Region {
        Region {
            first: Expr::Name(first.into()),
            last: Expr::Name(last.into()),
        }
    }
}

/// How a checksum is worked out. Each gives a number: what a field keeps of
/// it (its low bits, its complement) is said by the value of the relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    /// The CRC-32 of gzip, PNG and ZIP: polynomial `0x04c11db7`, bits taken
    /// from the lowest, started from and complemented with all ones.
    Crc32,
    /// Adler-32, as zlib computes it (RFC 1950).
    Adler32,
    /// The sum of the bytes, each a number from 0 to 255, not cut.
    Sum,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{Env, EvalError, Value, eval};

    struct Of(i128);

    impl Env for Of {
        fn name(&self, name: &str) -> Result<Value, EvalError> {
            assert_eq!(name, "_");
            Ok(Value::Array(vec![Value::Int(self.0), Value::Int(-1)]))
        }
    }

    #[test]
    fn a_relation_that_is_a_quantity_has_its_value() {
        let relation = Relation::is(Quantity::Len(Region::field("data")));
        assert_eq!(relation.value.to_string(), "_[0]");
        assert_eq!(eval(&relation.value, &Of(7)), Ok(Value::Int(7)));
        assert_eq!(eval(&measured(1), &Of(7)), Ok(Value::Int(-1)));
    }

    #[test]
    fn align_goes_up_to_the_next_multiple() {
        for (x, n, expected) in [(0, 4, 0), (1, 4, 4), (4, 4, 4), (5, 4, 8), (9, 1, 9)] {
            let aligned = eval(&align(measured(0), n), &Of(x));
            assert_eq!(aligned, Ok(Value::Int(expected)), "{x} to {n}");
        }
    }
}
