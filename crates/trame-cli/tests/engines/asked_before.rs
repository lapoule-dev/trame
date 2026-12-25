//! Instances that a structure asks for where the stream is inside a byte, and
//! that another structure has: Kaitai's stream forgets the byte the first time
//! that something asks for one, whichever structure that is. The data in the
//! tables is what the reader that Kaitai's compiler writes gives for the same
//! bytes.

use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::lowering::{refuses, unreads};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

/// Holds what every engine reads: `part => bytes => data`, the part being
/// what stands for `$` in the description.
#[track_caller]
fn reads(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => read(&source.replace('$', part), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

#[test]
fn an_instance_of_a_structure_above_is_asked_for_once() {
    reads(
        "
meta: {id: t}
seq: [$, {id: e, type: b2}]
instances:
  far: {pos: 4, type: u1}
  sum: {value: far + 1}
types:
  one: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.far == 97}]}
  other: {seq: [{id: a, type: b3}, {id: b, type: b4, if: \"a == 3 and _root.far == 97\"}]}
  above: {seq: [{id: a, type: b3}, {id: s, type: within}]}
  within: {seq: [{id: a, type: b2}, {id: b, type: b1, if: _root.sum == 98}]}
  count: {seq: [{id: a, type: b3}, {id: b, type: b2, repeat: expr, repeat-expr: _root.far & 3}]}
  until: {seq: [{id: a, type: b3}, {id: b, type: b2, repeat: until, repeat-until: _root.far == 97}]}
  checked: {seq: [{id: a, type: b3, valid: {expr: _root.far == 97}}, {id: b, type: b2}]}
  choice: {seq: [{id: a, type: b3}, {id: b, type: {switch-on: _root.far, cases: {97: b4, _: b1}}}]}
  whole: {seq: [{id: a, type: u1, if: _root.far == 97}]}
  folded: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.far == 1 and false}]}
  quiet: {seq: [{id: a, type: b3}]}
",
        r#"
        # The structure asks for it inside a byte, and the next field goes on
        # from where that left the stream.
        {id: z, type: one} => 7a79787761 => {"z":{"a":3,"b":7},"e":2,"far":97,"sum":98}
        # What comes after asks for it again: nothing more is forgotten.
        {id: z, type: one}, {id: y, type: b2, if: far == 97} => 7a79787761 => {"z":{"a":3,"b":7},"y":2,"e":1,"far":97,"sum":98}
        # The structure that has it asked first.
        {id: x, type: b3}, {id: y, type: b2, if: far == 97}, {id: z, type: one} => 7a79787761 => {"x":3,"y":1,"z":{"a":7,"b":2},"e":3,"far":97,"sum":98}
        # Another one did, or an element before.
        {id: y, type: one}, {id: z, type: one} => 7a79787761 => {"y":{"a":3,"b":7},"z":{"a":4,"b":11},"e":3,"far":97,"sum":98}
        {id: z, type: one, repeat: expr, repeat-expr: 3} => 7a79787761 => {"z":[{"a":3,"b":7},{"a":4,"b":11},{"a":6,"b":1}],"e":3,"far":97,"sum":98}
        # Another one may have: the file says.
        {id: y, type: other}, {id: z, type: one} => 7a79787761 => {"y":{"a":3,"b":7},"z":{"a":4,"b":11},"e":3,"far":97,"sum":98}
        => 5a79787761 => {"y":{"a":2},"z":{"a":6,"b":7},"e":2,"far":97,"sum":98}
        {id: z, type: other, repeat: expr, repeat-expr: 3} => 5a79787761 => {"z":[{"a":2},{"a":6},{"a":4}],"e":3,"far":97,"sum":98}
        => 40797c7761 => {"z":[{"a":2},{"a":0},{"a":0}],"e":3,"far":97,"sum":98}
        # It is not there, so it did not ask.
        {id: x, type: b1}, {id: y, type: one, if: x}, {id: z, type: one} => 7a79787761 => {"x":false,"z":{"a":7,"b":7},"e":2,"far":97,"sum":98}
        => fa79787761 => {"x":true,"y":{"a":7,"b":7},"z":{"a":4,"b":11},"e":3,"far":97,"sum":98}
        # One read by one that is read, by a value that is computed from it.
        {id: y, type: above}, {id: z, type: one} => 7a79787761 => {"y":{"a":3,"s":{"a":3,"b":false}},"z":{"a":7,"b":9},"e":1,"far":97,"sum":98}
        {id: y, type: quiet}, {id: x, type: b2, if: far == 97}, {id: z, type: above} => 7a79787761 => {"y":{"a":3},"x":1,"z":{"a":7,"s":{"a":0,"b":true}},"e":1,"far":97,"sum":98}
        # One that starts at a whole byte.
        {id: x, type: b3}, {id: y, type: whole}, {id: z, type: one} => 7a79787761 => {"x":3,"y":{"a":121},"z":{"a":3,"b":12},"e":0,"far":97,"sum":98}
        # In what comes to nothing, which asks all the same.
        {id: x, type: b3}, {id: z, type: folded} => 7a79787761 => {"x":3,"z":{"a":6},"e":1,"far":97,"sum":98}
        # In a count, in what ends an array, in what is checked and in what a
        # type is chosen by.
        {id: z, type: count} => 7a79787761 => {"z":{"a":3,"b":[1]},"e":3,"far":97,"sum":98}
        {id: z, type: until} => 7a79787761 => {"z":{"a":3,"b":[3]},"e":1,"far":97,"sum":98}
        {id: z, type: checked} => 7a79787761 => {"z":{"a":3,"b":1},"e":3,"far":97,"sum":98}
        {id: z, type: choice} => 7a79787761 => {"z":{"a":3,"b":7},"e":2,"far":97,"sum":98}
        # One in a stream of its own forgets nothing there, and did ask.
        {id: x, type: b3}, {id: z, type: one, size: 2}, {id: y, type: b2, if: far == 97} => 7a79787761 => {"x":3,"z":{"a":3,"b":12},"y":1,"e":3,"far":97,"sum":98}
        "#,
    );
}

