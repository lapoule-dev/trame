//! Bytes and strings compared with constants where they are not read yet,
//! read by every engine: the compiled engine gives the data the reference
//! engine gives, on the same bytes, and that data is what the bytes hold.

use trame_testing::agreement::json as agreed;
use trame_testing::engines::parsers;

/// A structure that is read first, and whose two instances are three
/// bytes from the start of the input when the bytes and the string that a
/// structure read after it holds are the ones written, and two when they
/// are not. Kaitai reads them once everything is read.
const ASKED_BEFORE_IT_IS_READ: &str = "
meta:
  id: t
seq:
  - id: child
    type: child
  - id: holder
    type: holder
  - id: tail
    size: 1
    if: holder.name == [2]
types:
  child:
    seq:
      - id: v
        type: u1
    instances:
      x:
        pos: 0
        size: '_parent.holder.name == [1] ? 3 : 2'
      y:
        pos: 0
        size: '_parent.holder.word != \"a\" ? 3 : 2'
  holder:
    seq:
      - id: name
        size: 1
      - id: word
        type: str
        size: 1
        encoding: ASCII
";

#[test]
fn the_engines_compare_what_is_read_after_it_is_asked_the_same() {
    let parsers = parsers(ASKED_BEFORE_IT_IS_READ);
    for name in 0..4u8 {
        for word in *b"abc" {
            let input = [9, name, word, 0xee];
            let part = |holds: bool| match holds {
                true => format!("09{name:02x}{word:02x}"),
                false => format!("09{name:02x}"),
            };
            let tail = match name {
                2 => r#","tail":"ee""#,
                _ => "",
            };
            let expected = format!(
                r#"{{"child":{{"v":9,"x":"{}","y":"{}"}},"holder":{{"name":"{name:02x}","word":"{}"}}{tail}}}"#,
                part(name == 1),
                part(word != b'a'),
                char::from(word),
            );
            assert_eq!(agreed(&parsers, &input), Some(expected), "{input:?}");
        }
    }
    // The bytes that are compared are not there.
    assert_eq!(agreed(&parsers, &[9]), None);
}
