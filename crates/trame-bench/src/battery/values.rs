//! Values drawn for a file: numbers of a type, bytes, letters.

use trame_core::prim::{Kind, Prim};
use trame_core::write::Put;

use super::rng::Rng;

/// What the values of a number are drawn among.
#[derive(Clone, Debug, PartialEq)]
pub enum Spread {
    /// Any that its type holds.
    Any,
    /// From zero to this one.
    Up(u64),
    /// One of these.
    Among(Vec<i128>),
}

impl Spread {
    /// One for a field of this type: any number for half of the fields, few
    /// for the others, as counters and codes are in files.
    pub fn drawn(rng: &mut Rng, prim: Prim) -> Spread {
        let most = most(prim).min(u64::from(u32::MAX) as i128) as u64;
        match rng.below(4) {
            0 | 1 => Spread::Any,
            2 => Spread::Up(rng.below(most.min(1000)) + 1),
            _ => {
                let count = rng.count(2, 6);
                let one = |rng: &mut Rng| i128::from(rng.below(most.min(4000) + 1));
                Spread::Among((0..count).map(|_| one(rng)).collect())
            }
        }
    }
}

/// The greatest whole number that a type holds: for a float, the greatest
/// that every float of it tells from the next.
pub fn most(prim: Prim) -> i128 {
    let bits = 8 * prim.size() as u32;
    match prim.kind() {
        Kind::Unsigned => (1i128 << bits) - 1,
        Kind::Signed => (1i128 << (bits - 1)) - 1,
        Kind::Float => 1 << 20,
    }
}

/// The least.
pub fn least(prim: Prim) -> i128 {
    match prim.kind() {
        Kind::Unsigned => 0,
        Kind::Signed => -most(prim) - 1,
        Kind::Float => -(1 << 20),
    }
}

/// A float that its type holds exactly, and that is a number: three in four
/// are a few digits after a point in base two, as measures are, and the
/// others any bits but those of what is no number.
fn float(rng: &mut Rng, prim: Prim) -> f64 {
    if !rng.one_in(4) {
        return rng.between(-100_000, 100_000) as f64 / 64.0;
    }
    let value = match prim.size() {
        4 => {
            // An exponent of all ones is no number.
            let bits = rng.next() as u32 & !(1 << 30);
            f64::from(f32::from_bits(bits))
        }
        _ => f64::from_bits(rng.next() & !(1 << 62)),
    };
    // Zero has one writing here.
    if value == 0.0 { 0.0 } else { value }
}

/// A value of a number.
pub fn number(rng: &mut Rng, prim: Prim, spread: &Spread) -> Put {
    if prim.kind() == Kind::Float {
        return Put::Float(match spread {
            Spread::Any => float(rng, prim),
            Spread::Up(most) => rng.below(most.saturating_add(1).min(1 << 20)) as f64,
            Spread::Among(all) => *rng.pick(all) as f64,
        });
    }
    let (least, most) = (least(prim), most(prim));
    Put::Int(match spread {
        Spread::Any => rng.between(least, most),
        Spread::Up(up) => rng.between(0, i128::from(*up).min(most)),
        Spread::Among(all) => (*rng.pick(all)).clamp(least, most),
    })
}

/// Small letters.
pub fn letters(rng: &mut Rng, len: usize) -> String {
    (0..len)
        .map(|_| char::from(b'a' + rng.below(26) as u8))
        .collect()
}

/// Words of small letters with one space between them, in so many bytes.
pub fn words(rng: &mut Rng, len: usize) -> String {
    let mut text = String::new();
    while text.len() < len {
        if !text.is_empty() {
            text.push(' ');
        }
        let word = rng.count(1, 9);
        text.push_str(&letters(rng, word));
    }
    text.truncate(len);
    // No space at either end: a text that is padded would lose it.
    let text = text.trim_end().to_string();
    match text.len() < len {
        true => format!("{text}{}", letters(rng, len - text.len())),
        false => text,
    }
}

/// Bytes as a payload has them: of one of several kinds, so that payloads
/// are not all noise.
pub fn payload(rng: &mut Rng, len: usize) -> Vec<u8> {
    match rng.below(4) {
        0 => rng.bytes(len),
        1 => words(rng, len).into_bytes(),
        2 => {
            // Small numbers of two bytes.
            let mut bytes = Vec::with_capacity(len);
            while bytes.len() < len {
                bytes.extend((rng.below(300) as u16).to_le_bytes());
            }
            bytes.truncate(len);
            bytes
        }
        _ => {
            let among = rng.bytes(8);
            rng.bytes_of(len, &among)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_drawn_is_one_that_its_type_holds() {
        let mut rng = Rng::new(11);
        for &prim in Prim::ALL {
            for spread in [Spread::Any, Spread::Up(300), Spread::Among(vec![0, 70_000])] {
                for _ in 0..40 {
                    match number(&mut rng, prim, &spread) {
                        Put::Int(value) => {
                            assert!(least(prim) <= value && value <= most(prim));
                            assert!(prim.fits(value as u64), "{value} {}", prim.name());
                        }
                        Put::Float(value) => {
                            assert!(value.is_finite());
                            if prim.size() == 4 {
                                assert_eq!(f64::from(value as f32), value);
                            }
                        }
                        other => panic!("{other:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn words_are_as_long_as_asked_and_end_on_a_letter() {
        let mut rng = Rng::new(2);
        for len in 0..60 {
            let text = words(&mut rng, len);
            assert_eq!(text.len(), len);
            assert!(!text.ends_with(' ') && !text.starts_with(' '));
            assert_eq!(payload(&mut rng, len).len(), len);
        }
    }
}