#[test]
fn an_instance_is_followed_from_the_structure_that_has_it() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: b3}, {id: k, type: kid}, {id: y, type: b2, if: far == 97}]
instances: {far: {pos: 4, type: u1}}
types:
  kid:
    seq: [{id: a, type: b2}, {id: l, type: leaf, repeat: expr, repeat-expr: 2}, {id: b, type: b2, if: _parent.far == 97}]
    instances: {near: {pos: 3, type: u1}, mine: {value: _parent.far + near}}
  leaf: {seq: [{id: c, type: b2}, {id: d, type: b1, if: $}]}
",
        r#"
        # Nothing asks for it before the last field of `kid`.
        c >= 0 => 7a79787761626364 => {"x":3,"k":{"a":3,"l":[{"c":1,"d":false},{"c":1,"d":true}],"b":1,"near":119,"mine":216},"y":3,"far":97}
        # For one of the structure around it.
        _parent.near == 119 => 7a79787761626364 => {"x":3,"k":{"a":3,"l":[{"c":1,"d":false},{"c":3,"d":true}],"b":1,"near":119,"mine":216},"y":3,"far":97}
        # For one of the structure around that.
        _parent._parent.far == 97 => 7a79787761626364 => {"x":3,"k":{"a":3,"l":[{"c":1,"d":false},{"c":3,"d":true}],"b":2,"near":119,"mine":216},"y":1,"far":97}
        # For both, one after the other.
        _parent.near == 1 or _parent._parent.far == 97 => 7a79787761626364 => {"x":3,"k":{"a":3,"l":[{"c":1,"d":false},{"c":3,"d":true}],"b":2,"near":119,"mine":216},"y":1,"far":97}
        _parent.mine == 216 => 7a79787761626364 => {"x":3,"k":{"a":3,"l":[{"c":1,"d":false},{"c":3,"d":true}],"b":2,"near":119,"mine":216},"y":1,"far":97}
        # For one of them, where the file says so.
        c == 1 and _parent.near == 119 => 7a79787761626364 => {"x":3,"k":{"a":3,"l":[{"c":1,"d":false},{"c":3}],"b":1,"near":119,"mine":216},"y":3,"far":97}
        => 797c787761626364 => {"x":3,"k":{"a":3,"l":[{"c":0},{"c":2}],"b":1,"near":119,"mine":216},"y":3,"far":97}
        "#,
    );
}

