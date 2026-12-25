//! The encodings of strings, their names and their tables.

mod data;
mod drawn;
mod marks;
mod names;
mod pages;
mod several;
mod values;
mod writings;

/// The bytes that these digits write.
fn hex(digits: &str) -> Vec<u8> {
    let (pairs, _) = digits.as_bytes().as_chunks::<2>();
    let byte = |pair: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16);
    pairs.iter().map(|pair| byte(pair).unwrap()).collect()
}