/// What cannot be told from one structure to the other is refused by name.
#[test]
fn an_instance_that_is_asked_for_any_other_way_is_refused() {
    refuses(
        "
meta: {id: t}
seq: [{id: x, type: b3}, $]
instances:
  far: {pos: 4, type: u1}
  some: {pos: 4, type: u1, if: x == 3}
  here: {pos: _io.pos, type: u1}
  boxed: {pos: 0, io: _root.box._io, type: u1}
  near: {pos: far & 1, type: u1}
types:
  one: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.far == 97}]}
  under: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.some == 97}]}
  given: {params: [{id: p, type: u1}], seq: [{id: a, type: b3}, {id: b, type: b4, if: p == 97}]}
  gives: {seq: [{id: a, type: b3}, {id: b, type: given(_root.far)}]}
  own: {seq: [{id: a, type: b3}], instances: {i: {pos: 0, type: u1}}}
  wanders: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.here == 97}]}
  other: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.boxed == 97}]}
  again: {seq: [{id: a, type: b3}, {id: l, type: leaf}, {id: r, type: again, if: a == 3}], instances: {i: {pos: 4, type: u1}}}
  full: {seq: [{id: a, type: b3}, {id: b, type: b5, if: _root.far == 97}, {id: c, type: u1}]}
  whole: {seq: [{id: a, type: u1, if: _root.far == 97}]}
  leaf: {seq: [{id: c, type: b2, if: _parent.i == 97}]}
",
        "
        # As a reference, one that is followed.
        {id: z, type: one} => lowered
        # In a stream of its own and in this one, where neither has begun a
        # byte.
        {id: y, type: whole, size: 2}, {id: v, type: whole}, {id: z, type: one} => lowered
        # Of an element that is read again: it asked where it was read first.
        {id: w, type: b5}, {id: y, type: full, repeat: expr, repeat-expr: 2}, {id: z, type: b5, if: 'y[x & 1].c == 1'} => t/y: bits/before an instance that an expression needs
        # By what another instance is read with.
        {id: y, type: b5}, {id: v, type: u1, if: near == 1}, {id: z, type: one} => t::one/b: bits/before an instance that an expression needs
        # Under a condition.
        {id: z, type: under} => t/z: bits/before an instance that an expression needs; t::under/b: bits/before an instance that an expression needs
        # Where the stream is, or in another one.
        {id: z, type: wanders} => t/z: bits/before an instance that an expression needs; t/z: instance/that depends on where the stream is, asked for from another structure once it moved; t::wanders/b: bits/before an instance that an expression needs
        {id: box, type: own, size: 1}, {id: z, type: other} => t::other/b: bits/before an instance that an expression needs
        # Of a structure that may be in itself.
        {id: z, type: again} => t::again/l: bits/before an instance that an expression needs; t::leaf/c: bits/before an instance that an expression needs
        # Handed to a structure, which may use it or not.
        {id: z, type: gives} => t/z: bits/before an instance that an expression needs; t::gives/b: bits/before an instance that an expression needs
        # Of a structure that was read.
        {id: y, type: own}, {id: z, type: b4, if: y.i == 1} => t/z: bits/before an instance that an expression needs
        # In a stream of its own or not: what it leaves is not one thing.
        {id: y, type: one, size: 2}, {id: z, type: one} => t::one/b: bits/before an instance that an expression needs
        ",
    );
}

/// Whether something asked for it by the time that an instance is read, once
/// everything else is, is not told: the instance is left unread.
#[test]
fn what_an_instance_reads_is_not_told() {
    unreads(
        "
meta: {id: t}
seq: [{id: x, type: b3}, {id: z, type: one}]
instances: {far: {pos: 4, type: u1}, last: {pos: 0, type: $}}
types: {one: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.far == 97}]}, quiet: {seq: [{id: a, type: b3}]}}
",
        "
        one => t/last <- t/last: bits/before an instance that an expression needs
        quiet => all read
        ",
    );
}

/// What a type of the drawn descriptions reads.
#[derive(Clone, Copy)]
enum Item {
    /// A bit field this wide, that asks where this bit of the first byte
    /// says so.
    Bits(usize, Option<usize>),
    /// A structure of this type, so many times.
    Kids(usize, usize),
}

/// A model of the stream: where it is, and whether something asked by then.
struct Stream<'a> {
    input: &'a [u8],
    at: usize,
    asked: bool,
}

impl Stream<'_> {
    /// What a structure reads, field by field.
    fn fields(&mut self, types: &[Vec<Item>], of: usize) -> String {
        let mut fields = Vec::new();
        for (place, item) in types[of].iter().enumerate() {
            let value = match *item {
                Item::Bits(width, asks) => self.bits(width, asks),
                Item::Kids(ty, count) => {
                    let each = (0..count).map(|_| format!("{{{}}}", self.fields(types, ty)));
                    format!("[{}]", each.collect::<Vec<_>>().join(","))
                }
            };
            fields.push(format!("\"f{place}\":{value}"));
        }
        fields.join(",")
    }

    fn bits(&mut self, width: usize, asks: Option<usize>) -> String {
        let asks = asks.is_some_and(|bit| self.input[0] >> bit & 1 == 1);
        if asks && !std::mem::replace(&mut self.asked, true) {
            self.at = self.at.next_multiple_of(8);
        }
        let bits = self.at..self.at + width;
        self.at = bits.end;
        let bit = |at: usize| u64::from(self.input[at / 8] >> (7 - at % 8) & 1);
        bits.fold(0, |all, at| all << 1 | bit(at)).to_string()
    }
}

/// Structures in structures, any of which may ask for an instance of the
/// first one: the first that does passes the byte that is begun.
#[tag(drawn)]
#[test]
fn a_byte_is_forgotten_where_the_first_of_all_structures_asks() {
    drawn(200, 60, |choices: &mut Choices| {
        let input: Vec<u8> = (0..200)
            .map(|at: u8| if at < 8 { choices.byte() } else { at })
            .collect();
        // Each type reads those after it alone.
        let count = 2 + choices.below(2);
        let types: Vec<Vec<Item>> = (0..count)
            .map(|ty| {
                let items = (0..=choices.below(3)).map(|_| match count - ty - 1 {
                    left @ 1.. if choices.below(2) == 1 => {
                        Item::Kids(ty + 1 + choices.below(left), choices.below(3))
                    }
                    _ => {
                        let asks = choices.below(2) == 1;
                        Item::Bits(2 + choices.below(8), asks.then(|| choices.below(8)))
                    }
                });
                items.collect()
            })
            .collect();
        let seq = |ty: usize| {
            let fields = types[ty].iter().enumerate().map(|(place, item)| match *item {
                Item::Bits(width, None) => format!("{{id: f{place}, type: b{width}}}"),
                Item::Bits(width, Some(bit)) => format!(
                    "{{id: f{place}, type: b{width}, if: '_root.h >> {bit} & 1 == 0 or _root.far >= 0'}}"
                ),
                Item::Kids(ty, count) => {
                    format!("{{id: f{place}, type: t{ty}, repeat: expr, repeat-expr: {count}}}")
                }
            });
            fields.collect::<Vec<_>>().join(", ")
        };
        let mut source = String::from(
            "meta: {id: t}\nseq: [{id: h, type: u1}, {id: k, type: t0}]\ninstances: {far: {pos: 1, type: u1}}\ntypes:\n",
        );
        for ty in 0..count {
            source += &format!("  t{ty}: {{seq: [{}]}}\n", seq(ty));
        }
        let mut stream = Stream {
            input: &input,
            at: 8,
            asked: false,
        };
        let kid = stream.fields(&types, 0);
        let data = format!(
            "{{\"h\":{},\"k\":{{{kid}}},\"far\":{}}}",
            input[0], input[1]
        );
        assert_eq!(
            agreed(&parsers(&source), &input),
            Some(data),
            "{source}{input:02x?}"
        );
    });
}
